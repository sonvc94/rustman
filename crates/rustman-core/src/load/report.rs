//! Self-contained HTML report (inline CSS and SVG charts, no scripts).

use super::metrics::{LatencyStats, TimePoint};
use super::summary::{LoadSummary, fmt_bytes, fmt_ms, fmt_num};
use std::fmt::Write as _;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A named, coloured line and how to read its value from a point.
type Line<'a> = (&'a str, &'a str, fn(&TimePoint) -> f64);

/// A line chart of one or more series over the run's time axis.
fn chart(title: &str, unit: &str, series: &[TimePoint], lines: &[Line]) -> String {
    let (w, h, pad_l, pad_b, pad_t, pad_r) = (560.0, 200.0, 48.0, 24.0, 12.0, 12.0);
    let mut o = String::new();
    let _ = write!(o, "<div class=\"chart\"><h3>{}</h3>", esc(title));
    if series.is_empty() {
        o.push_str("<p class=\"muted\">No data</p></div>");
        return o;
    }
    let t_max = series.last().map_or(1.0, |p| p.t).max(1.0);
    let y_max = lines
        .iter()
        .flat_map(|(_, _, f)| series.iter().map(f))
        .fold(0.0f64, f64::max);
    let y_max = nice_ceiling(y_max);
    let x = |t: f64| pad_l + (t / t_max) * (w - pad_l - pad_r);
    let y = |v: f64| pad_t + (1.0 - v / y_max) * (h - pad_t - pad_b);
    let _ = write!(o, "<svg viewBox=\"0 0 {w} {h}\" role=\"img\">");
    for i in 0..=4 {
        let v = y_max * i as f64 / 4.0;
        let yy = y(v);
        let _ = write!(
            o,
            "<line x1=\"{pad_l}\" x2=\"{}\" y1=\"{yy:.1}\" y2=\"{yy:.1}\" class=\"grid\"/><text x=\"{}\" y=\"{:.1}\" class=\"axis\" text-anchor=\"end\">{}{}</text>",
            w - pad_r,
            pad_l - 6.0,
            yy + 4.0,
            short_num(v),
            unit
        );
    }
    for i in 0..=4 {
        let t = t_max * i as f64 / 4.0;
        let _ = write!(
            o,
            "<text x=\"{:.1}\" y=\"{}\" class=\"axis\" text-anchor=\"middle\">{:.0}s</text>",
            x(t),
            h - 6.0,
            t
        );
    }
    for (_, color, f) in lines {
        let pts: Vec<String> = series
            .iter()
            .map(|p| format!("{:.1},{:.1}", x(p.t), y(f(p))))
            .collect();
        let _ = write!(
            o,
            "<polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" points=\"{}\"/>",
            pts.join(" ")
        );
    }
    o.push_str("</svg><div class=\"legend\">");
    for (name, color, _) in lines {
        let _ = write!(
            o,
            "<span><i style=\"background:{color}\"></i>{}</span>",
            esc(name)
        );
    }
    o.push_str("</div></div>");
    o
}

fn nice_ceiling(v: f64) -> f64 {
    if v <= 0.0 {
        return 1.0;
    }
    let mag = 10f64.powf(v.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if v <= m * mag {
            return m * mag;
        }
    }
    10.0 * mag
}

