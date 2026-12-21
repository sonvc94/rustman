//! End-of-run summary (serializable, saved in the run history) and its
//! k6-style text rendering.

use super::config::{LoadOptions, Threshold, ThresholdMetric};
use super::metrics::{CheckCount, LatencyStats, Metrics, TimePoint};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::time::Duration;

/// Run identity and configuration, fixed at start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunMeta {
    pub id: String,
    pub scenario: String,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub options: LoadOptions,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepSummary {
    pub name: String,
    pub method: String,
    pub url: String,
    pub requests: u64,
    pub failed: u64,
    pub rps: f64,
    pub duration: LatencyStats,
    pub ttfb: LatencyStats,
    /// `(status, count)` pairs.
    pub statuses: Vec<(u16, u64)>,
    /// `(error message, count)` pairs, most frequent first.
    pub errors: Vec<(String, u64)>,
    pub checks: Vec<CheckCount>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThresholdResult {
    pub threshold: Threshold,
    pub label: String,
    pub actual: f64,
    pub passed: bool,
}

/// Results of one load-test run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadSummary {
    pub id: String,
    pub scenario: String,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub duration_secs: f64,
    pub options: LoadOptions,
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Stopped by hand before the planned end.
    pub stopped: bool,
    /// The run could not start.
    pub error: Option<String>,
    /// No error and every threshold passed.
    pub passed: bool,
    pub vus_max: u32,
    pub requests: u64,
    pub failed: u64,
    pub iterations: u64,
    pub data_sent: u64,
    pub data_received: u64,
    pub rps: f64,
    pub iterations_per_sec: f64,
    /// Failed requests in percent.
    pub error_rate: f64,
    pub duration: LatencyStats,
    pub ttfb: LatencyStats,
    pub iteration_duration: LatencyStats,
    pub checks_passed: u64,
    pub checks_failed: u64,
    pub steps: Vec<StepSummary>,
    pub thresholds: Vec<ThresholdResult>,
    pub series: Vec<TimePoint>,
}

fn rate(n: u64, secs: f64) -> f64 {
    if secs > 0.0 { n as f64 / secs } else { 0.0 }
}

fn percent(part: u64, total: u64) -> f64 {
    if total > 0 {
        part as f64 * 100.0 / total as f64
    } else {
        0.0
    }
}

impl LoadSummary {
    pub fn build(
        meta: &RunMeta,
        m: &Metrics,
        elapsed: Duration,
        stopped: bool,
        error: Option<String>,
    ) -> Self {
        let secs = elapsed.as_secs_f64();
        let (checks_passed, checks_failed) = m.checks_totals();
        let steps = m
            .steps
            .iter()
            .map(|s| {
                let mut errors: Vec<(String, u64)> =
                    s.errors.iter().map(|(k, v)| (k.clone(), *v)).collect();
                errors.sort_by_key(|e| std::cmp::Reverse(e.1));
                StepSummary {
                    name: s.name.clone(),
                    method: s.method.clone(),
                    url: s.url.clone(),
                    requests: s.requests,
                    failed: s.failed,
                    rps: rate(s.requests, secs),
                    duration: LatencyStats::from_histogram(&s.duration),
                    ttfb: LatencyStats::from_histogram(&s.ttfb),
                    statuses: s.statuses.iter().map(|(k, v)| (*k, *v)).collect(),
                    errors,
                    checks: s.checks.clone(),
                }
            })
            .collect();
        let mut s = LoadSummary {
            id: meta.id.clone(),
            scenario: meta.scenario.clone(),
            started_at: meta.started_at,
            duration_secs: secs,
            options: meta.options.clone(),
            warnings: meta.warnings.clone(),
            stopped,
            passed: false,
            error,
            vus_max: m.max_vus,
            requests: m.requests,
            failed: m.failed,
            iterations: m.iterations,
            data_sent: m.bytes_sent,
            data_received: m.bytes_received,
            rps: rate(m.requests, secs),
            iterations_per_sec: rate(m.iterations, secs),
            error_rate: percent(m.failed, m.requests),
            duration: LatencyStats::from_histogram(&m.duration),
            ttfb: LatencyStats::from_histogram(&m.ttfb),
            iteration_duration: LatencyStats::from_histogram(&m.iteration),
            checks_passed,
            checks_failed,
            steps,
            thresholds: Vec::new(),
            series: m.series.clone(),
        };
        s.evaluate_thresholds();
        s
    }

