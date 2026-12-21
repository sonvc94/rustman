//! Performance (load test) tabs: the editable configuration, a running test
//! and the result being shown. The engine itself is `rustman_core::load`.

use crate::app::{RustmanApp, ToastKind};
use crate::tabs::{SidebarSection, Tab, TabKind};
use rustman_core::Item;
use rustman_core::load::{
    Check, CheckRule, LOAD_RUNS_LIMIT, LoadOptions, LoadProfile, LoadSummary, LoadTest, RunControl,
    Scenario, Stage, Threshold, run,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProfileKind {
    /// Fixed VUs for a duration.
    #[default]
    Constant,
    /// Fixed number of iterations shared by the VUs.
    Iterations,
    /// VUs ramp between stage targets.
    Ramping,
}

impl ProfileKind {
    pub const ALL: [ProfileKind; 3] = [
        ProfileKind::Constant,
        ProfileKind::Iterations,
        ProfileKind::Ramping,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ProfileKind::Constant => "Fixed VUs",
            ProfileKind::Iterations => "Fixed iterations",
            ProfileKind::Ramping => "Ramp up / down",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            ProfileKind::Constant => {
                "A fixed number of virtual users loop over the scenario for the test duration."
            }
            ProfileKind::Iterations => {
                "Virtual users share a fixed number of scenario iterations, then the test ends."
            }
            ProfileKind::Ramping => {
                "Virtual users ramp linearly to each stage target over the stage duration."
            }
        }
    }
}

/// Everything the Performance view edits; persisted with the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerfConfig {
    pub collection_id: Option<String>,
    /// Folder or request in the collection; `None` runs the whole collection.
    pub item_id: Option<String>,
    pub kind: ProfileKind,
    pub vus: u32,
    pub duration_ms: u64,
    pub iterations: u64,
    pub start_vus: u32,
    pub stages: Vec<Stage>,
    pub think_time_ms: u64,
    /// 0 disables the per-request timeout.
    pub timeout_ms: u64,
    pub checks: Vec<CheckRule>,
    pub thresholds: Vec<Threshold>,
}

impl Default for PerfConfig {
    fn default() -> Self {
        let o = LoadOptions::default();
        Self {
            collection_id: None,
            item_id: None,
            kind: ProfileKind::Constant,
            vus: 10,
            duration_ms: 30_000,
            iterations: 100,
            start_vus: 0,
            stages: vec![
                Stage {
                    duration_ms: 10_000,
                    target: 10,
                },
                Stage {
                    duration_ms: 20_000,
                    target: 10,
                },
                Stage {
                    duration_ms: 10_000,
                    target: 0,
                },
            ],
            think_time_ms: 0,
            timeout_ms: o.timeout_ms.unwrap_or(0),
            checks: o.checks,
            thresholds: o.thresholds,
        }
    }
}

impl PerfConfig {
    pub fn for_target(collection_id: Option<String>, item_id: Option<String>) -> Self {
        Self {
            collection_id,
            item_id,
            ..Self::default()
        }
    }

    pub fn profile(&self) -> LoadProfile {
        match self.kind {
            ProfileKind::Constant => LoadProfile::ConstantVus {
                vus: self.vus,
                duration_ms: self.duration_ms,
            },
            ProfileKind::Iterations => LoadProfile::Iterations {
                vus: self.vus,
                iterations: self.iterations,
            },
            ProfileKind::Ramping => LoadProfile::RampingVus {
                start_vus: self.start_vus,
                stages: self.stages.clone(),
            },
        }
    }

    pub fn options(&self) -> LoadOptions {
        LoadOptions {
            profile: self.profile(),
            think_time_ms: self.think_time_ms,
            timeout_ms: (self.timeout_ms > 0).then_some(self.timeout_ms),
            checks: self.checks.clone(),
            thresholds: self.thresholds.clone(),
        }
    }

    /// Copies the settings of a past run back into the editor.
    pub fn load_options(&mut self, o: &LoadOptions) {
        match &o.profile {
            LoadProfile::ConstantVus { vus, duration_ms } => {
                self.kind = ProfileKind::Constant;
                self.vus = *vus;
                self.duration_ms = *duration_ms;
            }
            LoadProfile::Iterations { vus, iterations } => {
                self.kind = ProfileKind::Iterations;
                self.vus = *vus;
                self.iterations = *iterations;
            }
            LoadProfile::RampingVus { start_vus, stages } => {
                self.kind = ProfileKind::Ramping;
                self.start_vus = *start_vus;
                self.stages = stages.clone();
            }
        }
        self.think_time_ms = o.think_time_ms;
        self.timeout_ms = o.timeout_ms.unwrap_or(0);
        self.checks = o.checks.clone();
        self.thresholds = o.thresholds.clone();
    }
}

