//! Open tabs and the session file that restores them on start.

use rustman_core::{Request, Response};
use serde::{Deserialize, Serialize};
use std::time::Instant;

pub const SESSION_FILE: &str = "session.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ReqView {
    #[default]
    Params,
    Auth,
    Headers,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RespView {
    #[default]
    Body,
    Headers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyView {
    #[default]
    Pretty,
    Raw,
}

/// What the response pane shows after a send finished.
pub struct ResponseView {
    pub result: Result<Response, String>,
    pub raw: String,
    /// Pretty-printed JSON when the body is JSON.
    pub pretty: Option<String>,
}

impl ResponseView {
    pub fn new(result: Result<Response, String>) -> Self {
        let raw = match &result {
            Ok(r) => r.body_text(),
            Err(_) => String::new(),
        };
        let pretty = match &result {
            Ok(r) if r.looks_like_json() => crate::ui::highlight::pretty_json(&raw),
            _ => None,
        };
        Self {
            result,
            raw,
            pretty,
        }
    }
}

pub struct InFlight {
    pub handle: tokio::task::JoinHandle<()>,
    pub started: Instant,
}

pub struct RequestTab {
    pub request: Request,
    /// Collection the request is saved in, if any.
    pub collection_id: Option<String>,
    /// Last saved state; the tab is dirty when `request` differs.
    pub baseline: Request,
    pub req_view: ReqView,
    pub resp_view: RespView,
    pub body_view: BodyView,
    pub response: Option<ResponseView>,
    pub in_flight: Option<InFlight>,
    /// Find-in-response bar.
    pub find: FindBar,
}

/// State of the response body's find bar.
#[derive(Default)]
pub struct FindBar {
    pub open: bool,
    pub query: String,
    /// Index of the highlighted match.
    pub current: usize,
    /// Focus the query field on the next frame.
    pub focus: bool,
    /// Scroll the current match into view on the next frame.
    pub scroll: bool,
}

impl RequestTab {
    pub fn new(request: Request, collection_id: Option<String>) -> Self {
        Self {
            baseline: request.clone(),
            request,
            collection_id,
            req_view: ReqView::Params,
            resp_view: RespView::Body,
            body_view: BodyView::Pretty,
            response: None,
            in_flight: None,
            find: FindBar::default(),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.request != self.baseline
    }

    pub fn mark_saved(&mut self) {
        self.baseline = self.request.clone();
    }
}

pub enum TabKind {
    Request(Box<RequestTab>),
    /// Variables editor; `None` is the global scope.
    Environment(Option<String>),
    /// Load test configuration, live run and results.
    Performance(Box<crate::perf::PerfTab>),
}

pub struct Tab {
    pub id: u64,
    pub kind: TabKind,
}

impl Tab {
    pub fn request(&self) -> Option<&RequestTab> {
        match &self.kind {
            TabKind::Request(r) => Some(r),
            _ => None,
        }
    }

    pub fn request_mut(&mut self) -> Option<&mut RequestTab> {
        match &mut self.kind {
            TabKind::Request(r) => Some(r),
            _ => None,
        }
    }

    pub fn perf(&self) -> Option<&crate::perf::PerfTab> {
        match &self.kind {
            TabKind::Performance(p) => Some(p),
            _ => None,
        }
    }

    pub fn perf_mut(&mut self) -> Option<&mut crate::perf::PerfTab> {
        match &mut self.kind {
            TabKind::Performance(p) => Some(p),
            _ => None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.request().is_some_and(RequestTab::is_dirty)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SidebarSection {
    #[default]
    Collections,
    Environments,
    History,
    Performance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[allow(clippy::large_enum_variant)] // short-lived, serialized once per save
pub enum SessionTab {
    Request {
        request: Request,
        baseline: Request,
        collection_id: Option<String>,
        #[serde(default)]
        view: ReqView,
    },
    Environment {
        env_id: Option<String>,
    },
    Performance {
        config: crate::perf::PerfConfig,
        /// Run shown in the tab, restored from the load-test history.
        #[serde(default)]
        result_id: Option<String>,
    },
}

/// Open tabs and sidebar state, restored on the next start.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    pub active: usize,
    pub sidebar: SidebarSection,
}

impl Session {
    pub fn capture(tabs: &[Tab], active: usize, sidebar: SidebarSection) -> Self {
        Self {
            tabs: tabs
                .iter()
                .map(|t| match &t.kind {
                    TabKind::Request(r) => SessionTab::Request {
                        request: r.request.clone(),
                        baseline: r.baseline.clone(),
                        collection_id: r.collection_id.clone(),
                        view: r.req_view,
                    },
                    TabKind::Environment(e) => SessionTab::Environment { env_id: e.clone() },
                    TabKind::Performance(p) => SessionTab::Performance {
                        config: p.config.clone(),
                        result_id: p.result.as_ref().map(|r| r.id.clone()),
                    },
                })
                .collect(),
            active,
            sidebar,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustman_core::Method;

    #[test]
    fn dirty_tracking() {
        let mut t = RequestTab::new(Request::new(Method::Get, "http://a"), None);
        assert!(!t.is_dirty());
        t.request.set_url("http://a?x=1");
        assert!(t.is_dirty());
        t.mark_saved();
        assert!(!t.is_dirty());
    }

    #[test]
    fn session_roundtrip() {
        let tabs = vec![
            Tab {
                id: 1,
                kind: TabKind::Request(Box::new(RequestTab::new(
                    Request::new(Method::Post, "http://b"),
                    Some("c".into()),
                ))),
            },
            Tab {
                id: 2,
                kind: TabKind::Environment(None),
            },
            Tab {
                id: 3,
                kind: TabKind::Performance(Box::new(crate::perf::PerfTab::new(
                    crate::perf::PerfConfig::for_target(Some("c".into()), None),
                ))),
            },
        ];
        let s = Session::capture(&tabs, 1, SidebarSection::History);
        let text = serde_json::to_string(&s).unwrap();
        let back: Session = serde_json::from_str(&text).unwrap();
        assert_eq!(back.tabs.len(), 3);
        assert!(
            matches!(&back.tabs[2], SessionTab::Performance { config, result_id: None } if config.collection_id.as_deref() == Some("c"))
        );
        assert_eq!(back.active, 1);
        assert_eq!(back.sidebar, SidebarSection::History);
        assert!(
            matches!(&back.tabs[0], SessionTab::Request { collection_id: Some(c), .. } if c == "c")
        );
    }
}
