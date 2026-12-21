//! Headless `run` command: load a collection file, run the load test and
//! print the k6-style summary. Exit codes: 0 passed, 99 a threshold
//! failed (as k6), 1 usage or run error.

use super::config::{
    Check, CheckRule, LoadOptions, LoadProfile, Scenario, Stage, Threshold, parse_duration,
};
use super::runner::{LoadTest, RunControl, run};
use super::summary::{LoadSummary, fmt_ms};
use crate::http::EngineOptions;
use crate::model::{Collection, Item, KeyValue};
use crate::vars::VarContext;
use std::io::{IsTerminal, Write};
use std::time::Duration;

pub const EXIT_THRESHOLDS_FAILED: i32 = 99;

pub const USAGE: &str = "\
Usage: rustman run <collection.json> [options]

Runs a load test over a Postman v2.1 or Rustman collection file and prints a
k6-style summary. Exits 0 when every threshold passes, 99 when one fails and
1 on errors.

Scenario:
  --item <name|id>        run only this folder or request (default: whole collection)
  --env <file>            environment file (Postman environment or Rustman JSON)
  --var <key=value>       set a variable (repeatable, overrides the environment)
Load profile (pick one; default is 1 iteration):
  --vus <n>               virtual users (default 1)
  --duration <30s>        constant VUs for this long
  --iterations <n>        total iterations shared by the VUs
  --stage <30s:20>        ramp to 20 VUs over 30s (repeatable, like k6 stages)
Options:
  --think <100ms>         pause between iterations of each VU
  --timeout <10s>         per-request timeout (default 30s, 0 = none)
  --check <expr>          check every response: status=200, status=200-299,
                          body~text, duration<500 (repeatable)
  --threshold <expr>      pass/fail rule: p95<500, p(99)<1000, avg<200, med<100,
                          max<2000, ttfb_p95<100, error_rate<1%, rps>50,
                          checks>99% (repeatable)
  --insecure              do not verify TLS certificates
  --no-redirects          do not follow redirects
  --out-json <file>       write the summary as JSON
  --out-html <file>       write an HTML report
  --quiet                 no live progress line
";

#[derive(Debug, Default)]
struct Args {
    file: Option<String>,
    item: Option<String>,
    env: Option<String>,
    vars: Vec<KeyValue>,
    vus: Option<u32>,
    duration: Option<Duration>,
    iterations: Option<u64>,
    stages: Vec<Stage>,
    think: Option<Duration>,
    timeout: Option<Duration>,
    checks: Vec<Check>,
    thresholds: Vec<Threshold>,
    insecure: bool,
    no_redirects: bool,
    out_json: Option<String>,
    out_html: Option<String>,
    quiet: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = |name: &str| -> Result<String, String> {
            inline
                .clone()
                .or_else(|| it.next().cloned())
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match flag {
            "--item" => a.item = Some(value(flag)?),
            "--env" | "-e" => a.env = Some(value(flag)?),
            "--var" => {
                let v = value(flag)?;
                let (k, val) = v
                    .split_once('=')
                    .ok_or_else(|| format!("--var expects key=value, got '{v}'"))?;
                a.vars.push(KeyValue::new(k, val));
            }
            "--vus" | "-u" => {
                a.vus = Some(value(flag)?.parse().map_err(|_| "--vus expects a number")?)
            }
            "--duration" | "-d" => a.duration = Some(parse_duration(&value(flag)?)?),
            "--iterations" | "-i" => {
                a.iterations = Some(
                    value(flag)?
                        .parse()
                        .map_err(|_| "--iterations expects a number")?,
                )
            }
            "--stage" | "-s" => {
                let v = value(flag)?;
                let (d, t) = v
                    .split_once(':')
                    .ok_or_else(|| format!("--stage expects duration:target, got '{v}'"))?;
                a.stages.push(Stage {
                    duration_ms: parse_duration(d)?.as_millis() as u64,
                    target: t
                        .trim()
                        .parse()
                        .map_err(|_| format!("bad stage target in '{v}'"))?,
                });
            }
            "--think" => a.think = Some(parse_duration(&value(flag)?)?),
            "--timeout" => a.timeout = Some(parse_duration(&value(flag)?)?),
            "--check" => a.checks.push(Check::parse(&value(flag)?)?),
            "--threshold" => a.thresholds.push(Threshold::parse(&value(flag)?)?),
            "--insecure" | "-k" => a.insecure = true,
            "--no-redirects" => a.no_redirects = true,
            "--out-json" => a.out_json = Some(value(flag)?),
            "--out-html" => a.out_html = Some(value(flag)?),
            "--quiet" | "-q" => a.quiet = true,
            f if f.starts_with('-') => return Err(format!("unknown option {f}")),
            _ => {
                if a.file.is_some() {
                    return Err(format!("unexpected argument '{arg}'"));
                }
                a.file = Some(arg.clone());
            }
        }
    }
    Ok(a)
}

