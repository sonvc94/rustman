//! Data model shared by the desktop app and (later) the performance-test runner.

use serde::{Deserialize, Serialize};

/// Generates a new random identifier.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

impl Method {
    pub const ALL: [Method; 7] = [
        Method::Get,
        Method::Post,
        Method::Put,
        Method::Patch,
        Method::Delete,
        Method::Head,
        Method::Options,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Head => "HEAD",
            Method::Options => "OPTIONS",
        }
    }

    /// Case-insensitive parse; returns `None` for unknown methods.
    pub fn parse(s: &str) -> Option<Method> {
        let up = s.trim().to_ascii_uppercase();
        Method::ALL.into_iter().find(|m| m.as_str() == up)
    }
}

impl std::fmt::Display for Method {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A row of a key/value table (params, headers, url-encoded body, variables).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

impl KeyValue {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            enabled: true,
            description: String::new(),
        }
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// True when both key and value are empty (an untouched table row).
    pub fn is_blank(&self) -> bool {
        self.key.is_empty() && self.value.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    #[default]
    None,
    Basic,
    Bearer,
    ApiKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyLocation {
    #[default]
    Header,
    Query,
}

/// Authorization settings. All variants' fields are kept so switching the
/// kind in the UI does not lose what the user typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Auth {
    pub kind: AuthKind,
    pub basic_username: String,
    pub basic_password: String,
    pub bearer_token: String,
    pub api_key_name: String,
    pub api_key_value: String,
    pub api_key_location: ApiKeyLocation,
}

impl Auth {
    pub fn basic(user: impl Into<String>, pass: impl Into<String>) -> Self {
        Self {
            kind: AuthKind::Basic,
            basic_username: user.into(),
            basic_password: pass.into(),
            ..Default::default()
        }
    }

    pub fn bearer(token: impl Into<String>) -> Self {
        Self {
            kind: AuthKind::Bearer,
            bearer_token: token.into(),
            ..Default::default()
        }
    }

    pub fn api_key(
        name: impl Into<String>,
        value: impl Into<String>,
        location: ApiKeyLocation,
    ) -> Self {
        Self {
            kind: AuthKind::ApiKey,
            api_key_name: name.into(),
            api_key_value: value.into(),
            api_key_location: location,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BodyMode {
    #[default]
    None,
    Raw,
    UrlEncoded,
    FormData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RawLanguage {
    #[default]
    Json,
    Text,
    Xml,
}

impl RawLanguage {
    pub const ALL: [RawLanguage; 3] = [RawLanguage::Json, RawLanguage::Text, RawLanguage::Xml];

    pub fn label(&self) -> &'static str {
        match self {
            RawLanguage::Json => "JSON",
            RawLanguage::Text => "Text",
            RawLanguage::Xml => "XML",
        }
    }

    pub fn content_type(&self) -> &'static str {
        match self {
            RawLanguage::Json => "application/json",
            RawLanguage::Text => "text/plain",
            RawLanguage::Xml => "application/xml",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FormFieldKind {
    #[default]
    Text,
    File,
}

/// A multipart form-data field. For `File` fields `value` is a local path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FormField {
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub kind: FormFieldKind,
    #[serde(default = "yes")]
    pub enabled: bool,
}

impl FormField {
    pub fn text(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            kind: FormFieldKind::Text,
            enabled: true,
        }
    }

    pub fn file(key: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: path.into(),
            kind: FormFieldKind::File,
            enabled: true,
        }
    }
}

/// Request body. Data of every mode is kept so switching modes is lossless.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Body {
    pub mode: BodyMode,
    pub raw: String,
    pub raw_language: RawLanguage,
    pub urlencoded: Vec<KeyValue>,
    pub form_data: Vec<FormField>,
}

impl Body {
    pub fn raw(language: RawLanguage, text: impl Into<String>) -> Self {
        Self {
            mode: BodyMode::Raw,
            raw: text.into(),
            raw_language: language,
            ..Default::default()
        }
    }

    pub fn urlencoded(fields: Vec<KeyValue>) -> Self {
        Self {
            mode: BodyMode::UrlEncoded,
            urlencoded: fields,
            ..Default::default()
        }
    }

