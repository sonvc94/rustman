//! Application state, actions and the eframe entry point.

use crate::tabs::*;
use crate::theme::{SETTINGS_FILE, Settings, ThemeMode};
use crate::ui::dialogs::Dialog;
use rustman_core::storage::{Store, Workspace};
use rustman_core::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Quiet period after the last variable edit before environments.json is written.
pub const ENV_SAVE_DELAY: Duration = Duration::from_millis(800);

/// Result of a background send, delivered to the UI thread.
pub struct SendResult {
    pub tab_id: u64,
    pub request: Request,
    pub result: Result<Response, HttpError>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Warning,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub created: Instant,
}

/// What is being renamed inline in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameTarget {
    Collection(String),
    Item {
        collection_id: String,
        item_id: String,
    },
    Environment(String),
}

/// Deferred UI actions (collected while drawing, applied afterwards).
#[derive(Clone, Debug)]
pub enum Action {
    NewTab,
    SelectTab(usize),
    CloseTab(usize),
    ForceCloseTab(usize),
    OpenRequest {
        collection_id: String,
        request_id: String,
    },
    OpenHistory(String),
    OpenEnvironment(Option<String>),
    Send(usize),
    Cancel(usize),
    Save(usize),
    /// Save (via Save As for a new request), then close the tab.
    SaveAndClose(usize),
    SaveAs(usize),
    NewCollection,
    AddFolder {
        collection_id: String,
        parent: Option<String>,
    },
    AddRequest {
        collection_id: String,
        parent: Option<String>,
    },
    StartRename(RenameTarget, String),
    CommitRename,
    CancelRename,
    DuplicateCollection(String),
    DuplicateItem {
        collection_id: String,
        item_id: String,
    },
    ConfirmDeleteCollection(String),
    ConfirmDeleteItem {
        collection_id: String,
        item_id: String,
    },
    DeleteCollection(String),
    DeleteItem {
        collection_id: String,
        item_id: String,
    },
    ExportCollection(String),
    OpenImport,
    ImportFile,
    ImportText(String),
    NewEnvironment,
    DuplicateEnvironment(String),
    ConfirmDeleteEnvironment(String),
    DeleteEnvironment(String),
    /// Export an environment (`None`: the globals) as Postman JSON.
    ExportEnvironment(Option<String>),
    ImportEnvironmentFile,
    SetActiveEnvironment(Option<String>),
    ClearHistory,
    DeleteHistory(String),
    OpenSettings,
    ToggleTheme,
    /// New Performance tab for a collection (first one when `None`) and an
    /// optional folder or request in it.
    OpenPerformance {
        collection_id: Option<String>,
        item_id: Option<String>,
    },
    OpenLoadRun(String),
    StartLoad(usize),
    StopLoad(usize),
    DeleteLoadRun(String),
    ClearLoadRuns,
    ExportLoad {
        tab: usize,
        html: bool,
    },
}

pub struct RustmanApp {
    pub store: Store,
    pub ws: Workspace,
    pub settings: Settings,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub next_tab_id: u64,
    pub sidebar: SidebarSection,
    pub sidebar_filter: String,
    pub rename: Option<(RenameTarget, String)>,
    pub dialog: Option<Dialog>,
    pub toasts: Vec<Toast>,
    pub actions: Vec<Action>,
    pub runtime: tokio::runtime::Runtime,
    pub engine: HttpEngine,
    /// Request settings `engine` was built with.
    pub engine_settings: RequestSettings,
    pub tx: mpsc::Sender<SendResult>,
    pub rx: mpsc::Receiver<SendResult>,
    pub collections_dirty: bool,
    pub envs_dirty: bool,
    /// Last keystroke in the variables editor; the file is written once
    /// typing pauses for [`ENV_SAVE_DELAY`] (and always on exit).
    pub envs_edited_at: Option<Instant>,
    pub history_dirty: bool,
    pub settings_dirty: bool,
    pub last_session_save: Instant,
    pub theme_applied: Option<Settings>,
    pub automation: Option<crate::automation::Automation>,
    /// Runtime for load tests, created on the first run so that load never
    /// competes with the UI's own sends.
    pub load_runtime: Option<tokio::runtime::Runtime>,
    pub load_tx: mpsc::Sender<crate::perf::LoadDone>,
    pub load_rx: mpsc::Receiver<crate::perf::LoadDone>,
    /// Finished load tests, newest first.
    pub load_runs: Vec<rustman_core::load::LoadSummary>,
    pub load_runs_dirty: bool,
}