    /// Current value of a threshold metric.
    pub fn metric(&self, metric: ThresholdMetric) -> f64 {
        match metric {
            ThresholdMetric::DurationAvg => self.duration.avg,
            ThresholdMetric::DurationMin => self.duration.min,
            ThresholdMetric::DurationMed => self.duration.med,
            ThresholdMetric::DurationMax => self.duration.max,
            ThresholdMetric::DurationP90 => self.duration.p90,
            ThresholdMetric::DurationP95 => self.duration.p95,
            ThresholdMetric::DurationP99 => self.duration.p99,
            ThresholdMetric::TtfbP95 => self.ttfb.p95,
            ThresholdMetric::ErrorRate => self.error_rate,
            ThresholdMetric::Rps => self.rps,
            ThresholdMetric::ChecksRate => {
                let total = self.checks_passed + self.checks_failed;
                if total == 0 {
                    100.0
                } else {
                    percent(self.checks_passed, total)
                }
            }
        }
    }

    /// Re-evaluates `thresholds` and `passed` from the current values.
    pub fn evaluate_thresholds(&mut self) {
        self.thresholds = self
            .options
            .thresholds
            .iter()
            .map(|t| {
                let actual = self.metric(t.metric);
                ThresholdResult {
                    threshold: *t,
                    label: t.label(),
                    actual,
                    passed: t.op.holds(actual, t.value),
                }
            })
            .collect();
        self.passed = self.error.is_none() && self.thresholds.iter().all(|t| t.passed);
    }

    pub fn checks_rate(&self) -> f64 {
        self.metric(ThresholdMetric::ChecksRate)
    }

    /// "passed", "failed", "stopped" or "error".
    pub fn status_label(&self) -> &'static str {
        if self.error.is_some() {
            "error"
        } else if !self.passed {
            "failed"
        } else if self.stopped {
            "stopped"
        } else {
            "passed"
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// k6-like plain-text summary.
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        let _ = writeln!(o, "\n  scenario: {}", self.scenario);
        let _ = writeln!(o, "  profile:  {}", self.options.profile.describe());
        if self.options.think_time_ms > 0 {
            let _ = writeln!(
                o,
                "  think:    {}ms between iterations",
                self.options.think_time_ms
            );
        }
        for w in &self.warnings {
            let _ = writeln!(o, "  warning:  {w}");
        }
        if let Some(e) = &self.error {
            let _ = writeln!(o, "\n  ERROR: {e}");
            return o;
        }
        if self.stopped {
            let _ = writeln!(o, "  note:     stopped before the planned end");
        }

        if !self.thresholds.is_empty() {
            let _ = writeln!(o, "\n  THRESHOLDS\n");
            for t in &self.thresholds {
                let _ = writeln!(
                    o,
                    "    {} {}  (actual {}{})",
                    mark(t.passed),
                    t.label,
                    fmt_num(t.actual),
                    t.threshold.metric.unit()
                );
            }
        }

        let any_checks = self.steps.iter().any(|s| !s.checks.is_empty());
        if any_checks {
            let _ = writeln!(o, "\n  CHECKS\n");
            for s in &self.steps {
                for c in &s.checks {
                    let total = c.passes + c.fails;
                    let _ = writeln!(
                        o,
                        "    {} {} › {}  {:.2}% — ✓ {} ✗ {}",
                        mark(c.fails == 0),
                        s.name,
                        c.label,
                        percent(c.passes, total),
                        c.passes,
                        c.fails
                    );
                }
            }
        }

        let _ = writeln!(o, "\n  METRICS\n");
        let row = |o: &mut String, name: &str, value: String| {
            let dots = ".".repeat(32usize.saturating_sub(name.len() + 1));
            let _ = writeln!(o, "    {name}{dots}: {value}");
        };
        if any_checks {
            row(
                &mut o,
                "checks",
                format!(
                    "{:.2}% ✓ {} ✗ {}",
                    self.checks_rate(),
                    self.checks_passed,
                    self.checks_failed
                ),
            );
        }
        row(
            &mut o,
            "data_received",
            format!(
                "{} {}/s",
                fmt_bytes(self.data_received),
                fmt_bytes(rate(self.data_received, self.duration_secs) as u64)
            ),
        );
        row(
            &mut o,
            "data_sent",
            format!(
                "{} {}/s",
                fmt_bytes(self.data_sent),
                fmt_bytes(rate(self.data_sent, self.duration_secs) as u64)
            ),
        );
        row(&mut o, "http_req_duration", fmt_stats(&self.duration));
        row(&mut o, "http_req_waiting (TTFB)", fmt_stats(&self.ttfb));
        row(
            &mut o,
            "http_req_failed",
            format!(
                "{:.2}% {} out of {}",
                self.error_rate, self.failed, self.requests
            ),
        );
        row(
            &mut o,
            "http_reqs",
            format!("{} {}/s", self.requests, fmt_num(self.rps)),
        );
        row(
            &mut o,
            "iteration_duration",
            fmt_stats(&self.iteration_duration),
        );
        row(
            &mut o,
            "iterations",
            format!("{} {}/s", self.iterations, fmt_num(self.iterations_per_sec)),
        );
        row(&mut o, "vus_max", self.vus_max.to_string());
        row(&mut o, "duration", format!("{:.1}s", self.duration_secs));

        let _ = writeln!(o, "\n  REQUESTS\n");
        for s in &self.steps {
            let statuses: Vec<String> =
                s.statuses.iter().map(|(c, n)| format!("{c}×{n}")).collect();
            let _ = writeln!(
                o,
                "    {} {}  reqs={} failed={} rps={}  avg={} p(95)={} max={}  [{}]",
                s.method,
                s.name,
                s.requests,
                s.failed,
                fmt_num(s.rps),
                fmt_ms(s.duration.avg),
                fmt_ms(s.duration.p95),
                fmt_ms(s.duration.max),
                statuses.join(" ")
            );
            for (e, n) in s.errors.iter().take(3) {
                let _ = writeln!(o, "        error ×{n}: {e}");
            }
        }
        let verdict = match self.status_label() {
            "passed" => "✓ all thresholds passed",
            "stopped" => "✓ thresholds passed (run stopped early)",
            _ => "✗ some thresholds failed",
        };
        let _ = writeln!(o, "\n  RESULT: {verdict}\n");
        o
    }
}

