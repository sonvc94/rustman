//! Load-test configuration: scenario, load profile, checks and thresholds.

use crate::http::{HttpError, Response};
use crate::model::{Collection, Item, Request};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// One ramp segment: move linearly to `target` VUs over `duration_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub duration_ms: u64,
    pub target: u32,
}

/// How virtual users are scheduled (modelled on k6 executors).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LoadProfile {
    /// `vus` VUs loop over the scenario for `duration_ms` (k6 `constant-vus`).
    ConstantVus { vus: u32, duration_ms: u64 },
    /// `iterations` scenario runs shared by `vus` VUs (k6 `shared-iterations`).
    Iterations { vus: u32, iterations: u64 },
    /// VUs ramp through `stages`, starting at `start_vus` (k6 `ramping-vus`).
    RampingVus { start_vus: u32, stages: Vec<Stage> },
}

impl Default for LoadProfile {
    fn default() -> Self {
        LoadProfile::ConstantVus {
            vus: 10,
            duration_ms: 30_000,
        }
    }
}

impl LoadProfile {
    /// Highest VU count the profile can reach.
    pub fn max_vus(&self) -> u32 {
        match self {
            LoadProfile::ConstantVus { vus, .. } => *vus,
            LoadProfile::Iterations { vus, iterations } => (*vus as u64).min(*iterations) as u32,
            LoadProfile::RampingVus { start_vus, stages } => {
                stages.iter().map(|s| s.target).fold(*start_vus, u32::max)
            }
        }
    }

    /// Planned run time; `None` for iteration-based runs.
    pub fn duration(&self) -> Option<Duration> {
        match self {
            LoadProfile::ConstantVus { duration_ms, .. } => {
                Some(Duration::from_millis(*duration_ms))
            }
            LoadProfile::Iterations { .. } => None,
            LoadProfile::RampingVus { stages, .. } => Some(Duration::from_millis(
                stages.iter().map(|s| s.duration_ms).sum(),
            )),
        }
    }

    /// Target VU count `elapsed` into the run (linear interpolation within
    /// a ramping stage, rounded to the nearest VU).
    pub fn vus_at(&self, elapsed: Duration) -> u32 {
        match self {
            LoadProfile::ConstantVus { vus, .. } => *vus,
            LoadProfile::Iterations { .. } => self.max_vus(),
            LoadProfile::RampingVus { start_vus, stages } => {
                let mut from = *start_vus as f64;
                let mut t = elapsed.as_secs_f64() * 1000.0;
                for s in stages {
                    let d = s.duration_ms as f64;
                    let to = s.target as f64;
                    if t < d {
                        return (from + (to - from) * (t / d)).round() as u32;
                    }
                    t -= d;
                    from = to;
                }
                from as u32
            }
        }
    }

    /// Short description, e.g. "10 VUs for 30s".
    pub fn describe(&self) -> String {
        match self {
            LoadProfile::ConstantVus { vus, duration_ms } => {
                format!("{vus} VUs for {}", format_duration_ms(*duration_ms))
            }
            LoadProfile::Iterations { vus, iterations } => {
                format!("{iterations} iterations shared by {vus} VUs")
            }
            LoadProfile::RampingVus { start_vus, stages } => {
                let parts: Vec<String> = stages
                    .iter()
                    .map(|s| format!("{}→{}", format_duration_ms(s.duration_ms), s.target))
                    .collect();
                format!(
                    "ramping VUs from {start_vus}, max {} over {} ({})",
                    self.max_vus(),
                    format_duration_ms(self.duration().unwrap_or_default().as_millis() as u64),
                    parts.join(", ")
                )
            }
        }
    }
}

/// An assertion on each response, counted as passed or failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Check {
    StatusEquals { status: u16 },
    StatusInRange { min: u16, max: u16 },
    BodyContains { text: String },
    ResponseTimeBelow { ms: u64 },
}

impl Check {
    pub fn evaluate(&self, result: &Result<Response, HttpError>) -> bool {
        let Ok(r) = result else { return false };
        match self {
            Check::StatusEquals { status } => r.status == *status,
            Check::StatusInRange { min, max } => (*min..=*max).contains(&r.status),
            Check::BodyContains { text } => {
                let needle = text.as_bytes();
                needle.is_empty() || r.body.windows(needle.len()).any(|w| w == needle)
            }
            Check::ResponseTimeBelow { ms } => r.elapsed < Duration::from_millis(*ms),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Check::StatusEquals { status } => format!("status is {status}"),
            Check::StatusInRange { min, max } => format!("status in {min}-{max}"),
            Check::BodyContains { text } => format!("body contains \"{text}\""),
            Check::ResponseTimeBelow { ms } => format!("response time < {ms}ms"),
        }
    }

