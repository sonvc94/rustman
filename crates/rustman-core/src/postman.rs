//! Import and export of Postman Collection Format v2.1 (also reads v2.0).
//!
//! Spec: <https://schema.getpostman.com/json/collection/v2.1.0/collection.json>

use crate::model::*;
use serde_json::{Map, Value, json};

pub const SCHEMA_V21: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ImportError {
    #[error("Not valid JSON: {0}")]
    Json(String),
    #[error("Not a Postman file: {0}")]
    Format(String),
}

// ---------------------------------------------------------------- import

/// Parses a Postman v2.0/v2.1 collection JSON document.
pub fn import_collection(json_text: &str) -> Result<Collection, ImportError> {
    let v: Value = serde_json::from_str(json_text).map_err(|e| ImportError::Json(e.to_string()))?;
    import_value(&v)
}

pub fn import_value(v: &Value) -> Result<Collection, ImportError> {
    let info = v
        .get("info")
        .and_then(Value::as_object)
        .ok_or_else(|| ImportError::Format("missing \"info\" object".into()))?;
    let name = info
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Imported Collection")
        .to_string();
    let items = v
        .get("item")
        .and_then(Value::as_array)
        .ok_or_else(|| ImportError::Format("missing \"item\" array".into()))?;
    let root_auth = v.get("auth").and_then(parse_auth);
    let mut c = Collection::new(name);
    if let Some(id) = info.get("_postman_id").and_then(Value::as_str) {
        c.id = id.to_string();
    }
    c.description = description(info.get("description"));
    c.items = items
        .iter()
        .map(|i| import_item(i, root_auth.as_ref()))
        .collect();
    c.variables = v
        .get("variable")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(kv_from).collect())
        .unwrap_or_default();
    Ok(c)
}

fn description(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) => o
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn str_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn kv_from(v: &Value) -> KeyValue {
    KeyValue {
        key: str_of(v.get("key")),
        value: str_of(v.get("value")),
        enabled: !v.get("disabled").and_then(Value::as_bool).unwrap_or(false),
        description: description(v.get("description")),
    }
}

fn import_item(v: &Value, inherited_auth: Option<&Auth>) -> Item {
    let name = str_of(v.get("name"));
    let id = v
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(new_id);
    if let Some(children) = v.get("item").and_then(Value::as_array) {
        let own_auth = v.get("auth").and_then(parse_auth);
        let auth = own_auth.as_ref().or(inherited_auth);
        Item::Folder(Folder {
            id,
            name,
            items: children.iter().map(|c| import_item(c, auth)).collect(),
            description: description(v.get("description")),
        })
    } else {
        let mut r = import_request(v.get("request").unwrap_or(&Value::Null), inherited_auth);
        r.id = id;
        r.name = name;
        Item::Request(r)
    }
}

fn import_request(v: &Value, inherited_auth: Option<&Auth>) -> Request {
    let mut r = Request {
        name: String::new(),
        ..Default::default()
    };
    if let Value::String(url) = v {
        r.set_url(url.clone());
        return r;
    }
    r.method = v
        .get("method")
        .and_then(Value::as_str)
        .and_then(Method::parse)
        .unwrap_or_default();
    r.description = description(v.get("description"));

    // URL: prefer "raw"; otherwise rebuild from parts.
    let (url, query) = match v.get("url") {
        Some(Value::String(s)) => (s.clone(), None),
        Some(Value::Object(o)) => {
            let query: Option<Vec<KeyValue>> = o
                .get("query")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(kv_from).collect());
            let raw = o.get("raw").and_then(Value::as_str).map(str::to_string);
            let url = raw.unwrap_or_else(|| url_from_parts(o, query.as_deref().unwrap_or(&[])));
            (url, query)
        }
        _ => (String::new(), None),
    };
    r.url = url;
    r.params = match query {
        // Use the structured query (it carries disabled rows) when present.
        Some(q) => q,
        None => crate::urlparams::params_from_url(&r.url, &[]),
    };

    r.headers = match v.get("header") {
        Some(Value::Array(a)) => a.iter().map(kv_from).collect(),
        Some(Value::String(s)) => s
            .lines()
            .filter_map(|l| l.split_once(':'))
            .map(|(k, val)| KeyValue::new(k.trim(), val.trim()))
            .collect(),
        _ => Vec::new(),
    };

    r.auth = match v.get("auth") {
        Some(a) => parse_auth(a).unwrap_or_default(),
        None => inherited_auth.cloned().unwrap_or_default(),
    };

    if let Some(b) = v.get("body").and_then(Value::as_object) {
        r.body = parse_body(b);
    }
    r
}