fn short_num(v: f64) -> String {
    if v >= 1000.0 {
        format!("{:.1}k", v / 1000.0)
    } else if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

fn stats_cells(s: &LatencyStats) -> String {
    [s.min, s.avg, s.med, s.p90, s.p95, s.p99, s.max]
        .iter()
        .map(|v| format!("<td>{}</td>", fmt_ms(*v)))
        .collect()
}

impl LoadSummary {
    pub fn to_html(&self) -> String {
        let mut o = String::new();
        let status = self.status_label();
        let _ = write!(
            o,
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Rustman load test — {}</title><style>{CSS}</style></head><body>",
            esc(&self.scenario)
        );
        let _ = write!(
            o,
            "<header><h1>{}</h1><span class=\"badge {status}\">{}</span></header>",
            esc(&self.scenario),
            status.to_uppercase()
        );
        let _ = write!(
            o,
            "<p class=\"muted\">Started {} · {} · ran {:.1}s{}</p>",
            self.started_at.format("%Y-%m-%d %H:%M:%S UTC"),
            esc(&self.options.profile.describe()),
            self.duration_secs,
            if self.stopped {
                " · stopped early"
            } else {
                ""
            }
        );
        if let Some(e) = &self.error {
            let _ = write!(o, "<p class=\"error\">Error: {}</p>", esc(e));
        }
        for w in &self.warnings {
            let _ = write!(o, "<p class=\"warn\">⚠ {}</p>", esc(w));
        }

        let cards = [
            ("Requests", self.requests.to_string()),
            ("Requests/s", fmt_num(self.rps)),
            ("Avg response", fmt_ms(self.duration.avg)),
            ("p(95) response", fmt_ms(self.duration.p95)),
            ("Error rate", format!("{:.2}%", self.error_rate)),
            ("Iterations", self.iterations.to_string()),
            ("Max VUs", self.vus_max.to_string()),
            ("Data received", fmt_bytes(self.data_received)),
        ];
        o.push_str("<section class=\"cards\">");
        for (k, v) in cards {
            let _ = write!(
                o,
                "<div class=\"card\"><div class=\"k\">{k}</div><div class=\"v\">{v}</div></div>"
            );
        }
        o.push_str("</section>");

        o.push_str("<section class=\"charts\">");
        o.push_str(&chart(
            "Virtual users & requests/s",
            "",
            &self.series,
            &[
                ("VUs", "#8e5cd9", |p| p.vus as f64),
                ("Requests/s", "#f26b3a", |p| p.rps),
            ],
        ));
        o.push_str(&chart(
            "Response time",
            "ms",
            &self.series,
            &[("p50", "#2f80ed", |p| p.p50), ("p95", "#e04f8a", |p| p.p95)],
        ));
        o.push_str(&chart(
            "Error rate",
            "%",
            &self.series,
            &[("Errors %", "#c42b1c", |p| p.error_rate)],
        ));
        o.push_str("</section>");

        if !self.thresholds.is_empty() {
            o.push_str(
                "<h2>Thresholds</h2><table><tr><th></th><th>Threshold</th><th>Actual</th></tr>",
            );
            for t in &self.thresholds {
                let _ = write!(
                    o,
                    "<tr><td class=\"{}\">{}</td><td>{}</td><td>{}{}</td></tr>",
                    if t.passed { "ok" } else { "bad" },
                    if t.passed { "✓" } else { "✗" },
                    esc(&t.label),
                    fmt_num(t.actual),
                    t.threshold.metric.unit()
                );
            }
            o.push_str("</table>");
        }

        o.push_str("<h2>Latency</h2><table><tr><th>Metric</th><th>min</th><th>avg</th><th>med</th><th>p(90)</th><th>p(95)</th><th>p(99)</th><th>max</th></tr>");
        for (name, s) in [
            ("http_req_duration", &self.duration),
            ("http_req_waiting (TTFB)", &self.ttfb),
            ("iteration_duration", &self.iteration_duration),
        ] {
            let _ = write!(o, "<tr><td>{name}</td>{}</tr>", stats_cells(s));
        }
        o.push_str("</table>");

        o.push_str("<h2>Requests</h2><table><tr><th>Request</th><th>Reqs</th><th>Failed</th><th>Req/s</th><th>min</th><th>avg</th><th>med</th><th>p(90)</th><th>p(95)</th><th>p(99)</th><th>max</th><th>Statuses</th></tr>");
        for s in &self.steps {
            let statuses: Vec<String> =
                s.statuses.iter().map(|(c, n)| format!("{c}×{n}")).collect();
            let _ = write!(
                o,
                "<tr><td><b>{}</b> {}<div class=\"muted small\">{}</div></td><td>{}</td><td>{}</td><td>{}</td>{}<td>{}</td></tr>",
                esc(&s.method),
                esc(&s.name),
                esc(&s.url),
                s.requests,
                s.failed,
                fmt_num(s.rps),
                stats_cells(&s.duration),
                esc(&statuses.join(" "))
            );
            for (e, n) in s.errors.iter().take(5) {
                let _ = write!(
                    o,
                    "<tr><td colspan=\"12\" class=\"bad small\">×{n} {}</td></tr>",
                    esc(e)
                );
            }
        }
        o.push_str("</table>");

        if self.steps.iter().any(|s| !s.checks.is_empty()) {
            let _ = write!(
                o,
                "<h2>Checks <span class=\"muted\">{:.2}% passed</span></h2><table><tr><th></th><th>Request</th><th>Check</th><th>Passed</th><th>Failed</th></tr>",
                self.checks_rate()
            );
            for s in &self.steps {
                for c in &s.checks {
                    let _ = write!(
                        o,
                        "<tr><td class=\"{}\">{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                        if c.fails == 0 { "ok" } else { "bad" },
                        if c.fails == 0 { "✓" } else { "✗" },
                        esc(&s.name),
                        esc(&c.label),
                        c.passes,
                        c.fails
                    );
                }
            }
            o.push_str("</table>");
        }
        let _ = write!(
            o,
            "<h2>Data</h2><table><tr><td>Sent</td><td>{}</td></tr><tr><td>Received</td><td>{}</td></tr></table>",
            fmt_bytes(self.data_sent),
            fmt_bytes(self.data_received)
        );
        o.push_str("<footer class=\"muted small\">Generated by Rustman</footer></body></html>");
        o
    }
}

const CSS: &str = "body{font-family:-apple-system,Segoe UI,Helvetica,Arial,sans-serif;margin:32px auto;max-width:1180px;padding:0 24px;color:#212121;background:#fff}\
header{display:flex;align-items:center;gap:12px}h1{font-size:22px;margin:0}h2{font-size:16px;margin:28px 0 8px}h3{font-size:13px;margin:0 0 6px;color:#555}\
.muted{color:#6b6b6b}.small{font-size:12px}.badge{padding:3px 10px;border-radius:12px;font-size:12px;font-weight:700;color:#fff}\
.badge.passed{background:#007f31}.badge.failed,.badge.error{background:#c42b1c}.badge.stopped{background:#ad7a03}\
.cards{display:grid;grid-template-columns:repeat(4,1fr);gap:12px;margin:18px 0}.card{border:1px solid #e0e0e0;border-radius:8px;padding:12px}\
.card .k{font-size:12px;color:#6b6b6b}.card .v{font-size:22px;font-weight:600;margin-top:4px}\
.charts{display:grid;grid-template-columns:1fr 1fr;gap:16px}.chart{border:1px solid #e0e0e0;border-radius:8px;padding:12px}\
svg{width:100%;height:auto}.grid{stroke:#eee}.axis{font-size:10px;fill:#888}.legend span{margin-right:14px;font-size:12px}\
.legend i{display:inline-block;width:10px;height:10px;border-radius:2px;margin-right:5px}\
table{border-collapse:collapse;width:100%;font-size:13px}th,td{border-bottom:1px solid #eee;padding:6px 8px;text-align:left}th{color:#6b6b6b;font-weight:600}\
.ok{color:#007f31;font-weight:700}.bad{color:#c42b1c;font-weight:700}.error{color:#c42b1c}.warn{color:#ad7a03}";