    /// Parses `status=200`, `status=200-299`, `body~text`, `duration<500`.
    pub fn parse(s: &str) -> Result<Check, String> {
        let s = s.trim();
        let err = || {
            format!("bad check '{s}' (use status=200, status=200-299, body~text or duration<500)")
        };
        if let Some(rest) = s.strip_prefix("status") {
            let v = rest.trim_start_matches(['=', ' ']).trim();
            if let Some((a, b)) = v.split_once('-') {
                let min = a.trim().parse().map_err(|_| err())?;
                let max = b.trim().parse().map_err(|_| err())?;
                return Ok(Check::StatusInRange { min, max });
            }
            return Ok(Check::StatusEquals {
                status: v.parse().map_err(|_| err())?,
            });
        }
        if let Some(rest) = s
            .strip_prefix("body~")
            .or_else(|| s.strip_prefix("body contains "))
        {
            return Ok(Check::BodyContains {
                text: rest.trim_matches('"').to_string(),
            });
        }
        for key in ["duration", "time", "response_time"] {
            if let Some(rest) = s
                .strip_prefix(key)
                .and_then(|r| r.trim_start().strip_prefix('<'))
            {
                // A bare number is milliseconds, like the k6 thresholds.
                let rest = rest.trim();
                let ms = match rest.parse::<u64>() {
                    Ok(ms) => ms,
                    Err(_) => parse_duration(rest).map_err(|_| err())?.as_millis() as u64,
                };
                return Ok(Check::ResponseTimeBelow { ms });
            }
        }
        Err(err())
    }
}

/// A check plus the request it applies to (`None` = every request).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckRule {
    #[serde(default)]
    pub request_id: Option<String>,
    pub check: Check,
}

/// Run-level metric a threshold is evaluated on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThresholdMetric {
    DurationAvg,
    DurationMin,
    DurationMed,
    DurationMax,
    DurationP90,
    DurationP95,
    DurationP99,
    TtfbP95,
    /// Failed requests in percent (network errors and status >= 400).
    ErrorRate,
    /// Requests per second over the run.
    Rps,
    /// Passed checks in percent.
    ChecksRate,
}

impl ThresholdMetric {
    pub const ALL: [ThresholdMetric; 11] = [
        ThresholdMetric::DurationP95,
        ThresholdMetric::DurationP90,
        ThresholdMetric::DurationP99,
        ThresholdMetric::DurationAvg,
        ThresholdMetric::DurationMed,
        ThresholdMetric::DurationMin,
        ThresholdMetric::DurationMax,
        ThresholdMetric::TtfbP95,
        ThresholdMetric::ErrorRate,
        ThresholdMetric::Rps,
        ThresholdMetric::ChecksRate,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            ThresholdMetric::DurationAvg => "avg response time",
            ThresholdMetric::DurationMin => "min response time",
            ThresholdMetric::DurationMed => "median response time",
            ThresholdMetric::DurationMax => "max response time",
            ThresholdMetric::DurationP90 => "p(90) response time",
            ThresholdMetric::DurationP95 => "p(95) response time",
            ThresholdMetric::DurationP99 => "p(99) response time",
            ThresholdMetric::TtfbP95 => "p(95) TTFB",
            ThresholdMetric::ErrorRate => "error rate",
            ThresholdMetric::Rps => "requests/s",
            ThresholdMetric::ChecksRate => "checks passed",
        }
    }

    pub fn unit(&self) -> &'static str {
        match self {
            ThresholdMetric::ErrorRate | ThresholdMetric::ChecksRate => "%",
            ThresholdMetric::Rps => "/s",
            _ => "ms",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Comparison {
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Le,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = ">=")]
    Ge,
}

impl Comparison {
    pub const ALL: [Comparison; 4] = [
        Comparison::Lt,
        Comparison::Le,
        Comparison::Gt,
        Comparison::Ge,
    ];

