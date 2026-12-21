//! Metric aggregation with HDR histograms (microsecond resolution).

use crate::http::{HttpError, Response};
use hdrhistogram::Histogram;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

/// Highest recordable latency (10 minutes, in microseconds); larger values saturate.
const MAX_US: u64 = 600_000_000;

pub fn new_histogram() -> Histogram<u64> {
    Histogram::new_with_bounds(1, MAX_US, 3).expect("valid histogram bounds")
}

fn record(h: &mut Histogram<u64>, d: Duration) {
    h.saturating_record((d.as_micros() as u64).clamp(1, MAX_US));
}

/// Latency distribution in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LatencyStats {
    pub min: f64,
    pub avg: f64,
    pub med: f64,
    pub p90: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
}

impl LatencyStats {
    pub fn from_histogram(h: &Histogram<u64>) -> Self {
        if h.is_empty() {
            return Self::default();
        }
        let ms = |us: u64| us as f64 / 1000.0;
        Self {
            min: ms(h.min()),
            avg: h.mean() / 1000.0,
            med: ms(h.value_at_quantile(0.5)),
            p90: ms(h.value_at_quantile(0.9)),
            p95: ms(h.value_at_quantile(0.95)),
            p99: ms(h.value_at_quantile(0.99)),
            max: ms(h.max()),
        }
    }
}

/// One point of the per-second time series.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TimePoint {
    /// Seconds since the start, at the end of the bucket.
    pub t: f64,
    pub vus: u32,
    pub rps: f64,
    /// Failed requests in percent.
    pub error_rate: f64,
    pub p50: f64,
    pub p95: f64,
    pub avg: f64,
}

/// Pass/fail counts of one check on one request.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CheckCount {
    pub label: String,
    pub passes: u64,
    pub fails: u64,
}

/// Metrics of one request of the scenario.
pub struct StepMetrics {
    pub name: String,
    pub method: String,
    pub url: String,
    pub duration: Histogram<u64>,
    pub ttfb: Histogram<u64>,
    pub requests: u64,
    pub failed: u64,
    pub statuses: BTreeMap<u16, u64>,
    pub errors: BTreeMap<String, u64>,
    pub checks: Vec<CheckCount>,
}

impl StepMetrics {
    pub fn new(name: String, method: String, url: String, check_labels: Vec<String>) -> Self {
        Self {
            name,
            method,
            url,
            duration: new_histogram(),
            ttfb: new_histogram(),
            requests: 0,
            failed: 0,
            statuses: BTreeMap::new(),
            errors: BTreeMap::new(),
            checks: check_labels
                .into_iter()
                .map(|label| CheckCount {
                    label,
                    ..Default::default()
                })
                .collect(),
        }
    }
}

/// Requests finished within the current one-second bucket.
struct Bucket {
    start: Duration,
    requests: u64,
    failed: u64,
    hist: Histogram<u64>,
}

