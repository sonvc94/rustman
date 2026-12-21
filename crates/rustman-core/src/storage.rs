//! Local JSON persistence in the OS application-data directory.
//!
//! * macOS: `~/Library/Application Support/dev.Rustman.Rustman`
//! * Windows: `%APPDATA%\Rustman\Rustman\data`
//! * Linux: `~/.local/share/rustman`
//!
//! Set `RUSTMAN_DATA_DIR` to use another directory (handy for tests and
//! for keeping separate workspaces).

use crate::model::{Collection, Environment, HistoryEntry, KeyValue};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

pub const DATA_DIR_ENV: &str = "RUSTMAN_DATA_DIR";

pub const COLLECTIONS_FILE: &str = "collections.json";
pub const ENVIRONMENTS_FILE: &str = "environments.json";
pub const HISTORY_FILE: &str = "history.json";

/// Directory holding all JSON files.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `RUSTMAN_DATA_DIR`, else the platform data dir, else `./rustman-data`.
    pub fn default_location() -> PathBuf {
        if let Some(p) = std::env::var_os(DATA_DIR_ENV).filter(|p| !p.is_empty()) {
            return PathBuf::from(p);
        }
        directories::ProjectDirs::from("dev", "Rustman", "Rustman")
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("rustman-data"))
    }

    pub fn open_default() -> Self {
        Self::new(Self::default_location())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.root.join(file)
    }

    /// Reads `file`; a missing file yields `None`, a corrupt file is moved
    /// aside to `<file>.corrupt` so the user's data is not overwritten.
    pub fn load<T: DeserializeOwned>(&self, file: &str) -> Option<T> {
        let path = self.path(file);
        let text = std::fs::read_to_string(&path).ok()?;
        match serde_json::from_str(&text) {
            Ok(v) => Some(v),
            Err(_) => {
                let _ = std::fs::rename(&path, self.path(&format!("{file}.corrupt")));
                None
            }
        }
    }

    pub fn load_or_default<T: DeserializeOwned + Default>(&self, file: &str) -> T {
        self.load(file).unwrap_or_default()
    }

    /// Writes `value` atomically (temp file + rename).
    pub fn save<T: Serialize + ?Sized>(&self, file: &str, value: &T) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
        let tmp = self.path(&format!("{file}.tmp"));
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, self.path(file))
    }
}

/// Environments file: named environments plus the global scope.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct EnvironmentsFile {
    pub globals: Vec<KeyValue>,
    pub environments: Vec<Environment>,
    pub active: Option<String>,
}

/// Everything the API client keeps on disk except UI settings.
#[derive(Debug, Clone, Default)]
pub struct Workspace {
    pub collections: Vec<Collection>,
    pub envs: EnvironmentsFile,
    pub history: Vec<HistoryEntry>,
}

/// Maximum number of history entries kept.
pub const HISTORY_LIMIT: usize = 500;

impl Workspace {
    pub fn load(store: &Store) -> Self {
        Self {
            collections: store.load_or_default(COLLECTIONS_FILE),
            envs: store.load_or_default(ENVIRONMENTS_FILE),
            history: store.load_or_default(HISTORY_FILE),
        }
    }

    pub fn save_collections(&self, store: &Store) -> std::io::Result<()> {
        store.save(COLLECTIONS_FILE, &self.collections)
    }

    pub fn save_environments(&self, store: &Store) -> std::io::Result<()> {
        store.save(ENVIRONMENTS_FILE, &self.envs)
    }

    pub fn save_history(&self, store: &Store) -> std::io::Result<()> {
        store.save(HISTORY_FILE, &self.history)
    }

    pub fn save_all(&self, store: &Store) -> std::io::Result<()> {
        self.save_collections(store)?;
        self.save_environments(store)?;
        self.save_history(store)
    }

    /// Adds a history entry at the front, trimming to [`HISTORY_LIMIT`].
    pub fn push_history(&mut self, entry: HistoryEntry) {
        self.history.insert(0, entry);
        self.history.truncate(HISTORY_LIMIT);
    }

    pub fn active_environment(&self) -> Option<&Environment> {
        let id = self.envs.active.as_deref()?;
        self.envs.environments.iter().find(|e| e.id == id)
    }

    /// Variable scopes for a request: active environment, then the owning
    /// collection's variables, then globals.
    pub fn var_context(&self, collection_id: Option<&str>) -> crate::vars::VarContext {
        let mut ctx = crate::vars::VarContext::new();
        if let Some(env) = self.active_environment() {
            ctx.push_scope(&env.variables);
        }
        if let Some(c) = collection_id.and_then(|id| self.collections.iter().find(|c| c.id == id)) {
            ctx.push_scope(&c.variables);
        }
        ctx.push_scope(&self.envs.globals);
        ctx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    fn temp_store(tag: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("rustman-store-test-{tag}-{}", new_id()));
        Store::new(dir)
    }

    #[test]
    fn workspace_persists_and_reloads() {
        let store = temp_store("ws");
        let mut ws = Workspace::default();
        let mut c = Collection::new("C");
        c.items
            .push(Item::Request(Request::new(Method::Get, "http://h/")));
        ws.collections.push(c);
        let mut env = Environment::new("Dev");
        env.variables.push(KeyValue::new("host", "dev.local"));
        ws.envs.active = Some(env.id.clone());
        ws.envs.environments.push(env);
        ws.envs.globals.push(KeyValue::new("g", "1"));
        ws.push_history(HistoryEntry {
            id: new_id(),
            timestamp: chrono::Utc::now(),
            request: Request::new(Method::Post, "http://h/x"),
            status: Some(201),
            time_ms: Some(12.5),
        });
        ws.save_all(&store).unwrap();

        let back = Workspace::load(&store);
        assert_eq!(back.collections, ws.collections);
        assert_eq!(back.envs, ws.envs);
        assert_eq!(back.history, ws.history);
        assert_eq!(
            back.var_context(None).apply("{{host}}-{{g}}"),
            "dev.local-1"
        );
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn corrupt_file_is_moved_aside() {
        let store = temp_store("corrupt");
        std::fs::create_dir_all(store.root()).unwrap();
        std::fs::write(store.path(COLLECTIONS_FILE), "{not json").unwrap();
        let ws = Workspace::load(&store);
        assert!(ws.collections.is_empty());
        assert!(store.path("collections.json.corrupt").exists());
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn history_is_trimmed() {
        let mut ws = Workspace::default();
        for _ in 0..HISTORY_LIMIT + 5 {
            ws.push_history(HistoryEntry {
                id: new_id(),
                timestamp: chrono::Utc::now(),
                request: Request::default(),
                status: None,
                time_ms: None,
            });
        }
        assert_eq!(ws.history.len(), HISTORY_LIMIT);
    }
}