fn url_from_parts(o: &Map<String, Value>, query: &[KeyValue]) -> String {
    let join = |v: Option<&Value>, sep: &str| match v {
        Some(Value::Array(a)) => a
            .iter()
            .map(|p| str_of(Some(p)))
            .collect::<Vec<_>>()
            .join(sep),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    let mut url = String::new();
    let protocol = str_of(o.get("protocol"));
    if !protocol.is_empty() {
        url.push_str(&protocol);
        url.push_str("://");
    }
    url.push_str(&join(o.get("host"), "."));
    let port = str_of(o.get("port"));
    if !port.is_empty() {
        url.push(':');
        url.push_str(&port);
    }
    let path = join(o.get("path"), "/");
    if !path.is_empty() {
        if !path.starts_with('/') {
            url.push('/');
        }
        url.push_str(&path);
    }
    crate::urlparams::url_with_params(&url, query)
}

fn auth_param(list: Option<&Value>, key: &str) -> String {
    match list {
        Some(Value::Array(a)) => a
            .iter()
            .find(|p| p.get("key").and_then(Value::as_str) == Some(key))
            .map(|p| str_of(p.get("value")))
            .unwrap_or_default(),
        // v2.0 used objects: {"username": "...", ...}
        Some(Value::Object(o)) => str_of(o.get(key)),
        _ => String::new(),
    }
}

fn parse_auth(v: &Value) -> Option<Auth> {
    let kind = v.get("type").and_then(Value::as_str)?;
    Some(match kind {
        "basic" => {
            let p = v.get("basic");
            Auth::basic(auth_param(p, "username"), auth_param(p, "password"))
        }
        "bearer" => Auth::bearer(auth_param(v.get("bearer"), "token")),
        "apikey" => {
            let p = v.get("apikey");
            let loc = if auth_param(p, "in") == "query" {
                ApiKeyLocation::Query
            } else {
                ApiKeyLocation::Header
            };
            Auth::api_key(auth_param(p, "key"), auth_param(p, "value"), loc)
        }
        _ => Auth::default(),
    })
}

fn parse_body(b: &Map<String, Value>) -> Body {
    let mut body = Body::default();
    let mode = b.get("mode").and_then(Value::as_str).unwrap_or("");
    let disabled = b.get("disabled").and_then(Value::as_bool).unwrap_or(false);
    match mode {
        "raw" => {
            body.mode = BodyMode::Raw;
            body.raw = str_of(b.get("raw"));
            let lang = b
                .get("options")
                .and_then(|o| o.get("raw"))
                .and_then(|r| r.get("language"))
                .and_then(Value::as_str)
                .unwrap_or("text");
            body.raw_language = match lang {
                "json" => RawLanguage::Json,
                "xml" | "html" => RawLanguage::Xml,
                _ => RawLanguage::Text,
            };
        }
        "urlencoded" => {
            body.mode = BodyMode::UrlEncoded;
            body.urlencoded = b
                .get("urlencoded")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(kv_from).collect())
                .unwrap_or_default();
        }
        "formdata" => {
            body.mode = BodyMode::FormData;
            body.form_data = b
                .get("formdata")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|f| {
                            let is_file = f.get("type").and_then(Value::as_str) == Some("file");
                            let value = if is_file {
                                match f.get("src") {
                                    Some(Value::Array(srcs)) => str_of(srcs.first()),
                                    other => str_of(other),
                                }
                            } else {
                                str_of(f.get("value"))
                            };
                            FormField {
                                key: str_of(f.get("key")),
                                value,
                                kind: if is_file {
                                    FormFieldKind::File
                                } else {
                                    FormFieldKind::Text
                                },
                                enabled: !f
                                    .get("disabled")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
        }
        _ => {}
    }
    if disabled {
        body.mode = BodyMode::None;
    }
    body
}

// ---------------------------------------------------------------- export

/// Serializes a collection as Postman v2.1 JSON (pretty-printed).
pub fn export_collection(c: &Collection) -> String {
    serde_json::to_string_pretty(&export_value(c)).expect("JSON values always serialize")
}

pub fn export_value(c: &Collection) -> Value {
    let mut info = json!({
        "_postman_id": c.id,
        "name": c.name,
        "schema": SCHEMA_V21,
    });
    if !c.description.is_empty() {
        info["description"] = json!(c.description);
    }
    let mut root = json!({
        "info": info,
        "item": c.items.iter().map(export_item).collect::<Vec<_>>(),
    });
    if !c.variables.is_empty() {
        root["variable"] = json!(
            c.variables
                .iter()
                .map(|v| kv_json(v, true))
                .collect::<Vec<_>>()
        );
    }
    root
}

// ---------------------------------------------------------------- environments

/// Whether a Postman variables file holds an environment or the globals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableScope {
    Environment,
    Globals,
}

/// A parsed Postman environment or globals export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedVariables {
    pub scope: VariableScope,
    /// The environment as it was exported (for globals: the file's name).
    pub environment: Environment,
}