/// Everything recorded during a run. Shared behind a mutex by the VUs.
pub struct Metrics {
    pub duration: Histogram<u64>,
    pub ttfb: Histogram<u64>,
    pub iteration: Histogram<u64>,
    pub requests: u64,
    pub failed: u64,
    pub iterations: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub steps: Vec<StepMetrics>,
    pub series: Vec<TimePoint>,
    pub vus: u32,
    pub max_vus: u32,
    bucket: Bucket,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl Metrics {
    pub fn new(steps: Vec<StepMetrics>) -> Self {
        Self {
            duration: new_histogram(),
            ttfb: new_histogram(),
            iteration: new_histogram(),
            requests: 0,
            failed: 0,
            iterations: 0,
            bytes_sent: 0,
            bytes_received: 0,
            steps,
            series: Vec::new(),
            vus: 0,
            max_vus: 0,
            bucket: Bucket {
                start: Duration::ZERO,
                requests: 0,
                failed: 0,
                hist: new_histogram(),
            },
        }
    }

    /// Records one response (or error) of step `step` with its check results.
    pub fn record(
        &mut self,
        step: usize,
        sent: u64,
        result: &Result<Response, HttpError>,
        checks: &[bool],
    ) {
        self.requests += 1;
        self.bucket.requests += 1;
        self.bytes_sent += sent;
        let failed = match result {
            Ok(r) => r.status >= 400,
            Err(_) => true,
        };
        if failed {
            self.failed += 1;
            self.bucket.failed += 1;
        }
        let Some(s) = self.steps.get_mut(step) else {
            return;
        };
        s.requests += 1;
        if failed {
            s.failed += 1;
        }
        match result {
            Ok(r) => {
                self.bytes_received += r.total_size() as u64;
                record(&mut self.duration, r.elapsed);
                record(&mut self.ttfb, r.ttfb);
                record(&mut self.bucket.hist, r.elapsed);
                record(&mut s.duration, r.elapsed);
                record(&mut s.ttfb, r.ttfb);
                *s.statuses.entry(r.status).or_default() += 1;
            }
            Err(e) => {
                let mut msg = e.to_string();
                if msg.len() > 160 {
                    let mut cut = 160;
                    while !msg.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    msg.truncate(cut);
                    msg.push('…');
                }
                *s.errors.entry(msg).or_default() += 1;
            }
        }
        for (c, ok) in s.checks.iter_mut().zip(checks) {
            if *ok {
                c.passes += 1;
            } else {
                c.fails += 1;
            }
        }
    }

    pub fn record_iteration(&mut self, d: Duration) {
        self.iterations += 1;
        record(&mut self.iteration, d);
    }

    pub fn set_vus(&mut self, vus: u32) {
        self.vus = vus;
        self.max_vus = self.max_vus.max(vus);
    }

    /// Closes the current bucket if it is at least a second old (or `force`),
    /// appending a point to the time series.
    pub fn tick(&mut self, elapsed: Duration, force: bool) {
        let len = elapsed.saturating_sub(self.bucket.start);
        if len < Duration::from_secs(1) && !(force && len > Duration::from_millis(50)) {
            return;
        }
        let secs = len.as_secs_f64();
        let b = &mut self.bucket;
        let stats = LatencyStats::from_histogram(&b.hist);
        self.series.push(TimePoint {
            t: elapsed.as_secs_f64(),
            vus: self.vus,
            rps: b.requests as f64 / secs,
            error_rate: if b.requests > 0 {
                b.failed as f64 * 100.0 / b.requests as f64
            } else {
                0.0
            },
            p50: stats.med,
            p95: stats.p95,
            avg: stats.avg,
        });
        b.start = elapsed;
        b.requests = 0;
        b.failed = 0;
        b.hist.reset();
    }

    pub fn checks_totals(&self) -> (u64, u64) {
        self.steps
            .iter()
            .flat_map(|s| &s.checks)
            .fold((0, 0), |(p, f), c| (p + c.passes, f + c.fails))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_from_known_samples() {
        let mut h = new_histogram();
        for ms in 1..=100u64 {
            record(&mut h, Duration::from_millis(ms));
        }
        let s = LatencyStats::from_histogram(&h);
        // HDR histograms keep 3 significant digits.
        let close = |a: f64, b: f64| (a - b).abs() <= b * 0.001 + 0.001;
        assert!(close(s.min, 1.0), "{s:?}");
        assert!(close(s.max, 100.0), "{s:?}");
        assert!(close(s.avg, 50.5), "{s:?}");
        assert!(close(s.med, 50.0), "{s:?}");
        assert!(close(s.p90, 90.0), "{s:?}");
        assert!(close(s.p95, 95.0), "{s:?}");
        assert!(close(s.p99, 99.0), "{s:?}");
        assert_eq!(
            LatencyStats::from_histogram(&new_histogram()),
            LatencyStats::default()
        );
    }

    #[test]
    fn buckets_close_every_second() {
        let mut m = Metrics::new(vec![StepMetrics::new(
            "a".into(),
            "GET".into(),
            "u".into(),
            vec![],
        )]);
        m.set_vus(3);
        for _ in 0..10 {
            m.record(0, 10, &Err(HttpError::Timeout), &[]);
        }
        m.tick(Duration::from_millis(500), false);
        assert!(m.series.is_empty());
        m.tick(Duration::from_millis(2000), false);
        assert_eq!(m.series.len(), 1);
        let p = m.series[0];
        assert_eq!((p.vus, p.rps, p.error_rate), (3, 5.0, 100.0));
        assert_eq!(m.steps[0].errors.values().sum::<u64>(), 10);
        assert_eq!((m.requests, m.failed, m.bytes_sent), (10, 10, 100));
    }
}