    pub fn form_data(fields: Vec<FormField>) -> Self {
        Self {
            mode: BodyMode::FormData,
            form_data: fields,
            ..Default::default()
        }
    }
}

/// A single HTTP request definition. `url` contains the query string;
/// `params` mirrors it (enabled rows) plus any disabled rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    #[serde(default = "new_id")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub method: Method,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub params: Vec<KeyValue>,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub body: Body,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: "Untitled Request".into(),
            method: Method::Get,
            url: String::new(),
            params: Vec::new(),
            headers: Vec::new(),
            auth: Auth::default(),
            body: Body::default(),
            description: String::new(),
        }
    }
}

impl Request {
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        let url = url.into();
        let params = crate::urlparams::params_from_url(&url, &[]);
        Self {
            method,
            url,
            params,
            ..Default::default()
        }
    }

    /// Sets the URL and re-derives the params table from its query string.
    pub fn set_url(&mut self, url: impl Into<String>) {
        self.url = url.into();
        self.params = crate::urlparams::params_from_url(&self.url, &self.params);
    }

    /// Rebuilds the URL query string from the params table.
    pub fn sync_url_from_params(&mut self) {
        self.url = crate::urlparams::url_with_params(&self.url, &self.params);
    }

    /// Display name: the name, or the URL when the name is empty.
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            if self.url.is_empty() {
                "Untitled Request"
            } else {
                &self.url
            }
        } else {
            &self.name
        }
    }

    /// Returns a copy with a fresh id.
    pub fn duplicate(&self) -> Self {
        Self {
            id: new_id(),
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    #[serde(default = "new_id")]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

impl Folder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            items: Vec::new(),
            description: String::new(),
        }
    }
}

/// A node of a collection tree.
// Requests dominate collection trees, so boxing them would not save memory.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    Folder(Folder),
    Request(Request),
}

impl Item {
    pub fn id(&self) -> &str {
        match self {
            Item::Folder(f) => &f.id,
            Item::Request(r) => &r.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Item::Folder(f) => &f.name,
            Item::Request(r) => r.display_name(),
        }
    }

    pub fn set_name(&mut self, name: String) {
        match self {
            Item::Folder(f) => f.name = name,
            Item::Request(r) => r.name = name,
        }
    }

    /// Deep copy with fresh ids for this node and all descendants.
    pub fn duplicate(&self) -> Item {
        match self {
            Item::Request(r) => Item::Request(r.duplicate()),
            Item::Folder(f) => Item::Folder(Folder {
                id: new_id(),
                name: f.name.clone(),
                items: f.items.iter().map(Item::duplicate).collect(),
                description: f.description.clone(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    #[serde(default = "new_id")]
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub variables: Vec<KeyValue>,
}

impl Collection {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            description: String::new(),
            items: Vec::new(),
            variables: Vec::new(),
        }
    }

    /// Finds a node anywhere in the tree.
    pub fn find(&self, id: &str) -> Option<&Item> {
        find_in(&self.items, id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Item> {
        find_in_mut(&mut self.items, id)
    }

    /// Finds the request with `id`.
    pub fn find_request(&self, id: &str) -> Option<&Request> {
        match self.find(id) {
            Some(Item::Request(r)) => Some(r),
            _ => None,
        }
    }

    /// Removes a node and returns it.
    pub fn remove(&mut self, id: &str) -> Option<Item> {
        remove_in(&mut self.items, id)
    }

    /// Inserts `item` into the folder `parent` (or the collection root when
    /// `parent` is `None` or not found). Returns true when inserted into
    /// the requested parent.
    pub fn insert(&mut self, parent: Option<&str>, item: Item) -> bool {
        if let Some(pid) = parent
            && let Some(Item::Folder(f)) = self.find_mut(pid)
        {
            f.items.push(item);
            return true;
        }
        self.items.push(item);
        parent.is_none()
    }

    /// Duplicates the node with `id` and places the copy right after it.
    /// Returns the new node's id.
    pub fn duplicate_item(&mut self, id: &str) -> Option<String> {
        duplicate_in(&mut self.items, id)
    }

    /// Replaces the stored request with the same id. Returns false if absent.
    pub fn update_request(&mut self, req: &Request) -> bool {
        match self.find_mut(&req.id) {
            Some(Item::Request(r)) => {
                *r = req.clone();
                true
            }
            _ => false,
        }
    }

    /// Deep copy with fresh ids for the collection and every node.
    pub fn duplicate(&self) -> Collection {
        Collection {
            id: new_id(),
            name: format!("{} Copy", self.name),
            description: self.description.clone(),
            items: self.items.iter().map(Item::duplicate).collect(),
            variables: self.variables.clone(),
        }
    }

    /// Iterates over every request in the tree (depth-first).
    pub fn requests(&self) -> Vec<&Request> {
        let mut out = Vec::new();
        collect_requests(&self.items, &mut out);
        out
    }
}

fn collect_requests<'a>(items: &'a [Item], out: &mut Vec<&'a Request>) {
    for it in items {
        match it {
            Item::Request(r) => out.push(r),
            Item::Folder(f) => collect_requests(&f.items, out),
        }
    }
}

fn find_in<'a>(items: &'a [Item], id: &str) -> Option<&'a Item> {
    for it in items {
        if it.id() == id {
            return Some(it);
        }
        if let Item::Folder(f) = it
            && let Some(found) = find_in(&f.items, id)
        {
            return Some(found);
        }
    }
    None
}

fn find_in_mut<'a>(items: &'a mut [Item], id: &str) -> Option<&'a mut Item> {
    for it in items.iter_mut() {
        if it.id() == id {
            return Some(it);
        }
        if let Item::Folder(f) = it
            && let Some(found) = find_in_mut(&mut f.items, id)
        {
            return Some(found);
        }
    }
    None
}