/// True when `v` looks like a Postman environment/globals file rather than
/// a collection.
pub fn is_variables_file(v: &Value) -> bool {
    v.get("values").is_some_and(Value::is_array)
        && v.get("info").is_none()
        && v.get("item").is_none()
}

/// Parses a Postman environment (`*.postman_environment.json`) or globals
/// (`*.postman_globals.json`) export.
pub fn import_environment(json_text: &str) -> Result<ImportedVariables, ImportError> {
    let v: Value = serde_json::from_str(json_text).map_err(|e| ImportError::Json(e.to_string()))?;
    if !is_variables_file(&v) {
        return Err(ImportError::Format(
            "missing \"values\" array of an environment".into(),
        ));
    }
    let scope = match v.get("_postman_variable_scope").and_then(Value::as_str) {
        Some("globals") => VariableScope::Globals,
        _ => VariableScope::Environment,
    };
    let default_name = match scope {
        VariableScope::Globals => "Globals",
        VariableScope::Environment => "Imported Environment",
    };
    let mut environment = Environment::new(
        v.get("name")
            .and_then(Value::as_str)
            .unwrap_or(default_name),
    );
    if let Some(id) = v
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        environment.id = id.to_string();
    }
    environment.variables = v["values"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| KeyValue {
            key: str_of(e.get("key")),
            value: str_of(e.get("value")),
            enabled: e.get("enabled").and_then(Value::as_bool).unwrap_or(true)
                && !e.get("disabled").and_then(Value::as_bool).unwrap_or(false),
            description: description(e.get("description")),
        })
        .filter(|kv| !kv.key.is_empty() || !kv.value.is_empty())
        .collect();
    Ok(ImportedVariables { scope, environment })
}

fn variables_value(id: &str, name: &str, vars: &[KeyValue], scope: &str) -> Value {
    json!({
        "id": id,
        "name": name,
        "values": vars
            .iter()
            .filter(|kv| !kv.is_blank())
            .map(|kv| {
                let mut o = json!({ "key": kv.key, "value": kv.value, "type": "default", "enabled": kv.enabled });
                if !kv.description.is_empty() {
                    o["description"] = json!(kv.description);
                }
                o
            })
            .collect::<Vec<_>>(),
        "_postman_variable_scope": scope,
        "_postman_exported_at": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "_postman_exported_using": concat!("Rustman/", env!("CARGO_PKG_VERSION")),
    })
}

/// Exports an environment in Postman's environment format.
pub fn export_environment(env: &Environment) -> String {
    let v = variables_value(&env.id, &env.name, &env.variables, "environment");
    serde_json::to_string_pretty(&v).expect("JSON values always serialize")
}

/// Exports global variables in Postman's globals format.
pub fn export_globals(globals: &[KeyValue]) -> String {
    let v = variables_value(&new_id(), "Globals", globals, "globals");
    serde_json::to_string_pretty(&v).expect("JSON values always serialize")
}