/// Reads a Postman v2.1 collection, a Rustman collection, or a Rustman
/// `collections.json` (first collection).
pub fn load_collection(text: &str) -> Result<Collection, String> {
    if let Ok(c) = crate::postman::import_collection(text) {
        return Ok(c);
    }
    if let Ok(c) = serde_json::from_str::<Collection>(text) {
        return Ok(c);
    }
    if let Ok(mut v) = serde_json::from_str::<Vec<Collection>>(text)
        && !v.is_empty()
    {
        return Ok(v.remove(0));
    }
    Err("not a Postman v2.1 or Rustman collection".into())
}

/// Reads variables from a Postman environment (`values`) or a Rustman
/// environment (`variables`) / `environments.json` (active environment).
pub fn load_env(text: &str) -> Result<Vec<KeyValue>, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let rows = |arr: &serde_json::Value| -> Vec<KeyValue> {
        arr.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|r| {
                        let k = r.get("key")?.as_str()?;
                        let val = match r.get("value") {
                            Some(serde_json::Value::String(s)) => s.clone(),
                            Some(other) => other.to_string(),
                            None => String::new(),
                        };
                        let mut kv = KeyValue::new(k, val);
                        kv.enabled = r.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true);
                        Some(kv)
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    if let Some(vals) = v.get("values") {
        return Ok(rows(vals));
    }
    if let Some(vals) = v.get("variables") {
        return Ok(rows(vals));
    }
    if let Some(envs) = v.get("environments").and_then(|e| e.as_array()) {
        let active = v.get("active").and_then(|a| a.as_str());
        let env = envs
            .iter()
            .find(|e| active.is_some_and(|id| e.get("id").and_then(|i| i.as_str()) == Some(id)))
            .or(envs.first());
        let mut out = env
            .and_then(|e| e.get("variables"))
            .map(rows)
            .unwrap_or_default();
        if let Some(g) = v.get("globals") {
            out.extend(rows(g));
        }
        return Ok(out);
    }
    Err("no 'values' or 'variables' array found".into())
}

fn find_item_id(items: &[Item], key: &str) -> Option<String> {
    for it in items {
        if it.id() == key || it.name() == key {
            return Some(it.id().to_string());
        }
        if let Item::Folder(f) = it
            && let Some(id) = find_item_id(&f.items, key)
        {
            return Some(id);
        }
    }
    None
}

fn build(a: &Args) -> Result<(LoadTest, Option<String>, Option<String>, bool), String> {
    let file = a.file.as_deref().ok_or("missing <collection.json>")?;
    let text = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let collection = load_collection(&text).map_err(|e| format!("{file}: {e}"))?;
    let item_id = match &a.item {
        Some(key) => Some(
            find_item_id(&collection.items, key)
                .ok_or_else(|| format!("no folder or request named '{key}'"))?,
        ),
        None => None,
    };
    let scenario =
        Scenario::from_collection(&collection, item_id.as_deref()).ok_or("scenario not found")?;
    let env = match &a.env {
        Some(p) => {
            let t = std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?;
            load_env(&t).map_err(|e| format!("{p}: {e}"))?
        }
        None => Vec::new(),
    };
    let vars = VarContext::new()
        .with_scope(&a.vars)
        .with_scope(&env)
        .with_scope(&collection.variables);

    let vus = a.vus.unwrap_or(1);
    let modes = [
        a.duration.is_some(),
        a.iterations.is_some(),
        !a.stages.is_empty(),
    ];
    if modes.iter().filter(|m| **m).count() > 1 {
        return Err("use only one of --duration, --iterations and --stage".into());
    }
    let profile = if let Some(d) = a.duration {
        LoadProfile::ConstantVus {
            vus,
            duration_ms: d.as_millis() as u64,
        }
    } else if !a.stages.is_empty() {
        LoadProfile::RampingVus {
            start_vus: a.vus.unwrap_or(0),
            stages: a.stages.clone(),
        }
    } else {
        LoadProfile::Iterations {
            vus,
            iterations: a.iterations.unwrap_or(vus as u64),
        }
    };
    let options = LoadOptions {
        profile,
        think_time_ms: a.think.map_or(0, |d| d.as_millis() as u64),
        timeout_ms: Some(a.timeout.map_or(30_000, |d| d.as_millis() as u64)).filter(|t| *t > 0),
        checks: a
            .checks
            .iter()
            .map(|c| CheckRule {
                request_id: None,
                check: c.clone(),
            })
            .collect(),
        thresholds: a.thresholds.clone(),
    };
    let engine = EngineOptions {
        follow_redirects: !a.no_redirects,
        verify_tls: !a.insecure,
        ..Default::default()
    };
    Ok((
        LoadTest {
            scenario,
            options,
            vars,
            engine,
        },
        a.out_json.clone(),
        a.out_html.clone(),
        a.quiet,
    ))
}