    pub fn symbol(&self) -> &'static str {
        match self {
            Comparison::Lt => "<",
            Comparison::Le => "<=",
            Comparison::Gt => ">",
            Comparison::Ge => ">=",
        }
    }

    pub fn holds(&self, actual: f64, limit: f64) -> bool {
        match self {
            Comparison::Lt => actual < limit,
            Comparison::Le => actual <= limit,
            Comparison::Gt => actual > limit,
            Comparison::Ge => actual >= limit,
        }
    }
}

/// Pass/fail criterion over the whole run, like a k6 threshold.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Threshold {
    pub metric: ThresholdMetric,
    pub op: Comparison,
    /// Milliseconds, percent or requests/s depending on the metric.
    pub value: f64,
}

impl Threshold {
    pub fn label(&self) -> String {
        format!(
            "{} {} {}{}",
            self.metric.label(),
            self.op.symbol(),
            trim_num(self.value),
            self.metric.unit()
        )
    }

    /// Parses k6-like expressions: `p95<500`, `p(99)<=800`, `avg<200`,
    /// `http_req_duration:p(95)<500`, `ttfb_p95<100`, `error_rate<1%`,
    /// `http_req_failed:rate<0.01`, `rps>100`, `checks>99%`.
    pub fn parse(s: &str) -> Result<Threshold, String> {
        let err = || {
            format!(
                "bad threshold '{s}' (e.g. p95<500, avg<200, error_rate<1%, rps>100, checks>99%)"
            )
        };
        let compact: String = s
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        let pos = compact.find(['<', '>']).ok_or_else(err)?;
        let (lhs, rest) = compact.split_at(pos);
        let (op, value) = if let Some(v) = rest.strip_prefix("<=") {
            (Comparison::Le, v)
        } else if let Some(v) = rest.strip_prefix(">=") {
            (Comparison::Ge, v)
        } else if let Some(v) = rest.strip_prefix('<') {
            (Comparison::Lt, v)
        } else {
            (Comparison::Gt, &rest[1..])
        };
        let (metric_name, agg) = match lhs.split_once(':') {
            Some((m, a)) => (m, a),
            None => ("", lhs),
        };
        let agg = agg.replace(['(', ')'], "");
        let is_fraction = matches!(metric_name, "http_req_failed" | "checks") && agg == "rate";
        let metric = match (metric_name, agg.as_str()) {
            ("" | "http_req_duration" | "duration", "avg") => ThresholdMetric::DurationAvg,
            ("" | "http_req_duration" | "duration", "min") => ThresholdMetric::DurationMin,
            ("" | "http_req_duration" | "duration", "med") => ThresholdMetric::DurationMed,
            ("" | "http_req_duration" | "duration", "max") => ThresholdMetric::DurationMax,
            ("" | "http_req_duration" | "duration", "p90") => ThresholdMetric::DurationP90,
            ("" | "http_req_duration" | "duration", "p95") => ThresholdMetric::DurationP95,
            ("" | "http_req_duration" | "duration", "p99") => ThresholdMetric::DurationP99,
            ("http_req_waiting" | "ttfb", "p95") | ("", "ttfb_p95") => ThresholdMetric::TtfbP95,
            ("http_req_failed", "rate") | ("", "error_rate" | "errors" | "http_req_failed") => {
                ThresholdMetric::ErrorRate
            }
            ("http_reqs", "rate") | ("", "rps" | "http_reqs") => ThresholdMetric::Rps,
            ("checks", "rate") | ("", "checks") => ThresholdMetric::ChecksRate,
            _ => return Err(err()),
        };
        let value = value.trim_end_matches('%').trim_end_matches("ms");
        let mut value: f64 = value.parse().map_err(|_| err())?;
        if is_fraction {
            value *= 100.0;
        }
        Ok(Threshold { metric, op, value })
    }
}

/// Formats a number without trailing zeros ("500", "0.5").
pub fn trim_num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// Run options edited in the Performance view (everything except the scenario).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoadOptions {
    pub profile: LoadProfile,
    /// Pause after each iteration.
    pub think_time_ms: u64,
    /// Per-request timeout; `None` waits indefinitely.
    pub timeout_ms: Option<u64>,
    pub checks: Vec<CheckRule>,
    pub thresholds: Vec<Threshold>,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            profile: LoadProfile::default(),
            think_time_ms: 0,
            timeout_ms: Some(30_000),
            checks: vec![CheckRule {
                request_id: None,
                check: Check::StatusInRange { min: 200, max: 299 },
            }],
            thresholds: vec![
                Threshold {
                    metric: ThresholdMetric::DurationP95,
                    op: Comparison::Lt,
                    value: 500.0,
                },
                Threshold {
                    metric: ThresholdMetric::ErrorRate,
                    op: Comparison::Lt,
                    value: 1.0,
                },
            ],
        }
    }
}