impl RustmanApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::with_store(&cc.egui_ctx, Store::open_default())
    }

    pub fn with_store(ctx: &egui::Context, store: Store) -> Self {
        crate::fonts::install(ctx);
        let ws = Workspace::load(&store);
        let settings: Settings = store.load_or_default(SETTINGS_FILE);
        let session: Session = store.load_or_default(SESSION_FILE);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("rustman-http")
            .build()
            .expect("tokio runtime");
        let engine_settings = settings.request.clone();
        let engine = {
            let _guard = runtime.enter();
            HttpEngine::new(&engine_settings.engine_options())
                .or_else(|_| HttpEngine::new(&EngineOptions::default()))
                .expect("HTTP client")
        };
        let (tx, rx) = mpsc::channel();
        let (load_tx, load_rx) = mpsc::channel();
        let load_runs: Vec<rustman_core::load::LoadSummary> =
            store.load_or_default(rustman_core::load::LOAD_RUNS_FILE);
        let mut app = Self {
            store,
            ws,
            settings,
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            sidebar: session.sidebar,
            sidebar_filter: String::new(),
            rename: None,
            dialog: None,
            toasts: Vec::new(),
            actions: Vec::new(),
            runtime,
            engine,
            engine_settings,
            tx,
            rx,
            collections_dirty: false,
            envs_dirty: false,
            envs_edited_at: None,
            history_dirty: false,
            settings_dirty: false,
            last_session_save: Instant::now(),
            theme_applied: None,
            automation: crate::automation::Automation::from_env(),
            load_runtime: None,
            load_tx,
            load_rx,
            load_runs,
            load_runs_dirty: false,
        };
        for t in session.tabs {
            let kind = match t {
                SessionTab::Request {
                    request,
                    baseline,
                    collection_id,
                    view,
                } => {
                    let mut rt = RequestTab::new(request, collection_id);
                    rt.baseline = baseline;
                    rt.req_view = view;
                    TabKind::Request(Box::new(rt))
                }
                SessionTab::Environment { env_id } => TabKind::Environment(env_id),
                SessionTab::Performance { config, result_id } => {
                    let mut p = crate::perf::PerfTab::new(config);
                    p.result = result_id
                        .and_then(|id| app.load_runs.iter().find(|r| r.id == id).cloned())
                        .map(Box::new);
                    TabKind::Performance(Box::new(p))
                }
            };
            app.push_tab(kind);
        }
        if app.tabs.is_empty() {
            app.new_request_tab(Request::default(), None);
        }
        app.active = session.active.min(app.tabs.len() - 1);
        app.settings.apply(ctx);
        app.theme_applied = Some(app.settings.clone());
        app
    }

    pub fn colors(&self) -> crate::theme::Colors {
        self.settings.colors()
    }

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            kind,
            created: Instant::now(),
        });
    }

    pub fn push_tab(&mut self, kind: TabKind) -> usize {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(Tab { id, kind });
        self.tabs.len() - 1
    }

    pub fn new_request_tab(&mut self, request: Request, collection_id: Option<String>) {
        let i = self.push_tab(TabKind::Request(Box::new(RequestTab::new(
            request,
            collection_id,
        ))));
        self.active = i;
    }

    pub fn collection_name(&self, id: &str) -> Option<&str> {
        self.ws
            .collections
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.as_str())
    }

    // ------------------------------------------------------------ sending

    pub fn send(&mut self, idx: usize, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get_mut(idx) else {
            return;
        };
        let tab_id = tab.id;
        let TabKind::Request(t) = &mut tab.kind else {
            return;
        };
        if t.in_flight.is_some() {
            return;
        }
        if t.request.url.trim().is_empty() {
            self.toast(ToastKind::Warning, "Enter a URL first");
            return;
        }
        let vars = self.ws.var_context(t.collection_id.as_deref());
        let prepared = prepare(&t.request, &vars);
        let unresolved = prepared.unresolved.clone();
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let repaint = ctx.clone();
        let snapshot = t.request.clone();
        let handle = self.runtime.spawn(async move {
            let result = engine.execute(&prepared).await;
            let _ = tx.send(SendResult {
                tab_id,
                request: snapshot,
                result,
            });
            repaint.request_repaint();
        });
        t.in_flight = Some(InFlight {
            handle,
            started: Instant::now(),
        });
        if !unresolved.is_empty() {
            let list = unresolved
                .iter()
                .map(|v| format!("{{{{{v}}}}}"))
                .collect::<Vec<_>>()
                .join(", ");
            self.toast(
                ToastKind::Warning,
                format!("Unresolved variables sent as-is: {list}"),
            );
        }
    }

    /// Rebuilds the HTTP client when the request settings changed.
    /// In-flight sends keep the client they started with.
    pub fn sync_engine(&mut self) {
        if self.engine_settings == self.settings.request {
            return;
        }
        let _guard = self.runtime.enter();
        match HttpEngine::new(&self.settings.request.engine_options()) {
            Ok(e) => self.engine = e,
            Err(e) => self.toast(
                ToastKind::Error,
                format!("Could not apply request settings: {e}"),
            ),
        }
        self.engine_settings = self.settings.request.clone();
    }

    pub fn cancel(&mut self, idx: usize) {
        if let Some(t) = self.tabs.get_mut(idx).and_then(Tab::request_mut)
            && let Some(f) = t.in_flight.take()
        {
            f.handle.abort();
            t.response = Some(ResponseView::new(Err("Request cancelled".into())));
        }
    }

    fn poll_results(&mut self) {
        while let Ok(res) = self.rx.try_recv() {
            let (status, time_ms) = match &res.result {
                Ok(r) => (Some(r.status), Some(r.elapsed_ms())),
                Err(_) => (None, None),
            };
            self.ws.push_history(HistoryEntry {
                id: new_id(),
                timestamp: chrono::Utc::now(),
                request: res.request,
                status,
                time_ms,
            });
            self.history_dirty = true;
            if let Some(t) = self
                .tabs
                .iter_mut()
                .find(|t| t.id == res.tab_id)
                .and_then(Tab::request_mut)
            {
                t.in_flight = None;
                t.response = Some(ResponseView::new(res.result.map_err(|e| e.to_string())));
            }
        }
    }

    // ------------------------------------------------------------ saving

    /// Saves the tab in place, or opens Save As for a request that is not in
    /// a collection yet. With `close_after` the tab closes once saved.
    fn save_tab(&mut self, idx: usize, close_after: bool) {
        let Some(t) = self.tabs.get_mut(idx).and_then(Tab::request_mut) else {
            if close_after && idx < self.tabs.len() {
                self.close_tab_now(idx);
            }
            return;
        };
        let saved = t
            .collection_id
            .as_ref()
            .and_then(|cid| self.ws.collections.iter_mut().find(|c| &c.id == cid))
            .is_some_and(|c| c.update_request(&t.request));
        if saved {
            t.mark_saved();
            self.collections_dirty = true;
            if close_after {
                self.close_tab_now(idx);
            }
        } else {
            self.open_save_as(idx);
            if let Some(Dialog::SaveAs { close_after: c, .. }) = &mut self.dialog {
                *c = close_after;
            }
        }
    }

    pub fn open_save_as(&mut self, idx: usize) {
        let Some(t) = self.tabs.get(idx).and_then(Tab::request) else {
            return;
        };
        let name = t.request.display_name().to_string();
        let collection = t
            .collection_id
            .clone()
            .or_else(|| self.ws.collections.first().map(|c| c.id.clone()));
        self.dialog = Some(Dialog::SaveAs {
            tab: idx,
            name,
            collection,
            folder: None,
            new_collection: String::new(),
            close_after: false,
        });
    }

    /// Saves the tab's request into `collection_id` / `folder` under `name`.
    pub fn save_into(
        &mut self,
        idx: usize,
        name: String,
        collection_id: String,
        folder: Option<String>,
    ) {
        let Some(t) = self.tabs.get_mut(idx).and_then(Tab::request_mut) else {
            return;
        };
        let Some(c) = self
            .ws
            .collections
            .iter_mut()
            .find(|c| c.id == collection_id)
        else {
            return;
        };
        // Saving an already-saved request elsewhere creates a copy.
        if t.collection_id.is_some() {
            t.request.id = new_id();
        }
        t.request.name = name;
        c.insert(folder.as_deref(), Item::Request(t.request.clone()));
        t.collection_id = Some(collection_id);
        t.mark_saved();
        self.collections_dirty = true;
        self.toast(ToastKind::Info, "Request saved");
    }

    /// Writes changed data. Environment edits wait for typing to pause
    /// unless `force` (exit) is set.
    pub fn flush(&mut self, force: bool) {
        let mut errors = Vec::new();
        if self.collections_dirty {
            self.collections_dirty = false;
            if let Err(e) = self.ws.save_collections(&self.store) {
                errors.push(e);
            }
        }
        let typing = self
            .envs_edited_at
            .is_some_and(|t| t.elapsed() < ENV_SAVE_DELAY);
        if self.envs_dirty && (force || !typing) {
            self.envs_dirty = false;
            self.envs_edited_at = None;
            if let Err(e) = self.ws.save_environments(&self.store) {
                errors.push(e);
            }
        }
        if self.history_dirty {
            self.history_dirty = false;
            if let Err(e) = self.ws.save_history(&self.store) {
                errors.push(e);
            }
        }
        if self.load_runs_dirty {
            self.load_runs_dirty = false;
            if let Err(e) = self
                .store
                .save(rustman_core::load::LOAD_RUNS_FILE, &self.load_runs)
            {
                errors.push(e);
            }
        }
        if self.settings_dirty {
            self.settings_dirty = false;
            if let Err(e) = self.store.save(SETTINGS_FILE, &self.settings) {
                errors.push(e);
            }
        }
        for e in errors {
            self.toast(ToastKind::Error, format!("Could not save data: {e}"));
        }
    }

    pub fn save_session(&mut self) {
        let s = Session::capture(&self.tabs, self.active, self.sidebar);
        if let Err(e) = self.store.save(SESSION_FILE, &s) {
            self.toast(ToastKind::Error, format!("Could not save session: {e}"));
        }
        self.last_session_save = Instant::now();
    }

    // ------------------------------------------------------------ actions

    fn close_tab_now(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if let Some(f) = self.tabs[i].request_mut().and_then(|t| t.in_flight.take()) {
            f.handle.abort();
        }
        // The run winds down and still lands in the history.
        self.stop_load(i);
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.new_request_tab(Request::default(), None);
        }
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    fn find_tab_for(&self, collection_id: &str, request_id: &str) -> Option<usize> {
        self.tabs.iter().position(|t| {
            t.request().is_some_and(|r| {
                r.collection_id.as_deref() == Some(collection_id) && r.request.id == request_id
            })
        })
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::NewTab => self.new_request_tab(Request::default(), None),
            Action::SelectTab(i) => self.active = i.min(self.tabs.len().saturating_sub(1)),
            Action::CloseTab(i) => {
                if self.tabs.get(i).is_some_and(Tab::is_dirty) {
                    self.dialog = Some(Dialog::ConfirmClose { tab: i });
                } else {
                    self.apply(Action::ForceCloseTab(i), ctx);
                }
            }
            Action::ForceCloseTab(i) => self.close_tab_now(i),
            Action::OpenRequest {
                collection_id,
                request_id,
            } => {
                if let Some(i) = self.find_tab_for(&collection_id, &request_id) {
                    self.active = i;
                } else if let Some(r) = self
                    .ws
                    .collections
                    .iter()
                    .find(|c| c.id == collection_id)
                    .and_then(|c| c.find_request(&request_id))
                    .cloned()
                {
                    self.new_request_tab(r, Some(collection_id));
                }
            }
            Action::OpenHistory(id) => {
                if let Some(h) = self.ws.history.iter().find(|h| h.id == id) {
                    let r = h.request.duplicate();
                    self.new_request_tab(r, None);
                }
            }
            Action::OpenEnvironment(env) => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| matches!(&t.kind, TabKind::Environment(e) if *e == env))
                {
                    self.active = i;
                } else {
                    self.active = self.push_tab(TabKind::Environment(env));
                }
            }
            Action::OpenPerformance {
                collection_id,
                item_id,
            } => self.open_performance(collection_id, item_id),
            Action::OpenLoadRun(id) => self.open_load_run(&id),
            Action::StartLoad(i) => self.start_load(i, ctx),
            Action::StopLoad(i) => self.stop_load(i),
            Action::DeleteLoadRun(id) => self.delete_load_run(&id),
            Action::ClearLoadRuns => {
                self.load_runs.clear();
                self.load_runs_dirty = true;
            }
            Action::ExportLoad { tab, html } => self.export_load(tab, html),
            Action::Send(i) => self.send(i, ctx),
            Action::Cancel(i) => self.cancel(i),
            Action::Save(i) => self.save_tab(i, false),
            Action::SaveAndClose(i) => self.save_tab(i, true),
            Action::SaveAs(i) => self.open_save_as(i),
            Action::NewCollection => {
                let c = Collection::new("New Collection");
                let id = c.id.clone();
                self.ws.collections.push(c);
                self.collections_dirty = true;
                self.sidebar = SidebarSection::Collections;
                self.rename = Some((RenameTarget::Collection(id), "New Collection".into()));
            }
            Action::AddFolder {
                collection_id,
                parent,
            } => {
                if let Some(c) = self
                    .ws
                    .collections
                    .iter_mut()
                    .find(|c| c.id == collection_id)
                {
                    let f = Folder::new("New Folder");
                    let id = f.id.clone();
                    c.insert(parent.as_deref(), Item::Folder(f));
                    self.collections_dirty = true;
                    self.rename = Some((
                        RenameTarget::Item {
                            collection_id,
                            item_id: id,
                        },
                        "New Folder".into(),
                    ));
                }
            }
            Action::AddRequest {
                collection_id,
                parent,
            } => {
                if let Some(c) = self
                    .ws
                    .collections
                    .iter_mut()
                    .find(|c| c.id == collection_id)
                {
                    let r = Request {
                        name: "New Request".into(),
                        ..Default::default()
                    };
                    c.insert(parent.as_deref(), Item::Request(r.clone()));
                    self.collections_dirty = true;
                    self.new_request_tab(r, Some(collection_id));
                }
            }
            Action::StartRename(target, current) => self.rename = Some((target, current)),
            Action::CancelRename => self.rename = None,
            Action::CommitRename => {
                if let Some((target, name)) = self.rename.take() {
                    let name = name.trim().to_string();
                    if !name.is_empty() {
                        self.rename_target(target, name);
                    }
                }
            }
            Action::DuplicateCollection(id) => {
                if let Some(c) = self.ws.collections.iter().find(|c| c.id == id) {
                    let copy = c.duplicate();
                    self.ws.collections.push(copy);
                    self.collections_dirty = true;
                }
            }
            Action::DuplicateItem {
                collection_id,
                item_id,
            } => {
                if let Some(c) = self
                    .ws
                    .collections
                    .iter_mut()
                    .find(|c| c.id == collection_id)
                {
                    c.duplicate_item(&item_id);
                    self.collections_dirty = true;
                }
            }
            Action::ConfirmDeleteCollection(id) => {
                let name = self.collection_name(&id).unwrap_or("").to_string();
                self.dialog = Some(Dialog::ConfirmDelete {
                    label: format!("collection \"{name}\""),
                    action: Action::DeleteCollection(id),
                });
            }
            Action::ConfirmDeleteItem {
                collection_id,
                item_id,
            } => {
                let name = self
                    .ws
                    .collections
                    .iter()
                    .find(|c| c.id == collection_id)
                    .and_then(|c| c.find(&item_id))
                    .map(|i| i.name().to_string())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::ConfirmDelete {
                    label: format!("\"{name}\""),
                    action: Action::DeleteItem {
                        collection_id,
                        item_id,
                    },
                });
            }
            Action::DeleteCollection(id) => {
                self.ws.collections.retain(|c| c.id != id);
                self.collections_dirty = true;
                for t in self.tabs.iter_mut().filter_map(Tab::request_mut) {
                    if t.collection_id.as_deref() == Some(id.as_str()) {
                        t.collection_id = None;
                    }
                }
            }
            Action::DeleteItem {
                collection_id,
                item_id,
            } => {
                if let Some(c) = self
                    .ws
                    .collections
                    .iter_mut()
                    .find(|c| c.id == collection_id)
                {
                    c.remove(&item_id);
                    let still: std::collections::HashSet<String> =
                        c.requests().iter().map(|r| r.id.clone()).collect();
                    for t in self.tabs.iter_mut().filter_map(Tab::request_mut) {
                        if t.collection_id.as_deref() == Some(collection_id.as_str())
                            && !still.contains(&t.request.id)
                        {
                            t.collection_id = None;
                        }
                    }
                    self.collections_dirty = true;
                }
            }
            Action::ExportCollection(id) => self.export_collection(&id),
            Action::OpenImport => {
                self.dialog = Some(Dialog::Import {
                    text: String::new(),
                    error: None,
                })
            }
            Action::ImportFile => self.import_file(),
            Action::ImportText(text) => self.import_text(&text),
            Action::NewEnvironment => {
                let e = Environment::new("New Environment");
                let id = e.id.clone();
                self.ws.envs.environments.push(e);
                self.envs_dirty = true;
                self.sidebar = SidebarSection::Environments;
                self.apply(Action::OpenEnvironment(Some(id.clone())), ctx);
                self.rename = Some((RenameTarget::Environment(id), "New Environment".into()));
            }
            Action::DuplicateEnvironment(id) => {
                if let Some(e) = self.ws.envs.environments.iter().find(|e| e.id == id) {
                    let mut copy = e.clone();
                    copy.id = new_id();
                    copy.name = format!("{} Copy", e.name);
                    self.ws.envs.environments.push(copy);
                    self.envs_dirty = true;
                }
            }
            Action::ConfirmDeleteEnvironment(id) => {
                let name = self
                    .ws
                    .envs
                    .environments
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.name.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::ConfirmDelete {
                    label: format!("environment \"{name}\""),
                    action: Action::DeleteEnvironment(id),
                });
            }
            Action::DeleteEnvironment(id) => {
                self.ws.envs.environments.retain(|e| e.id != id);
                if self.ws.envs.active.as_deref() == Some(id.as_str()) {
                    self.ws.envs.active = None;
                }
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| matches!(&t.kind, TabKind::Environment(Some(e)) if *e == id))
                {
                    self.apply(Action::ForceCloseTab(i), ctx);
                }
                self.envs_dirty = true;
            }
            Action::ExportEnvironment(id) => self.export_environment(id.as_deref()),
            Action::ImportEnvironmentFile => self.import_environment_file(),
            Action::SetActiveEnvironment(id) => {
                self.ws.envs.active = id;
                self.envs_dirty = true;
            }
            Action::ClearHistory => {
                self.ws.history.clear();
                self.history_dirty = true;
            }
            Action::DeleteHistory(id) => {
                self.ws.history.retain(|h| h.id != id);
                self.history_dirty = true;
            }
            Action::OpenSettings => self.dialog = Some(Dialog::Settings),
            Action::ToggleTheme => {
                self.settings.theme = match self.settings.theme {
                    ThemeMode::Light => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::Light,
                };
                self.settings_dirty = true;
            }
        }
    }

    fn rename_target(&mut self, target: RenameTarget, name: String) {
        match target {
            RenameTarget::Collection(id) => {
                if let Some(c) = self.ws.collections.iter_mut().find(|c| c.id == id) {
                    c.name = name;
                    self.collections_dirty = true;
                }
            }
            RenameTarget::Item {
                collection_id,
                item_id,
            } => {
                if let Some(item) = self
                    .ws
                    .collections
                    .iter_mut()
                    .find(|c| c.id == collection_id)
                    .and_then(|c| c.find_mut(&item_id))
                {
                    item.set_name(name.clone());
                    self.collections_dirty = true;
                    // Keep an open tab's name in sync without marking it dirty.
                    for t in self.tabs.iter_mut().filter_map(Tab::request_mut) {
                        if t.collection_id.as_deref() == Some(collection_id.as_str())
                            && t.request.id == item_id
                        {
                            t.request.name = name.clone();
                            t.baseline.name = name.clone();
                        }
                    }
                }
            }
            RenameTarget::Environment(id) => {
                if let Some(e) = self.ws.envs.environments.iter_mut().find(|e| e.id == id) {
                    e.name = name;
                    self.envs_dirty = true;
                }
            }
        }
    }

    // ------------------------------------------------------------ import / export

    fn export_collection(&mut self, id: &str) {
        let Some(c) = self.ws.collections.iter().find(|c| c.id == id) else {
            return;
        };
        let file_name = format!("{}.postman_collection.json", sanitize_file_name(&c.name));
        let json = postman::export_collection(c);
        if let Some(path) = crate::automation::save_file(
            rfd::FileDialog::new()
                .set_file_name(file_name)
                .add_filter("Postman Collection v2.1", &["json"]),
        ) {
            match std::fs::write(&path, json) {
                Ok(()) => self.toast(ToastKind::Info, format!("Exported to {}", path.display())),
                Err(e) => self.toast(ToastKind::Error, format!("Export failed: {e}")),
            }
        }
    }

    fn export_environment(&mut self, id: Option<&str>) {
        let (name, json) = match id {
            None => (
                "Globals".to_string(),
                postman::export_globals(&self.ws.envs.globals),
            ),
            Some(id) => match self.ws.envs.environments.iter().find(|e| e.id == id) {
                Some(e) => (e.name.clone(), postman::export_environment(e)),
                None => return,
            },
        };
        let (suffix, filter) = match id {
            None => ("postman_globals", "Postman Globals"),
            Some(_) => ("postman_environment", "Postman Environment"),
        };
        let file_name = format!("{}.{suffix}.json", sanitize_file_name(&name));
        if let Some(path) = crate::automation::save_file(
            rfd::FileDialog::new()
                .set_file_name(file_name)
                .add_filter(filter, &["json"]),
        ) {
            match std::fs::write(&path, json) {
                Ok(()) => self.toast(ToastKind::Info, format!("Exported to {}", path.display())),
                Err(e) => self.toast(ToastKind::Error, format!("Export failed: {e}")),
            }
        }
    }

    fn import_environment_file(&mut self) {
        let Some(path) = crate::automation::pick_file(
            rfd::FileDialog::new().add_filter("Postman Environment / Globals", &["json"]),
        ) else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => match postman::import_environment(&text) {
                Ok(imp) => self.add_imported_variables(imp),
                Err(e) => self.toast(ToastKind::Error, format!("Import failed: {e}")),
            },
            Err(e) => self.toast(
                ToastKind::Error,
                format!("Could not read {}: {e}", path.display()),
            ),
        }
    }

    /// Adds an imported environment, or merges imported globals by key.
    pub fn add_imported_variables(&mut self, imp: postman::ImportedVariables) {
        let mut env = imp.environment;
        match imp.scope {
            postman::VariableScope::Globals => {
                let count = env.variables.len();
                for v in env.variables {
                    match self.ws.envs.globals.iter_mut().find(|g| g.key == v.key) {
                        Some(g) => *g = v,
                        None => self.ws.envs.globals.push(v),
                    }
                }
                self.envs_dirty = true;
                self.sidebar = SidebarSection::Environments;
                self.toast(
                    ToastKind::Info,
                    format!("Imported {count} global variables"),
                );
            }
            postman::VariableScope::Environment => {
                // Importing the same file twice must not clash ids.
                if self.ws.envs.environments.iter().any(|e| e.id == env.id) {
                    env.id = new_id();
                }
                let (id, name, count) = (env.id.clone(), env.name.clone(), env.variables.len());
                self.ws.envs.environments.push(env);
                self.envs_dirty = true;
                self.sidebar = SidebarSection::Environments;
                self.toast(
                    ToastKind::Info,
                    format!("Imported environment \"{name}\" ({count} variables)"),
                );
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| matches!(&t.kind, TabKind::Environment(Some(e)) if *e == id))
                {
                    self.active = i;
                } else {
                    self.active = self.push_tab(TabKind::Environment(Some(id)));
                }
            }
        }
    }

    fn import_file(&mut self) {
        let Some(path) = crate::automation::pick_file(
            rfd::FileDialog::new().add_filter("Postman Collection / Environment", &["json"]),
        ) else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => self.import_text(&text),
            Err(e) => self.toast(
                ToastKind::Error,
                format!("Could not read {}: {e}", path.display()),
            ),
        }
    }

    /// Imports pasted text: a cURL command opens a tab, JSON is a collection
    /// or a Postman environment / globals file.
    pub fn import_text(&mut self, text: &str) {
        let trimmed = text.trim_start();
        if trimmed.starts_with("curl") || trimmed.starts_with("curl.exe") {
            match curl::parse_curl(text) {
                Ok(r) => {
                    self.new_request_tab(r, None);
                    self.dialog = None;
                    self.toast(ToastKind::Info, "cURL command imported");
                }
                Err(e) => self.set_import_error(e.to_string()),
            }
            return;
        }
        if serde_json::from_str::<serde_json::Value>(text)
            .is_ok_and(|v| postman::is_variables_file(&v))
        {
            match postman::import_environment(text) {
                Ok(imp) => {
                    self.dialog = None;
                    self.add_imported_variables(imp);
                }
                Err(e) => self.set_import_error(e.to_string()),
            }
            return;
        }
        match postman::import_collection(text) {
            Ok(mut c) => {
                // Importing the same collection twice must not clash ids.
                if self.ws.collections.iter().any(|x| x.id == c.id) {
                    c = c.duplicate();
                    c.name = c.name.trim_end_matches(" Copy").to_string();
                }
                let name = c.name.clone();
                let count = c.requests().len();
                self.ws.collections.push(c);
                self.collections_dirty = true;
                self.sidebar = SidebarSection::Collections;
                self.dialog = None;
                self.toast(
                    ToastKind::Info,
                    format!("Imported \"{name}\" ({count} requests)"),
                );
            }
            Err(e) => self.set_import_error(e.to_string()),
        }
    }

    fn set_import_error(&mut self, msg: String) {
        match &mut self.dialog {
            Some(Dialog::Import { error, .. }) => *error = Some(msg),
            _ => self.toast(ToastKind::Error, format!("Import failed: {msg}")),
        }
    }

    // ------------------------------------------------------------ frame

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let sc = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let (send, save, new, close, find) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&sc(Key::Enter)),
                i.consume_shortcut(&sc(Key::S)),
                i.consume_shortcut(&sc(Key::T)),
                i.consume_shortcut(&sc(Key::W)),
                i.consume_shortcut(&sc(Key::F)),
            )
        });
        if self.dialog.is_some() {
            return;
        }
        if find
            && let Some(t) = self.tabs.get_mut(self.active).and_then(Tab::request_mut)
            && t.response.as_ref().is_some_and(|r| r.result.is_ok())
        {
            t.resp_view = RespView::Body;
            t.find.open = true;
            t.find.focus = true;
        }
        if send {
            let perf = self
                .tabs
                .get(self.active)
                .is_some_and(|t| t.perf().is_some());
            self.actions.push(if perf {
                Action::StartLoad(self.active)
            } else {
                Action::Send(self.active)
            });
        }
        if save {
            self.actions.push(Action::Save(self.active));
        }
        if new {
            self.actions.push(Action::NewTab);
        }
        if close {
            self.actions.push(Action::CloseTab(self.active));
        }
    }
}