fn kv_json(kv: &KeyValue, with_type: bool) -> Value {
    let mut o = json!({ "key": kv.key, "value": kv.value });
    if with_type {
        o["type"] = json!("string");
    } else {
        o["type"] = json!("text");
    }
    if !kv.enabled {
        o["disabled"] = json!(true);
    }
    if !kv.description.is_empty() {
        o["description"] = json!(kv.description);
    }
    o
}

fn export_item(item: &Item) -> Value {
    match item {
        Item::Folder(f) => {
            let mut o = json!({
                "id": f.id,
                "name": f.name,
                "item": f.items.iter().map(export_item).collect::<Vec<_>>(),
            });
            if !f.description.is_empty() {
                o["description"] = json!(f.description);
            }
            o
        }
        Item::Request(r) => json!({
            "id": r.id,
            "name": r.name,
            "request": export_request(r),
            "response": [],
        }),
    }
}

fn export_request(r: &Request) -> Value {
    let mut o = json!({
        "method": r.method.as_str(),
        "header": r.headers.iter().map(|h| kv_json(h, false)).collect::<Vec<_>>(),
        "url": export_url(r),
    });
    if !r.description.is_empty() {
        o["description"] = json!(r.description);
    }
    if let Some(a) = export_auth(&r.auth) {
        o["auth"] = a;
    }
    if let Some(b) = export_body(&r.body) {
        o["body"] = b;
    }
    o
}

fn export_url(r: &Request) -> Value {
    let (base, _, _) = crate::urlparams::split_url(&r.url);
    let mut o = Map::new();
    o.insert("raw".into(), json!(r.url));
    let (protocol, rest) = match base.find("://") {
        Some(i) => (Some(&base[..i]), &base[i + 3..]),
        None => (None, base),
    };
    if let Some(p) = protocol {
        o.insert("protocol".into(), json!(p));
    }
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
        None => (rest, None),
    };
    // Split the port off unless the host is a {{variable}} containing ':'.
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => (h, Some(p)),
        _ => (hostport, None),
    };
    if !host.is_empty() {
        o.insert("host".into(), json!(host.split('.').collect::<Vec<_>>()));
    }
    if let Some(p) = port {
        o.insert("port".into(), json!(p));
    }
    if let Some(p) = path {
        o.insert("path".into(), json!(p.split('/').collect::<Vec<_>>()));
    }
    if !r.params.is_empty() {
        o.insert(
            "query".into(),
            json!(
                r.params
                    .iter()
                    .map(|p| {
                        let mut q = json!({ "key": p.key, "value": p.value });
                        if !p.enabled {
                            q["disabled"] = json!(true);
                        }
                        if !p.description.is_empty() {
                            q["description"] = json!(p.description);
                        }
                        q
                    })
                    .collect::<Vec<_>>()
            ),
        );
    }
    Value::Object(o)
}

fn param(key: &str, value: &str) -> Value {
    json!({ "key": key, "value": value, "type": "string" })
}

fn export_auth(a: &Auth) -> Option<Value> {
    Some(match a.kind {
        AuthKind::None => return None,
        AuthKind::Basic => json!({
            "type": "basic",
            "basic": [param("username", &a.basic_username), param("password", &a.basic_password)],
        }),
        AuthKind::Bearer => json!({
            "type": "bearer",
            "bearer": [param("token", &a.bearer_token)],
        }),
        AuthKind::ApiKey => json!({
            "type": "apikey",
            "apikey": [
                param("key", &a.api_key_name),
                param("value", &a.api_key_value),
                param("in", match a.api_key_location {
                    ApiKeyLocation::Header => "header",
                    ApiKeyLocation::Query => "query",
                }),
            ],
        }),
    })
}

