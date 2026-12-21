//! The load engine: schedules virtual users as tokio tasks, each looping
//! over the scenario's requests, and aggregates their results.

use super::config::{Check, LoadOptions, LoadProfile, Scenario};
use super::metrics::{Metrics, StepMetrics};
use super::summary::{LoadSummary, RunMeta};
use crate::http::{
    EngineOptions, HttpEngine, PreparedBody, PreparedPart, PreparedRequest, prepare,
};
use crate::model::{Request, new_id};
use crate::vars::VarContext;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, watch};

/// How long in-flight iterations may finish after the planned end
/// (k6 `gracefulStop`). Stopping by hand aborts them at once.
pub const GRACEFUL_STOP: Duration = Duration::from_secs(30);

/// Everything needed to run a load test.
#[derive(Debug, Clone)]
pub struct LoadTest {
    pub scenario: Scenario,
    pub options: LoadOptions,
    pub vars: VarContext,
    /// Redirect and TLS options; the timeout comes from `options.timeout_ms`.
    pub engine: EngineOptions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
    /// Planned end reached (or stop requested); waiting for in-flight iterations.
    Stopping,
    Finished,
}

impl Phase {
    fn from_u8(v: u8) -> Phase {
        match v {
            0 => Phase::Starting,
            1 => Phase::Running,
            2 => Phase::Stopping,
            _ => Phase::Finished,
        }
    }
}

struct Inner {
    stop: AtomicBool,
    notify: Notify,
    phase: AtomicU8,
    metrics: Mutex<Metrics>,
    meta: Mutex<Option<RunMeta>>,
    start: Mutex<Option<Instant>>,
}

/// Shared handle to a run: stop it and read live metrics from any thread.
#[derive(Clone)]
pub struct RunControl {
    inner: Arc<Inner>,
}

impl Default for RunControl {
    fn default() -> Self {
        Self::new()
    }
}

impl RunControl {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                stop: AtomicBool::new(false),
                notify: Notify::new(),
                phase: AtomicU8::new(0),
                metrics: Mutex::new(Metrics::default()),
                meta: Mutex::new(None),
                start: Mutex::new(None),
            }),
        }
    }

    /// Asks the run to stop now; in-flight requests are abandoned.
    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        self.inner.notify.notify_one();
    }

    pub fn is_stopped(&self) -> bool {
        self.inner.stop.load(Ordering::SeqCst)
    }

    pub fn phase(&self) -> Phase {
        Phase::from_u8(self.inner.phase.load(Ordering::SeqCst))
    }

    fn set_phase(&self, p: Phase) {
        self.inner.phase.store(p as u8, Ordering::SeqCst);
    }

    pub fn elapsed(&self) -> Duration {
        self.inner
            .start
            .lock()
            .ok()
            .and_then(|s| *s)
            .map(|s| s.elapsed())
            .unwrap_or_default()
    }

    fn with_metrics<R>(&self, f: impl FnOnce(&mut Metrics) -> R) -> R {
        let mut g = self.inner.metrics.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g)
    }

    /// VUs currently running (or draining).
    pub fn active_vus(&self) -> u32 {
        self.with_metrics(|m| m.vus)
    }

    /// Summary of the run so far (thresholds evaluated on current values).
    pub fn snapshot(&self) -> Option<LoadSummary> {
        let meta = self.inner.meta.lock().ok()?.clone()?;
        let elapsed = self.elapsed();
        Some(self.with_metrics(|m| LoadSummary::build(&meta, m, elapsed, false, None)))
    }
}

struct Step {
    prepared: PreparedRequest,
    /// Set when the request uses dynamic variables: it is prepared again
    /// for every iteration so each one gets fresh values.
    fresh: Option<Request>,
    checks: Vec<Check>,
    sent: u64,
}

struct Shared {
    steps: Vec<Step>,
    vars: VarContext,
    engine: HttpEngine,
    ctl: RunControl,
    target: AtomicU32,
    remaining: Option<AtomicU64>,
    think: Duration,
}