pub fn sanitize_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.trim().is_empty() {
        "collection".into()
    } else {
        s.trim().to_string()
    }
}

impl eframe::App for RustmanApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(a) = &mut self.automation {
            a.inject(raw_input);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_results();
        self.poll_load(&ctx);
        if self.theme_applied.as_ref() != Some(&self.settings) {
            self.settings.apply(&ctx);
            self.theme_applied = Some(self.settings.clone());
        }
        self.sync_engine();
        self.shortcuts(&ctx);
        self.run_automation(&ctx);

        self.draw(ui);

        let actions = std::mem::take(&mut self.actions);
        for a in actions {
            self.apply(a, &ctx);
        }
        self.flush(false);
        if self.envs_dirty {
            ctx.request_repaint_after(ENV_SAVE_DELAY);
        }
        if self.last_session_save.elapsed() > Duration::from_secs(2) {
            self.save_session();
        }
        if self
            .tabs
            .iter()
            .any(|t| t.request().is_some_and(|r| r.in_flight.is_some()))
            || !self.toasts.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn on_exit(&mut self) {
        self.flush(true);
        self.save_session();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustman_core::Collection;
    use rustman_core::storage::ENVIRONMENTS_FILE;

    fn app(name: &str) -> (RustmanApp, std::path::PathBuf, egui::Context) {
        let dir = std::env::temp_dir().join(format!("rustman-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let app = RustmanApp::with_store(&ctx, Store::new(&dir));
        (app, dir, ctx)
    }

    #[test]
    fn save_in_close_dialog_saves_then_closes_the_tab() {
        let (mut app, dir, ctx) = app("close-save");
        let mut col = Collection::new("API");
        let req = Request {
            url: "https://example.com/a".into(),
            ..Request::default()
        };
        col.insert(None, Item::Request(req.clone()));
        let cid = col.id.clone();
        app.ws.collections.push(col);
        app.new_request_tab(req.clone(), Some(cid.clone()));
        let idx = app.active;
        let tabs_before = app.tabs.len();
        app.tabs[idx].request_mut().unwrap().request.url = "https://example.com/changed".into();

        app.apply(Action::CloseTab(idx), &ctx);
        assert!(matches!(app.dialog, Some(Dialog::ConfirmClose { tab }) if tab == idx));
        app.dialog = None; // the dialog closes itself when a button is clicked
        app.apply(Action::SaveAndClose(idx), &ctx);

        assert_eq!(app.tabs.len(), tabs_before - 1, "tab closed after saving");
        let saved = app.ws.collections[0].find(&req.id).unwrap();
        assert!(matches!(saved, Item::Request(r) if r.url == "https://example.com/changed"));
        assert!(app.collections_dirty);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn save_in_close_dialog_for_unsaved_request_asks_where_then_closes() {
        let (mut app, dir, ctx) = app("close-save-as");
        app.new_request_tab(Request::default(), None);
        let idx = app.active;
        app.tabs[idx].request_mut().unwrap().request.url = "https://example.com".into();
        app.apply(Action::SaveAndClose(idx), &ctx);
        assert!(
            matches!(app.dialog, Some(Dialog::SaveAs { tab, close_after: true, .. }) if tab == idx),
            "unsaved request opens Save As set to close afterwards"
        );
        assert!(
            app.tabs.len() > idx,
            "tab stays open until Save As completes"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn environment_writes_wait_for_typing_to_pause() {
        let (mut app, dir, _ctx) = app("env-debounce");
        let file = dir.join(ENVIRONMENTS_FILE);
        app.ws.envs.globals.push(KeyValue::new("k", "v"));
        app.envs_dirty = true;
        app.envs_edited_at = Some(Instant::now());
        app.flush(false);
        assert!(!file.exists(), "no write while typing");
        assert!(app.envs_dirty);

        app.envs_edited_at = Some(Instant::now() - ENV_SAVE_DELAY);
        app.flush(false);
        assert!(file.exists(), "written once typing paused");
        assert!(!app.envs_dirty);

        // Exit writes immediately even mid-typing.
        app.ws.envs.globals[0].value = "v2".into();
        app.envs_dirty = true;
        app.envs_edited_at = Some(Instant::now());
        app.flush(true);
        assert!(std::fs::read_to_string(&file).unwrap().contains("v2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn import_text_adds_postman_environment_and_merges_globals() {
        let (mut app, dir, _ctx) = app("env-import");
        let env = r#"{"id":"e1","name":"Staging","values":[{"key":"base","value":"https://s","enabled":true}],
            "_postman_variable_scope":"environment"}"#;
        app.import_text(env);
        app.import_text(env);
        assert_eq!(app.ws.envs.environments.len(), 2);
        assert_ne!(
            app.ws.envs.environments[0].id, app.ws.envs.environments[1].id,
            "re-import gets a new id"
        );
        assert!(matches!(
            &app.tabs[app.active].kind,
            TabKind::Environment(Some(_))
        ));

        app.ws.envs.globals.push(KeyValue::new("token", "old"));
        let globals = r#"{"name":"Globals","values":[{"key":"token","value":"new","enabled":true},
            {"key":"extra","value":"1","enabled":true}],"_postman_variable_scope":"globals"}"#;
        app.import_text(globals);
        let g: Vec<(&str, &str)> = app
            .ws
            .envs
            .globals
            .iter()
            .map(|v| (v.key.as_str(), v.value.as_str()))
            .collect();
        assert_eq!(g, vec![("token", "new"), ("extra", "1")]);
        assert!(app.envs_dirty);
        let _ = std::fs::remove_dir_all(dir);
    }
}