fn export_body(b: &Body) -> Option<Value> {
    Some(match b.mode {
        BodyMode::None => return None,
        BodyMode::Raw => json!({
            "mode": "raw",
            "raw": b.raw,
            "options": { "raw": { "language": match b.raw_language {
                RawLanguage::Json => "json",
                RawLanguage::Text => "text",
                RawLanguage::Xml => "xml",
            } } },
        }),
        BodyMode::UrlEncoded => json!({
            "mode": "urlencoded",
            "urlencoded": b.urlencoded.iter().map(|f| kv_json(f, false)).collect::<Vec<_>>(),
        }),
        BodyMode::FormData => json!({
            "mode": "formdata",
            "formdata": b.form_data.iter().map(|f| {
                let mut o = match f.kind {
                    FormFieldKind::Text => json!({ "key": f.key, "value": f.value, "type": "text" }),
                    FormFieldKind::File => json!({ "key": f.key, "src": f.value, "type": "file" }),
                };
                if !f.enabled {
                    o["disabled"] = json!(true);
                }
                o
            }).collect::<Vec<_>>(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Collection {
        let mut c = Collection::new("Sample API");
        c.description = "Demo".into();
        c.variables = vec![KeyValue::new("baseUrl", "https://api.example.com")];

        let mut get = Request::new(Method::Get, "{{baseUrl}}/users?page=2&limit=10");
        get.name = "List users".into();
        get.params.push(KeyValue::new("debug", "1").disabled());
        get.headers = vec![
            KeyValue::new("Accept", "application/json"),
            KeyValue::new("X-Trace", "on").disabled(),
        ];
        get.auth = Auth::bearer("{{token}}");

        let mut post = Request::new(Method::Post, "https://api.example.com:8443/users");
        post.name = "Create user".into();
        post.body = Body::raw(RawLanguage::Json, "{\n  \"name\": \"Ann\"\n}");
        post.auth = Auth::basic("u", "p");

        let mut form = Request::new(Method::Put, "http://localhost:3000/upload");
        form.name = "Upload".into();
        form.body = Body::form_data(vec![
            FormField::text("title", "cat"),
            FormField::file("file", "/tmp/cat.png"),
        ]);
        form.auth = Auth::api_key("X-Api-Key", "k", ApiKeyLocation::Query);

        let mut enc = Request::new(Method::Patch, "http://localhost/login");
        enc.name = "Login".into();
        enc.body = Body::urlencoded(vec![
            KeyValue::new("user", "a"),
            KeyValue::new("pass", "b").disabled(),
        ]);

        let mut folder = Folder::new("Users");
        folder.items = vec![Item::Request(get), Item::Request(post)];
        let mut nested = Folder::new("Nested");
        nested.items = vec![Item::Request(form)];
        folder.items.push(Item::Folder(nested));
        c.items = vec![Item::Folder(folder), Item::Request(enc)];
        c
    }

    #[test]
    fn postman_export_import_roundtrip() {
        let c = sample();
        let text = export_collection(&c);
        assert!(text.contains(SCHEMA_V21));
        let back = import_collection(&text).expect("import");
        assert_eq!(back, c);
    }

    #[test]
    fn postman_export_shape() {
        let v = export_value(&sample());
        let req = &v["item"][0]["item"][0]["request"];
        assert_eq!(req["method"], "GET");
        assert_eq!(req["url"]["host"], json!(["{{baseUrl}}"]));
        assert_eq!(req["url"]["path"], json!(["users"]));
        assert_eq!(req["url"]["query"][2]["disabled"], json!(true));
        assert_eq!(req["auth"]["type"], "bearer");
        let post = &v["item"][0]["item"][1]["request"];
        assert_eq!(post["url"]["port"], "8443");
        assert_eq!(post["body"]["options"]["raw"]["language"], "json");
    }

    #[test]
    fn postman_import_real_world_document() {
        // Shape produced by the Postman app, with auth inherited from the
        // collection, string urls, v2.0-style auth objects and file src arrays.
        let doc = r#"{
          "info": {"_postman_id": "abc", "name": "Shop", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json",
                   "description": {"content": "Shop API"}},
          "auth": {"type": "bearer", "bearer": [{"key": "token", "value": "root-token", "type": "string"}]},
          "item": [
            {"name": "Products", "item": [
              {"name": "All", "request": {"method": "get", "header": [],
                 "url": {"protocol": "https", "host": ["shop", "test"], "path": ["v1", "products"],
                         "query": [{"key": "q", "value": "x"}]}}},
              {"name": "Public", "request": {"method": "GET", "auth": {"type": "noauth"}, "url": "https://shop.test/ping"}}
            ]},
            {"name": "Basic", "request": {"method": "POST", "url": "https://shop.test/b",
               "auth": {"type": "basic", "basic": {"username": "u", "password": "p"}},
               "body": {"mode": "formdata", "formdata": [{"key": "f", "src": ["/a.txt"], "type": "file"}]}}},
            {"name": "Bare", "request": "https://shop.test/bare?z=1"}
          ],
          "variable": [{"key": "v", "value": 3}]
        }"#;
        let c = import_collection(doc).expect("import");
        assert_eq!(c.id, "abc");
        assert_eq!(c.description, "Shop API");
        assert_eq!(c.variables[0], KeyValue::new("v", "3"));
        let reqs = c.requests();
        assert_eq!(reqs.len(), 4);
        assert_eq!(reqs[0].url, "https://shop.test/v1/products?q=x");
        assert_eq!(reqs[0].auth, Auth::bearer("root-token"));
        assert_eq!(reqs[1].auth.kind, AuthKind::None);
        assert_eq!(reqs[2].auth, Auth::basic("u", "p"));
        assert_eq!(reqs[2].body.form_data[0], FormField::file("f", "/a.txt"));
        assert_eq!(reqs[3].params, vec![KeyValue::new("z", "1")]);
        assert_eq!(reqs[3].method, Method::Get);
    }

    #[test]
    fn rejects_non_collections() {
        assert!(matches!(
            import_collection("{}"),
            Err(ImportError::Format(_))
        ));
        assert!(matches!(
            import_collection("nope"),
            Err(ImportError::Json(_))
        ));
    }

    #[test]
    fn imports_postman_environment_and_globals_files() {
        // Shape of a file exported by Postman (Environments → Export).
        let env = r#"{
            "id": "5f0c1e2a-1111-4c3b-9d7e-000000000001",
            "name": "Staging",
            "values": [
                {"key": "baseUrl", "value": "https://staging.example.com", "type": "default", "enabled": true},
                {"key": "token", "value": "s3cret", "type": "secret", "enabled": true},
                {"key": "old", "value": "x", "type": "default", "enabled": false}
            ],
            "_postman_variable_scope": "environment",
            "_postman_exported_at": "2024-05-02T08:00:00.000Z",
            "_postman_exported_using": "Postman/11.0.0"
        }"#;
        let imp = import_environment(env).unwrap();
        assert_eq!(imp.scope, VariableScope::Environment);
        assert_eq!(imp.environment.name, "Staging");
        assert_eq!(imp.environment.id, "5f0c1e2a-1111-4c3b-9d7e-000000000001");
        assert_eq!(imp.environment.variables.len(), 3);
        assert_eq!(
            imp.environment.variables[1],
            KeyValue::new("token", "s3cret")
        );
        assert!(!imp.environment.variables[2].enabled);

        let globals = r#"{"id":"g","name":"My Workspace Globals","values":[{"key":"g","value":"1","enabled":true}],"_postman_variable_scope":"globals"}"#;
        let imp = import_environment(globals).unwrap();
        assert_eq!(imp.scope, VariableScope::Globals);
        assert_eq!(imp.environment.variables, vec![KeyValue::new("g", "1")]);

        assert!(import_environment(&export_collection(&sample())).is_err());
        assert!(import_environment("nope").is_err());
        assert!(is_variables_file(&serde_json::from_str(env).unwrap()));
    }

    #[test]
    fn environment_and_globals_round_trip() {
        let mut env = Environment::new("Dev");
        env.variables = vec![
            KeyValue::new("host", "localhost:8080"),
            KeyValue::new("secret", "a\"b{{x}}"),
            KeyValue::new("off", "1").disabled(),
            KeyValue::new("", ""),
        ];
        env.variables[0].description = "API host".into();
        let json = export_environment(&env);
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["_postman_variable_scope"], "environment");
        assert_eq!(v["values"][2]["enabled"], false);
        assert_eq!(
            v["values"].as_array().unwrap().len(),
            3,
            "blank rows are dropped"
        );
        let back = import_environment(&json).unwrap();
        assert_eq!(back.scope, VariableScope::Environment);
        assert_eq!(back.environment.id, env.id);
        assert_eq!(back.environment.name, env.name);
        assert_eq!(back.environment.variables, env.variables[..3]);

        let globals = vec![KeyValue::new("g", "1"), KeyValue::new("h", "2").disabled()];
        let json = export_globals(&globals);
        let back = import_environment(&json).unwrap();
        assert_eq!(back.scope, VariableScope::Globals);
        assert_eq!(back.environment.variables, globals);
    }
}