/// Approximate request size on the wire (request line, headers, body).
pub fn wire_size(p: &PreparedRequest) -> u64 {
    let (target, host) = match url::Url::parse(&p.url) {
        Ok(u) => {
            let mut t = u.path().to_string();
            if let Some(q) = u.query() {
                t.push('?');
                t.push_str(q);
            }
            (
                t.len(),
                u.host_str().map_or(0, str::len) + u.port().map_or(0, |_| 6),
            )
        }
        Err(_) => (p.url.len(), 0),
    };
    let line = p.method.as_str().len() + 1 + target + 11;
    let headers: usize = p
        .headers
        .iter()
        .map(|(k, v)| k.len() + v.len() + 4)
        .sum::<usize>()
        + 8
        + host
        + 14
        + crate::http::USER_AGENT.len()
        + 2;
    let body = match &p.body {
        PreparedBody::None => 0,
        PreparedBody::Bytes(b) => b.len(),
        PreparedBody::Multipart(parts) => parts
            .iter()
            .map(|part| match part {
                PreparedPart::Text { name, value } => name.len() + value.len() + 100,
                PreparedPart::File { name, path } => {
                    name.len() + 100 + std::fs::metadata(path).map_or(0, |m| m.len() as usize)
                }
            })
            .sum(),
    };
    (line + headers + body) as u64
}

async fn vu(id: u32, sh: Arc<Shared>, mut ending: watch::Receiver<bool>) {
    loop {
        if *ending.borrow() {
            return;
        }
        if id >= sh.target.load(Ordering::SeqCst) {
            // Parked by a ramp-down; wake up if the target rises again.
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(20)) => {}
                _ = ending.changed() => {}
            }
            continue;
        }
        if let Some(rem) = &sh.remaining
            && rem
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_err()
        {
            return;
        }
        let it_start = Instant::now();
        for (i, step) in sh.steps.iter().enumerate() {
            let fresh = step.fresh.as_ref().map(|r| prepare(r, &sh.vars));
            let res = sh
                .engine
                .execute(fresh.as_ref().unwrap_or(&step.prepared))
                .await;
            let checks: Vec<bool> = step.checks.iter().map(|c| c.evaluate(&res)).collect();
            sh.ctl
                .with_metrics(|m| m.record(i, step.sent, &res, &checks));
        }
        let d = it_start.elapsed();
        sh.ctl.with_metrics(|m| m.record_iteration(d));
        if !sh.think.is_zero() {
            tokio::select! {
                _ = tokio::time::sleep(sh.think) => {}
                _ = ending.changed() => {}
            }
        }
    }
}