fn progress_line(ctl: &RunControl, planned: Option<Duration>) -> Option<String> {
    let s = ctl.snapshot()?;
    let vus = s.series.last().map_or(0, |p| p.vus);
    let elapsed = ctl.elapsed().as_secs_f64();
    let time = match planned {
        Some(p) => format!("{elapsed:>5.1}s/{:.0}s", p.as_secs_f64()),
        None => format!("{elapsed:>5.1}s"),
    };
    Some(format!(
        "running [{time}]  {vus:>4} VUs  {:>7} reqs  {:>8.1} req/s  p95={:<9}  errors {:.2}%",
        s.requests,
        s.rps,
        fmt_ms(s.duration.p95),
        s.error_rate
    ))
}

/// Entry point for `rustman run ...`; returns the process exit code.
pub fn main(args: &[String]) -> i32 {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return if args.is_empty() { 1 } else { 0 };
    }
    let parsed = match parse_args(args).and_then(|a| build(&a)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return 1;
        }
    };
    let (test, out_json, out_html, quiet) = parsed;
    crate::http::ensure_crypto_provider();
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: cannot start runtime: {e}");
            return 1;
        }
    };
    let planned = test.options.profile.duration();
    let live = !quiet && std::io::stderr().is_terminal();
    eprintln!(
        "rustman: {} ({} requests) · {}",
        test.scenario.name,
        test.scenario.requests.len(),
        test.options.profile.describe()
    );
    let summary: LoadSummary = rt.block_on(async {
        let ctl = RunControl::new();
        let task = tokio::spawn(run(test, ctl.clone()));
        let stopper = ctl.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                stopper.stop();
            }
        });
        let mut task = task;
        loop {
            tokio::select! {
                res = &mut task => {
                    if live {
                        eprintln!();
                    }
                    return res.unwrap_or_else(|e| panic!("load runner failed: {e}"));
                }
                _ = tokio::time::sleep(Duration::from_millis(500)) => {
                    if live && let Some(line) = progress_line(&ctl, planned) {
                        eprint!("\r{line}");
                        let _ = std::io::stderr().flush();
                    }
                }
            }
        }
    });
    print!("{}", summary.to_text());
    if let Some(p) = out_json {
        match std::fs::write(&p, summary.to_json()) {
            Ok(()) => eprintln!("summary JSON written to {p}"),
            Err(e) => eprintln!("error: cannot write {p}: {e}"),
        }
    }
    if let Some(p) = out_html {
        match std::fs::write(&p, summary.to_html()) {
            Ok(()) => eprintln!("HTML report written to {p}"),
            Err(e) => eprintln!("error: cannot write {p}: {e}"),
        }
    }
    if summary.error.is_some() {
        1
    } else if summary.passed {
        0
    } else {
        EXIT_THRESHOLDS_FAILED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses_run_arguments() {
        let a = parse_args(&s(&[
            "c.json",
            "--vus",
            "5",
            "--stage=10s:5",
            "--stage",
            "5s:0",
            "--threshold",
            "p95<300",
            "--check",
            "status=200",
            "--var",
            "base=http://x",
        ]))
        .unwrap();
        assert_eq!(a.file.as_deref(), Some("c.json"));
        assert_eq!(a.vus, Some(5));
        assert_eq!(a.stages.len(), 2);
        assert_eq!(
            a.stages[0],
            Stage {
                duration_ms: 10_000,
                target: 5
            }
        );
        assert_eq!(a.thresholds.len(), 1);
        assert_eq!(a.vars[0].value, "http://x");
        assert!(parse_args(&s(&["--bogus"])).is_err());
        assert!(parse_args(&s(&["--vus"])).is_err());
    }

    #[test]
    fn reads_postman_environment() {
        let env = r#"{"name":"E","values":[{"key":"a","value":"1","enabled":true},{"key":"b","value":"2","enabled":false}]}"#;
        let v = load_env(env).unwrap();
        assert_eq!(v.len(), 2);
        assert!(v[0].enabled && !v[1].enabled);
    }
}