/// A check kind's editor label and its default value.
pub type CheckKind = (&'static str, fn() -> Check);

/// The kinds of check offered in the editor, with a fresh default each.
pub const CHECK_KINDS: [CheckKind; 4] = [
    ("Status equals", || Check::StatusEquals { status: 200 }),
    ("Status in range", || Check::StatusInRange {
        min: 200,
        max: 299,
    }),
    ("Body contains", || Check::BodyContains {
        text: String::new(),
    }),
    ("Response time below", || Check::ResponseTimeBelow {
        ms: 500,
    }),
];

pub fn check_kind_index(c: &Check) -> usize {
    match c {
        Check::StatusEquals { .. } => 0,
        Check::StatusInRange { .. } => 1,
        Check::BodyContains { .. } => 2,
        Check::ResponseTimeBelow { .. } => 3,
    }
}

/// A test running on the load runtime.
pub struct ActiveRun {
    pub ctl: RunControl,
    /// Latest snapshot for the live view.
    pub live: Option<LoadSummary>,
    pub live_vus: u32,
    pub last_poll: Instant,
    /// Planned length, for the progress bar (`None` for iteration runs).
    pub planned_secs: Option<f64>,
    pub planned_iterations: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResultView {
    #[default]
    Overview,
    Requests,
    Checks,
}

pub struct PerfTab {
    pub config: PerfConfig,
    pub run: Option<ActiveRun>,
    /// Finished run on display (the last run, or one opened from history).
    pub result: Option<Box<LoadSummary>>,
    pub view: ResultView,
}

impl PerfTab {
    pub fn new(config: PerfConfig) -> Self {
        Self {
            config,
            run: None,
            result: None,
            view: ResultView::Overview,
        }
    }

    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }
}

/// Items of a tree depth-first, with their nesting depth.
pub fn flatten_items(items: &[Item]) -> Vec<(usize, &Item)> {
    fn walk<'a>(items: &'a [Item], depth: usize, out: &mut Vec<(usize, &'a Item)>) {
        for i in items {
            out.push((depth, i));
            if let Item::Folder(f) = i {
                walk(&f.items, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(items, 0, &mut out);
    out
}

/// A finished run, delivered from the load runtime to the UI thread.
pub struct LoadDone {
    pub tab_id: u64,
    pub summary: LoadSummary,
}

/// How often the live view re-reads the run's metrics.
const LIVE_POLL: Duration = Duration::from_millis(250);

impl RustmanApp {
    /// Opens a Performance tab for a collection, folder or request, reusing
    /// an idle tab with the same target.
    pub fn open_performance(&mut self, collection_id: Option<String>, item_id: Option<String>) {
        let collection_id =
            collection_id.or_else(|| self.ws.collections.first().map(|c| c.id.clone()));
        if let Some(i) = self.tabs.iter().position(|t| {
            t.perf().is_some_and(|p| {
                p.config.collection_id == collection_id
                    && p.config.item_id == item_id
                    && p.result.is_none()
                    && !p.is_running()
            })
        }) {
            self.active = i;
            return;
        }
        let config = PerfConfig::for_target(collection_id, item_id);
        self.active = self.push_tab(TabKind::Performance(Box::new(PerfTab::new(config))));
        self.sidebar = SidebarSection::Performance;
    }

    /// Shows a saved run, in the tab already showing it or a new one.
    pub fn open_load_run(&mut self, id: &str) {
        if let Some(i) = self.tabs.iter().position(|t| {
            t.perf()
                .is_some_and(|p| p.result.as_ref().is_some_and(|r| r.id == id))
        }) {
            self.active = i;
            return;
        }
        let Some(run) = self.load_runs.iter().find(|r| r.id == id).cloned() else {
            return;
        };
        let mut config = PerfConfig::default();
        config.load_options(&run.options);
        if let Some((cid, item)) = self.find_scenario_target(&run.scenario) {
            config.collection_id = Some(cid);
            config.item_id = item;
        }
        let mut tab = PerfTab::new(config);
        tab.result = Some(Box::new(run));
        self.active = self.push_tab(TabKind::Performance(Box::new(tab)));
    }

    /// Finds the collection (and folder or request) a scenario name refers to.
    fn find_scenario_target(&self, scenario: &str) -> Option<(String, Option<String>)> {
        for c in &self.ws.collections {
            if c.name == scenario {
                return Some((c.id.clone(), None));
            }
            if let Some(rest) = scenario.strip_prefix(&format!("{} / ", c.name)) {
                let id = flatten_items(&c.items)
                    .into_iter()
                    .find(|(_, i)| i.name() == rest)
                    .map(|(_, i)| i.id().to_string());
                return Some((c.id.clone(), id));
            }
        }
        None
    }

    pub fn start_load(&mut self, idx: usize, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        let tab_id = tab.id;
        let Some(p) = tab.perf() else { return };
        if p.is_running() {
            return;
        }
        let config = p.config.clone();
        let Some(col) = config
            .collection_id
            .as_deref()
            .and_then(|id| self.ws.collections.iter().find(|c| c.id == id))
        else {
            self.toast(ToastKind::Warning, "Choose a collection to run");
            return;
        };
        let Some(scenario) = Scenario::from_collection(col, config.item_id.as_deref()) else {
            self.toast(
                ToastKind::Warning,
                "The selected folder or request no longer exists",
            );
            return;
        };
        if scenario.requests.is_empty() {
            self.toast(ToastKind::Warning, "The selection has no requests to run");
            return;
        }
        let options = config.options();
        let planned_secs = options.profile.duration().map(|d| d.as_secs_f64());
        let planned_iterations = match options.profile {
            LoadProfile::Iterations { iterations, .. } => Some(iterations),
            _ => None,
        };
        let test = LoadTest {
            scenario,
            options,
            vars: self.ws.var_context(Some(&col.id)),
            // SSL and redirects follow Settings; the timeout is the test's own.
            engine: self.settings.request.engine_options(),
        };
        let runtime = self.load_runtime.get_or_insert_with(|| {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(2, 16);
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(workers)
                .enable_all()
                .thread_name("rustman-load")
                .build()
                .expect("load runtime")
        });
        let ctl = RunControl::new();
        let tx = self.load_tx.clone();
        let repaint = ctx.clone();
        let run_ctl = ctl.clone();
        runtime.spawn(async move {
            let summary = run(test, run_ctl).await;
            let _ = tx.send(LoadDone { tab_id, summary });
            repaint.request_repaint();
        });
        if let Some(p) = self.tabs[idx].perf_mut() {
            p.result = None;
            p.view = ResultView::Overview;
            p.run = Some(ActiveRun {
                ctl,
                live: None,
                live_vus: 0,
                last_poll: Instant::now(),
                planned_secs,
                planned_iterations,
            });
        }
    }

    pub fn stop_load(&mut self, idx: usize) {
        if let Some(r) = self
            .tabs
            .get(idx)
            .and_then(Tab::perf)
            .and_then(|p| p.run.as_ref())
        {
            r.ctl.stop();
        }
    }

    /// Collects finished runs and refreshes the live snapshots.
    pub fn poll_load(&mut self, ctx: &egui::Context) {
        while let Ok(done) = self.load_rx.try_recv() {
            let s = done.summary;
            let msg = match s.status_label() {
                "passed" => (
                    ToastKind::Info,
                    format!(
                        "Performance test passed: {} requests, {:.1} req/s",
                        s.requests, s.rps
                    ),
                ),
                "stopped" => (ToastKind::Warning, "Performance test stopped".to_string()),
                "error" => (
                    ToastKind::Error,
                    format!(
                        "Performance test error: {}",
                        s.error.clone().unwrap_or_default()
                    ),
                ),
                _ => (
                    ToastKind::Warning,
                    "Performance test finished: thresholds failed".to_string(),
                ),
            };
            self.toast(msg.0, msg.1);
            if s.error.is_none() {
                self.load_runs.insert(0, s.clone());
                self.load_runs.truncate(LOAD_RUNS_LIMIT);
                self.load_runs_dirty = true;
            }
            if let Some(p) = self
                .tabs
                .iter_mut()
                .find(|t| t.id == done.tab_id)
                .and_then(Tab::perf_mut)
            {
                p.run = None;
                p.result = Some(Box::new(s));
            }
        }
        let mut running = false;
        for p in self.tabs.iter_mut().filter_map(Tab::perf_mut) {
            if let Some(r) = &mut p.run {
                running = true;
                if r.live.is_none() || r.last_poll.elapsed() >= LIVE_POLL {
                    r.live = r.ctl.snapshot();
                    r.live_vus = r.ctl.active_vus();
                    r.last_poll = Instant::now();
                }
            }
        }
        if running {
            ctx.request_repaint_after(LIVE_POLL);
        }
    }

    pub fn delete_load_run(&mut self, id: &str) {
        self.load_runs.retain(|r| r.id != id);
        self.load_runs_dirty = true;
    }

    pub fn export_load(&mut self, idx: usize, html: bool) {
        let Some(s) = self
            .tabs
            .get(idx)
            .and_then(Tab::perf)
            .and_then(|p| p.result.as_deref())
        else {
            return;
        };
        let stamp = s
            .started_at
            .with_timezone(&chrono::Local)
            .format("%Y%m%d-%H%M%S");
        let base = format!(
            "rustman-load-{}-{stamp}",
            crate::app::sanitize_file_name(&s.scenario)
        );
        let (ext, filter, text) = if html {
            ("html", "HTML report", s.to_html())
        } else {
            ("json", "JSON", s.to_json())
        };
        if let Some(path) = crate::automation::save_file(
            rfd::FileDialog::new()
                .set_file_name(format!("{base}.{ext}"))
                .add_filter(filter, &[ext]),
        ) {
            match std::fs::write(&path, text) {
                Ok(()) => self.toast(ToastKind::Info, format!("Exported to {}", path.display())),
                Err(e) => self.toast(ToastKind::Error, format!("Export failed: {e}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_round_trip_through_the_editor() {
        let mut c = PerfConfig {
            kind: ProfileKind::Ramping,
            think_time_ms: 250,
            timeout_ms: 0,
            ..PerfConfig::default()
        };
        let o = c.options();
        assert_eq!(o.timeout_ms, None);
        assert!(
            matches!(o.profile, LoadProfile::RampingVus { ref stages, .. } if stages.len() == 3)
        );
        let mut d = PerfConfig::default();
        d.load_options(&o);
        c.collection_id = None;
        assert_eq!(d, c);
    }
}