/// Requests run in order by each VU on every iteration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub name: String,
    pub requests: Vec<Request>,
}

impl Scenario {
    /// The whole collection, or the folder / request with `item_id`
    /// (requests depth-first in tree order).
    pub fn from_collection(c: &Collection, item_id: Option<&str>) -> Option<Scenario> {
        let (name, requests) = match item_id {
            None => (
                c.name.clone(),
                c.requests().into_iter().cloned().collect::<Vec<_>>(),
            ),
            Some(id) => match c.find(id)? {
                Item::Request(r) => (
                    format!("{} / {}", c.name, r.display_name()),
                    vec![r.clone()],
                ),
                Item::Folder(f) => {
                    let mut tmp = Collection::new(&f.name);
                    tmp.items = f.items.clone();
                    (
                        format!("{} / {}", c.name, f.name),
                        tmp.requests().into_iter().cloned().collect(),
                    )
                }
            },
        };
        Some(Scenario { name, requests })
    }
}

/// Parses "250ms", "30s", "1m30s", "2h" or a bare number of seconds.
pub fn parse_duration(s: &str) -> Result<Duration, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("empty duration".into());
    }
    if let Ok(secs) = s.parse::<f64>() {
        return Ok(Duration::from_secs_f64(secs.max(0.0)));
    }
    let mut total_ms = 0f64;
    let mut num = String::new();
    let mut chars = s.chars().peekable();
    let mut any = false;
    while let Some(ch) = chars.next() {
        if ch.is_ascii_digit() || ch == '.' {
            num.push(ch);
            continue;
        }
        let mut unit = ch.to_string();
        while let Some(&n) = chars.peek() {
            if n.is_ascii_alphabetic() {
                unit.push(n);
                chars.next();
            } else {
                break;
            }
        }
        let v: f64 = num.parse().map_err(|_| format!("bad duration '{s}'"))?;
        num.clear();
        total_ms += v * match unit.as_str() {
            "ms" => 1.0,
            "s" => 1000.0,
            "m" => 60_000.0,
            "h" => 3_600_000.0,
            _ => return Err(format!("bad duration unit '{unit}' in '{s}'")),
        };
        any = true;
    }
    if !num.is_empty() || !any {
        return Err(format!("bad duration '{s}' (use e.g. 500ms, 30s, 1m30s)"));
    }
    Ok(Duration::from_micros((total_ms * 1000.0) as u64))
}