fn mark(ok: bool) -> &'static str {
    if ok { "✓" } else { "✗" }
}

/// Number with sensible precision ("12.35", "1234.6", "0.00").
pub fn fmt_num(v: f64) -> String {
    if v.abs() >= 1000.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// Milliseconds as "850µs", "12.35ms" or "1.24s".
pub fn fmt_ms(ms: f64) -> String {
    if ms < 1.0 {
        format!("{:.0}µs", ms * 1000.0)
    } else if ms < 1000.0 {
        format!("{ms:.2}ms")
    } else {
        format!("{:.2}s", ms / 1000.0)
    }
}

pub fn fmt_bytes(b: u64) -> String {
    let f = b as f64;
    if f < 1000.0 {
        format!("{b} B")
    } else if f < 1e6 {
        format!("{:.1} kB", f / 1e3)
    } else if f < 1e9 {
        format!("{:.1} MB", f / 1e6)
    } else {
        format!("{:.2} GB", f / 1e9)
    }
}

pub fn fmt_stats(s: &LatencyStats) -> String {
    format!(
        "avg={} min={} med={} max={} p(90)={} p(95)={} p(99)={}",
        fmt_ms(s.avg),
        fmt_ms(s.min),
        fmt_ms(s.med),
        fmt_ms(s.max),
        fmt_ms(s.p90),
        fmt_ms(s.p95),
        fmt_ms(s.p99)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::config::{Comparison, LoadOptions};
    use crate::load::metrics::StepMetrics;

    fn meta(thresholds: Vec<Threshold>) -> RunMeta {
        RunMeta {
            id: "x".into(),
            scenario: "S".into(),
            started_at: chrono::Utc::now(),
            options: LoadOptions {
                thresholds,
                ..Default::default()
            },
            warnings: vec![],
        }
    }

    #[test]
    fn thresholds_decide_pass_and_fail() {
        let mut m = Metrics::new(vec![StepMetrics::new(
            "a".into(),
            "GET".into(),
            "u".into(),
            vec![],
        )]);
        for _ in 0..90 {
            m.record(0, 0, &Err(crate::http::HttpError::Timeout), &[]);
        }
        let t = |metric, op, value| Threshold { metric, op, value };
        // 90 requests in 3 s, all failed.
        let s = LoadSummary::build(
            &meta(vec![
                t(ThresholdMetric::Rps, Comparison::Ge, 30.0),
                t(ThresholdMetric::ErrorRate, Comparison::Lt, 50.0),
            ]),
            &m,
            Duration::from_secs(3),
            false,
            None,
        );
        assert_eq!(s.rps, 30.0);
        assert_eq!(s.error_rate, 100.0);
        assert!(s.thresholds[0].passed);
        assert!(!s.thresholds[1].passed);
        assert!(!s.passed);
        assert_eq!(s.status_label(), "failed");
        assert!(s.to_text().contains("✗ error rate < 50%"));

        let s = LoadSummary::build(
            &meta(vec![t(ThresholdMetric::Rps, Comparison::Gt, 29.0)]),
            &m,
            Duration::from_secs(3),
            false,
            None,
        );
        assert!(s.passed);
        assert_eq!(s.status_label(), "passed");

        let s = LoadSummary::build(
            &meta(vec![]),
            &m,
            Duration::ZERO,
            false,
            Some("boom".into()),
        );
        assert!(!s.passed);
        assert_eq!(s.status_label(), "error");
    }
}