fn remove_in(items: &mut Vec<Item>, id: &str) -> Option<Item> {
    if let Some(pos) = items.iter().position(|i| i.id() == id) {
        return Some(items.remove(pos));
    }
    for it in items.iter_mut() {
        if let Item::Folder(f) = it
            && let Some(r) = remove_in(&mut f.items, id)
        {
            return Some(r);
        }
    }
    None
}

fn duplicate_in(items: &mut Vec<Item>, id: &str) -> Option<String> {
    if let Some(pos) = items.iter().position(|i| i.id() == id) {
        let mut copy = items[pos].duplicate();
        let new_name = format!("{} Copy", items[pos].name());
        copy.set_name(new_name);
        let new_id = copy.id().to_string();
        items.insert(pos + 1, copy);
        return Some(new_id);
    }
    for it in items.iter_mut() {
        if let Item::Folder(f) = it
            && let Some(r) = duplicate_in(&mut f.items, id)
        {
            return Some(r);
        }
    }
    None
}

/// A named set of variables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    #[serde(default = "new_id")]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub variables: Vec<KeyValue>,
}

impl Environment {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            variables: Vec::new(),
        }
    }
}

/// One sent request, kept in the History sidebar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    #[serde(default = "new_id")]
    pub id: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub request: Request,
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default)]
    pub time_ms: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_parse_is_case_insensitive() {
        assert_eq!(Method::parse("patch"), Some(Method::Patch));
        assert_eq!(Method::parse(" Get "), Some(Method::Get));
        assert_eq!(Method::parse("BREW"), None);
    }

    #[test]
    fn collection_tree_operations() {
        let mut c = Collection::new("API");
        let folder = Folder::new("Users");
        let fid = folder.id.clone();
        c.insert(None, Item::Folder(folder));
        let r = Request::new(Method::Get, "https://x.test/users");
        let rid = r.id.clone();
        assert!(c.insert(Some(&fid), Item::Request(r)));
        assert!(c.find_request(&rid).is_some());

        let dup = c.duplicate_item(&fid).expect("duplicated");
        assert_ne!(dup, fid);
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[1].name(), "Users Copy");
        // The duplicated folder's request has a fresh id.
        assert_eq!(c.requests().len(), 2);
        assert_ne!(c.requests()[0].id, c.requests()[1].id);

        let removed = c.remove(&rid).expect("removed");
        assert_eq!(removed.id(), rid);
        assert_eq!(c.requests().len(), 1);
    }

    #[test]
    fn request_json_roundtrip() {
        let mut r = Request::new(Method::Post, "http://h/a?x=1");
        r.body = Body::raw(RawLanguage::Json, "{\"a\":1}");
        r.auth = Auth::bearer("t");
        let s = serde_json::to_string(&r).unwrap();
        let back: Request = serde_json::from_str(&s).unwrap();
        assert_eq!(r, back);
    }
}