/// "1m30s", "45s", "250ms".
pub fn format_duration_ms(ms: u64) -> String {
    if ms < 1000 {
        return format!("{ms}ms");
    }
    if !ms.is_multiple_of(1000) {
        return format!("{}s", trim_num(ms as f64 / 1000.0));
    }
    let s = ms / 1000;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    let mut out = String::new();
    if h > 0 {
        out.push_str(&format!("{h}h"));
    }
    if m > 0 {
        out.push_str(&format!("{m}m"));
    }
    if sec > 0 || out.is_empty() {
        out.push_str(&format!("{sec}s"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramping_interpolates_linearly() {
        let p = LoadProfile::RampingVus {
            start_vus: 0,
            stages: vec![
                Stage {
                    duration_ms: 1000,
                    target: 10,
                },
                Stage {
                    duration_ms: 1000,
                    target: 10,
                },
                Stage {
                    duration_ms: 2000,
                    target: 0,
                },
            ],
        };
        assert_eq!(p.max_vus(), 10);
        assert_eq!(p.duration(), Some(Duration::from_secs(4)));
        assert_eq!(p.vus_at(Duration::ZERO), 0);
        assert_eq!(p.vus_at(Duration::from_millis(500)), 5);
        assert_eq!(p.vus_at(Duration::from_millis(1500)), 10);
        assert_eq!(p.vus_at(Duration::from_millis(3000)), 5);
        assert_eq!(p.vus_at(Duration::from_secs(10)), 0);
        let it = LoadProfile::Iterations {
            vus: 8,
            iterations: 3,
        };
        assert_eq!(it.max_vus(), 3);
    }

    #[test]
    fn durations_parse_and_format() {
        assert_eq!(parse_duration("250ms").unwrap(), Duration::from_millis(250));
        assert_eq!(parse_duration("1m30s").unwrap(), Duration::from_secs(90));
        assert_eq!(parse_duration("2").unwrap(), Duration::from_secs(2));
        assert_eq!(parse_duration("1.5s").unwrap(), Duration::from_millis(1500));
        assert!(parse_duration("10x").is_err());
        assert!(parse_duration("10s5").is_err());
        assert_eq!(format_duration_ms(90_000), "1m30s");
        assert_eq!(format_duration_ms(1500), "1.5s");
        assert_eq!(format_duration_ms(250), "250ms");
    }

    #[test]
    fn thresholds_parse_k6_style() {
        let t = Threshold::parse("p(95)<500").unwrap();
        assert_eq!(
            (t.metric, t.op, t.value),
            (ThresholdMetric::DurationP95, Comparison::Lt, 500.0)
        );
        let t = Threshold::parse("http_req_duration: avg <= 200ms").unwrap();
        assert_eq!(
            (t.metric, t.op, t.value),
            (ThresholdMetric::DurationAvg, Comparison::Le, 200.0)
        );
        let t = Threshold::parse("http_req_failed:rate<0.01").unwrap();
        assert_eq!((t.metric, t.value), (ThresholdMetric::ErrorRate, 1.0));
        let t = Threshold::parse("error_rate<5%").unwrap();
        assert_eq!((t.metric, t.value), (ThresholdMetric::ErrorRate, 5.0));
        let t = Threshold::parse("rps>=100").unwrap();
        assert_eq!((t.metric, t.op), (ThresholdMetric::Rps, Comparison::Ge));
        assert_eq!(
            Threshold::parse("checks>99%").unwrap().metric,
            ThresholdMetric::ChecksRate
        );
        assert_eq!(
            Threshold::parse("ttfb_p95<100").unwrap().metric,
            ThresholdMetric::TtfbP95
        );
        assert!(Threshold::parse("p97<1").is_err());
        assert!(Threshold::parse("p95").is_err());
        assert_eq!(
            Threshold::parse("p95<500").unwrap().label(),
            "p(95) response time < 500ms"
        );
    }

    #[test]
    fn checks_parse() {
        assert_eq!(
            Check::parse("status=200").unwrap(),
            Check::StatusEquals { status: 200 }
        );
        assert_eq!(
            Check::parse("status=200-299").unwrap(),
            Check::StatusInRange { min: 200, max: 299 }
        );
        assert_eq!(
            Check::parse("body~ok").unwrap(),
            Check::BodyContains { text: "ok".into() }
        );
        assert_eq!(
            Check::parse("duration<1s").unwrap(),
            Check::ResponseTimeBelow { ms: 1000 }
        );
        assert_eq!(
            Check::parse("duration<500").unwrap(),
            Check::ResponseTimeBelow { ms: 500 }
        );
        assert_eq!(
            Check::parse("duration < 250ms").unwrap(),
            Check::ResponseTimeBelow { ms: 250 }
        );
        assert!(Check::parse("foo").is_err());
    }

    #[test]
    fn scenario_from_folder_keeps_order() {
        use crate::model::{Folder, Method};
        let mut c = Collection::new("API");
        let mut f = Folder::new("Users");
        f.items
            .push(Item::Request(Request::new(Method::Get, "http://h/a")));
        f.items
            .push(Item::Request(Request::new(Method::Post, "http://h/b")));
        let fid = f.id.clone();
        c.items.push(Item::Folder(f));
        c.items
            .push(Item::Request(Request::new(Method::Get, "http://h/c")));
        let all = Scenario::from_collection(&c, None).unwrap();
        let urls: Vec<_> = all.requests.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(urls, ["http://h/a", "http://h/b", "http://h/c"]);
        let folder = Scenario::from_collection(&c, Some(&fid)).unwrap();
        assert_eq!(folder.requests.len(), 2);
        assert_eq!(folder.name, "API / Users");
        assert!(Scenario::from_collection(&c, Some("nope")).is_none());
    }
}