/// Runs the load test to completion (or until [`RunControl::stop`]) and
/// returns its summary. Must be called within a tokio runtime; VUs are
/// spawned as tasks on it.
pub async fn run(test: LoadTest, ctl: RunControl) -> LoadSummary {
    let LoadTest {
        scenario,
        options,
        vars,
        engine,
    } = test;
    let mut meta = RunMeta {
        id: new_id(),
        scenario: scenario.name.clone(),
        started_at: chrono::Utc::now(),
        options: options.clone(),
        warnings: Vec::new(),
    };

    let mut engine_opts = engine;
    engine_opts.timeout = options
        .timeout_ms
        .filter(|t| *t > 0)
        .map(Duration::from_millis);
    let fail = |meta: &RunMeta, msg: String| {
        ctl.set_phase(Phase::Finished);
        LoadSummary::build(meta, &Metrics::default(), Duration::ZERO, false, Some(msg))
    };
    let engine = match HttpEngine::new(&engine_opts) {
        Ok(e) => e,
        Err(e) => return fail(&meta, e.to_string()),
    };
    if scenario.requests.is_empty() {
        return fail(&meta, "The scenario has no requests".into());
    }
    if options.profile.max_vus() == 0 {
        return fail(&meta, "The load profile has no virtual users".into());
    }

    let mut step_metrics = Vec::new();
    let steps: Vec<Step> = scenario
        .requests
        .iter()
        .map(|r| {
            let prepared = prepare(r, &vars);
            if !prepared.unresolved.is_empty() {
                meta.warnings.push(format!(
                    "{}: unresolved variables sent as-is: {}",
                    r.display_name(),
                    prepared.unresolved.join(", ")
                ));
            }
            let checks: Vec<Check> = options
                .checks
                .iter()
                .filter(|c| c.request_id.as_deref().is_none_or(|id| id == r.id))
                .map(|c| c.check.clone())
                .collect();
            step_metrics.push(StepMetrics::new(
                r.display_name().to_string(),
                r.method.as_str().to_string(),
                prepared.url.clone(),
                checks.iter().map(Check::label).collect(),
            ));
            Step {
                sent: wire_size(&prepared),
                fresh: prepared.dynamic.then(|| r.clone()),
                prepared,
                checks,
            }
        })
        .collect();

    ctl.with_metrics(|m| *m = Metrics::new(step_metrics));
    if let Ok(mut g) = ctl.inner.meta.lock() {
        *g = Some(meta.clone());
    }
    let start = Instant::now();
    if let Ok(mut g) = ctl.inner.start.lock() {
        *g = Some(start);
    }
    ctl.set_phase(Phase::Running);

    let profile = options.profile.clone();
    let shared = Arc::new(Shared {
        steps,
        vars,
        engine,
        ctl: ctl.clone(),
        target: AtomicU32::new(0),
        remaining: match profile {
            LoadProfile::Iterations { iterations, .. } => Some(AtomicU64::new(iterations)),
            _ => None,
        },
        think: Duration::from_millis(options.think_time_ms),
    });
    let (end_tx, end_rx) = watch::channel(false);
    let planned = profile.duration();
    let max_vus = profile.max_vus();
    let mut handles: Vec<tokio::task::JoinHandle<()>> = Vec::new();
    let mut interval = tokio::time::interval(Duration::from_millis(100));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = interval.tick() => {}
            _ = ctl.inner.notify.notified() => {}
        }
        let elapsed = start.elapsed();
        if ctl.is_stopped() || planned.is_some_and(|p| elapsed >= p) {
            break;
        }
        if shared.remaining.is_some()
            && handles.len() as u32 >= max_vus
            && handles.iter().all(|h| h.is_finished())
        {
            break;
        }
        let target = profile.vus_at(elapsed);
        shared.target.store(target, Ordering::SeqCst);
        while (handles.len() as u32) < target {
            let id = handles.len() as u32;
            handles.push(tokio::spawn(vu(id, shared.clone(), end_rx.clone())));
        }
        let active = target.min(handles.len() as u32);
        ctl.with_metrics(|m| {
            m.set_vus(active);
            m.tick(elapsed, false);
        });
    }

    // Let in-flight iterations finish (unless stopped by hand).
    let _ = end_tx.send(true);
    ctl.set_phase(Phase::Stopping);
    let deadline = Instant::now() + GRACEFUL_STOP;
    loop {
        let pending = handles.iter().filter(|h| !h.is_finished()).count() as u32;
        if pending == 0 || ctl.is_stopped() || Instant::now() >= deadline {
            break;
        }
        // VUs keep their last count while draining.
        ctl.with_metrics(|m| m.tick(start.elapsed(), false));
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(25)) => {}
            _ = ctl.inner.notify.notified() => {}
        }
    }
    for h in &handles {
        h.abort();
    }
    for h in handles {
        let _ = h.await;
    }
    let elapsed = start.elapsed();
    let stopped = ctl.is_stopped();
    let summary = ctl.with_metrics(|m| {
        m.tick(elapsed, true);
        LoadSummary::build(&meta, m, elapsed, stopped, None)
    });
    ctl.set_phase(Phase::Finished);
    summary
}
