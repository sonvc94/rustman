//! Request preparation (variable resolution, auth, body encoding) and
//! execution with `reqwest`.
//!
//! The split between [`prepare`] and [`HttpEngine::execute`] lets a load
//! runner resolve a request once and fire it many times with one shared
//! connection pool.

use crate::model::{ApiKeyLocation, AuthKind, BodyMode, FormFieldKind, Method, Request};
use crate::vars::VarContext;
use base64::Engine as _;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

pub const USER_AGENT: &str = concat!("Rustman/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum HttpError {
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),
    #[error("Invalid header: {0}")]
    InvalidHeader(String),
    #[error("Could not read file {path}: {reason}")]
    File { path: String, reason: String },
    #[error("Request timed out")]
    Timeout,
    #[error("Could not connect: {0}")]
    Connect(String),
    #[error("{0}")]
    Other(String),
}

/// A multipart part ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedPart {
    Text { name: String, value: String },
    File { name: String, path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PreparedBody {
    #[default]
    None,
    Bytes(Vec<u8>),
    Multipart(Vec<PreparedPart>),
}

/// A fully resolved request: no variables left to substitute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: PreparedBody,
    /// Variables referenced by the request that no scope defines.
    pub unresolved: Vec<String>,
    /// A dynamic variable (`{{$guid}}` …) was used: prepare again for every
    /// send to get fresh values.
    pub dynamic: bool,
}

impl PreparedRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn has_header(headers: &[(String, String)], name: &str) -> bool {
    headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
}

/// Adds `http://` when the URL has no scheme, as API clients usually do.
pub fn normalize_url(url: &str) -> String {
    let t = url.trim();
    if t.contains("://") {
        t.to_string()
    } else {
        format!("http://{t}")
    }
}

/// Resolves variables and builds the final URL, headers and body.
pub fn prepare(req: &Request, vars: &VarContext) -> PreparedRequest {
    let mut unresolved = BTreeSet::new();
    let mut dynamic = false;
    let mut r = |s: &str| {
        let res = vars.resolve(s);
        unresolved.extend(res.unresolved);
        dynamic |= res.dynamic;
        res.text
    };

    let mut url = normalize_url(&r(&req.url));
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.trim().is_empty())
        .map(|h| (r(h.key.trim()), r(&h.value)))
        .collect();

    // Authorization. An explicit header of the same name wins.
    let auth = &req.auth;
    match auth.kind {
        AuthKind::None => {}
        AuthKind::Basic => {
            let creds = format!("{}:{}", r(&auth.basic_username), r(&auth.basic_password));
            if !has_header(&headers, "authorization") {
                let enc = base64::engine::general_purpose::STANDARD.encode(creds);
                headers.push(("Authorization".into(), format!("Basic {enc}")));
            }
        }
        AuthKind::Bearer => {
            let token = r(&auth.bearer_token);
            if !has_header(&headers, "authorization") {
                headers.push(("Authorization".into(), format!("Bearer {token}")));
            }
        }
        AuthKind::ApiKey => {
            let name = r(&auth.api_key_name);
            let value = r(&auth.api_key_value);
            if !name.trim().is_empty() {
                match auth.api_key_location {
                    ApiKeyLocation::Header => {
                        if !has_header(&headers, &name) {
                            headers.push((name, value));
                        }
                    }
                    ApiKeyLocation::Query => {
                        let pair: String = url::form_urlencoded::Serializer::new(String::new())
                            .append_pair(&name, &value)
                            .finish();
                        let (base, query, fragment) = crate::urlparams::split_url(&url);
                        let mut u = base.to_string();
                        u.push('?');
                        if let Some(q) = query.filter(|q| !q.is_empty()) {
                            u.push_str(q);
                            u.push('&');
                        }
                        u.push_str(&pair);
                        if let Some(f) = fragment {
                            u.push('#');
                            u.push_str(f);
                        }
                        url = u;
                    }
                }
            }
        }
    }

    let body = match req.body.mode {
        BodyMode::None => PreparedBody::None,
        BodyMode::Raw => {
            if !has_header(&headers, "content-type") {
                headers.push((
                    "Content-Type".into(),
                    req.body.raw_language.content_type().into(),
                ));
            }
            PreparedBody::Bytes(r(&req.body.raw).into_bytes())
        }
        BodyMode::UrlEncoded => {
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            for f in req
                .body
                .urlencoded
                .iter()
                .filter(|f| f.enabled && !f.is_blank())
            {
                ser.append_pair(&r(&f.key), &r(&f.value));
            }
            if !has_header(&headers, "content-type") {
                headers.push((
                    "Content-Type".into(),
                    "application/x-www-form-urlencoded".into(),
                ));
            }
            PreparedBody::Bytes(ser.finish().into_bytes())
        }
        BodyMode::FormData => PreparedBody::Multipart(
            req.body
                .form_data
                .iter()
                .filter(|f| f.enabled && !f.key.trim().is_empty())
                .map(|f| match f.kind {
                    FormFieldKind::Text => PreparedPart::Text {
                        name: r(&f.key),
                        value: r(&f.value),
                    },
                    FormFieldKind::File => PreparedPart::File {
                        name: r(&f.key),
                        path: r(&f.value),
                    },
                })
                .collect(),
        ),
    };

    if !has_header(&headers, "accept") {
        headers.push(("Accept".into(), "*/*".into()));
    }

    PreparedRequest {
        method: req.method,
        url,
        headers,
        body,
        unresolved: unresolved.into_iter().collect(),
        dynamic,
    }
}

/// Client-wide options.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineOptions {
    /// Total request timeout; `None` waits forever (cancel instead).
    pub timeout: Option<Duration>,
    pub follow_redirects: bool,
    pub max_redirects: usize,
    /// Verify TLS certificates.
    pub verify_tls: bool,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            timeout: None,
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
        }
    }
}

/// User-facing request settings (the Settings dialog), persisted as JSON
/// and turned into [`EngineOptions`] for single sends and load runs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RequestSettings {
    /// Verify TLS certificates (off accepts self-signed and expired ones).
    pub verify_ssl: bool,
    /// Request timeout in milliseconds; 0 waits until cancelled.
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    pub max_redirects: usize,
}

impl Default for RequestSettings {
    fn default() -> Self {
        let e = EngineOptions::default();
        Self {
            verify_ssl: e.verify_tls,
            timeout_ms: 0,
            follow_redirects: e.follow_redirects,
            max_redirects: e.max_redirects,
        }
    }
}

impl RequestSettings {
    pub fn engine_options(&self) -> EngineOptions {
        EngineOptions {
            timeout: (self.timeout_ms > 0).then(|| Duration::from_millis(self.timeout_ms)),
            follow_redirects: self.follow_redirects,
            max_redirects: self.max_redirects,
            verify_tls: self.verify_ssl,
        }
    }
}

/// A received response with timings.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub status_text: String,
    pub http_version: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Time until response headers were received.
    pub ttfb: Duration,
    /// Total time including the full body download.
    pub elapsed: Duration,
    /// Final URL after redirects.
    pub url: String,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn content_type(&self) -> Option<&str> {
        self.header("content-type")
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn body_size(&self) -> usize {
        self.body.len()
    }

    /// Approximate size of the status line and headers on the wire.
    pub fn headers_size(&self) -> usize {
        let status_line = self.http_version.len() + self.status_text.len() + 7;
        status_line
            + self
                .headers
                .iter()
                .map(|(k, v)| k.len() + v.len() + 4)
                .sum::<usize>()
            + 2
    }

    pub fn total_size(&self) -> usize {
        self.body_size() + self.headers_size()
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.elapsed.as_secs_f64() * 1000.0
    }

    /// True if the content type says JSON or the body parses as JSON.
    pub fn looks_like_json(&self) -> bool {
        if self.content_type().is_some_and(|c| c.contains("json")) {
            return true;
        }
        let t = self.body_text();
        let t = t.trim_start();
        (t.starts_with('{') || t.starts_with('['))
            && serde_json::from_str::<serde_json::Value>(&self.body_text()).is_ok()
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Installs the process-wide rustls crypto provider (idempotent).
///
/// `ring` is used instead of `aws-lc-rs` because it builds for Windows and
/// macOS with only a C compiler (no CMake/NASM), which keeps release builds
/// simple. rustls marks it deprecated only for lacking post-quantum key
/// exchange.
#[allow(deprecated)]
pub fn ensure_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}

/// Shared HTTP client. Cheap to clone (the connection pool is shared).
#[derive(Clone, Debug)]
pub struct HttpEngine {
    client: reqwest::Client,
}

impl HttpEngine {
    pub fn new(opts: &EngineOptions) -> Result<Self, HttpError> {
        ensure_crypto_provider();
        let redirect = if opts.follow_redirects {
            reqwest::redirect::Policy::limited(opts.max_redirects)
        } else {
            reqwest::redirect::Policy::none()
        };
        let mut b = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .redirect(redirect)
            .tls_danger_accept_invalid_certs(!opts.verify_tls);
        if let Some(t) = opts.timeout {
            b = b.timeout(t);
        }
        let client = b.build().map_err(|e| HttpError::Other(e.to_string()))?;
        Ok(Self { client })
    }

    /// Sends a prepared request and downloads the whole body.
    pub async fn execute(&self, req: &PreparedRequest) -> Result<Response, HttpError> {
        let url = url::Url::parse(&req.url)
            .map_err(|e| HttpError::InvalidUrl(format!("{} ({e})", req.url)))?;
        if url.host_str().is_none_or(str::is_empty) {
            return Err(HttpError::InvalidUrl(req.url.clone()));
        }
        let method = reqwest::Method::from_bytes(req.method.as_str().as_bytes())
            .map_err(|e| HttpError::Other(e.to_string()))?;
        let mut header_map = reqwest::header::HeaderMap::new();
        for (k, v) in &req.headers {
            let name = reqwest::header::HeaderName::from_bytes(k.as_bytes())
                .map_err(|_| HttpError::InvalidHeader(format!("name '{k}'")))?;
            let value = reqwest::header::HeaderValue::from_str(v)
                .map_err(|_| HttpError::InvalidHeader(format!("value of '{k}'")))?;
            header_map.append(name, value);
        }
        let mut builder = self.client.request(method, url);
        match &req.body {
            PreparedBody::None => {}
            PreparedBody::Bytes(b) => builder = builder.body(b.clone()),
            PreparedBody::Multipart(parts) => {
                let mut form = reqwest::multipart::Form::new();
                for p in parts {
                    form = match p {
                        PreparedPart::Text { name, value } => {
                            form.text(name.clone(), value.clone())
                        }
                        PreparedPart::File { name, path } => {
                            let part = reqwest::multipart::Part::file(path).await.map_err(|e| {
                                HttpError::File {
                                    path: path.clone(),
                                    reason: e.to_string(),
                                }
                            })?;
                            form.part(name.clone(), part)
                        }
                    };
                }
                // Let reqwest set the multipart boundary.
                header_map.remove(reqwest::header::CONTENT_TYPE);
                builder = builder.multipart(form);
            }
        }
        builder = builder.headers(header_map);

        let start = Instant::now();
        let resp = builder.send().await.map_err(map_err)?;
        let ttfb = start.elapsed();
        let status = resp.status();
        let http_version = format!("{:?}", resp.version());
        let final_url = resp.url().to_string();
        let headers = resp
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_string(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect();
        let body = resp.bytes().await.map_err(map_err)?.to_vec();
        let elapsed = start.elapsed();
        Ok(Response {
            status: status.as_u16(),
            status_text: status.canonical_reason().unwrap_or("").to_string(),
            http_version,
            headers,
            body,
            ttfb,
            elapsed,
            url: final_url,
        })
    }

    /// Prepares and sends in one go.
    pub async fn send(&self, req: &Request, vars: &VarContext) -> Result<Response, HttpError> {
        self.execute(&prepare(req, vars)).await
    }
}

fn map_err(e: reqwest::Error) -> HttpError {
    if e.is_timeout() {
        HttpError::Timeout
    } else if e.is_connect() {
        HttpError::Connect(error_chain(&e))
    } else {
        HttpError::Other(error_chain(&e))
    }
}

fn error_chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(inner) = src {
        let msg = inner.to_string();
        if !s.contains(&msg) {
            s.push_str(": ");
            s.push_str(&msg);
        }
        src = inner.source();
    }
    s
}

/// Human readable byte size ("512 B", "1.5 KB").
pub fn format_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{:.2} MB", b / (KB * KB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    fn vars() -> VarContext {
        VarContext::new().with_scope(&[
            KeyValue::new("base", "http://localhost:1"),
            KeyValue::new("user", "alice"),
            KeyValue::new("tok", "s3cr3t"),
        ])
    }

    #[test]
    fn prepare_resolves_and_applies_basic_auth() {
        let mut r = Request::new(Method::Get, "{{base}}/a?u={{user}}");
        r.headers.push(KeyValue::new("X-User", "{{user}}"));
        r.headers.push(KeyValue::new("X-Off", "1").disabled());
        r.auth = Auth::basic("{{user}}", "pw");
        let p = prepare(&r, &vars());
        assert_eq!(p.url, "http://localhost:1/a?u=alice");
        assert_eq!(p.header("x-user"), Some("alice"));
        assert_eq!(p.header("x-off"), None);
        assert_eq!(p.header("authorization"), Some("Basic YWxpY2U6cHc="));
        assert!(p.unresolved.is_empty());
    }

    #[test]
    fn prepare_api_key_query_and_bearer() {
        let mut r = Request::new(Method::Get, "example.com/x?a=1#f");
        r.auth = Auth::api_key("api key", "{{tok}}", ApiKeyLocation::Query);
        let p = prepare(&r, &vars());
        assert_eq!(p.url, "http://example.com/x?a=1&api+key=s3cr3t#f");

        r.auth = Auth::bearer("{{tok}}");
        assert_eq!(
            prepare(&r, &vars()).header("Authorization"),
            Some("Bearer s3cr3t")
        );
    }

    #[test]
    fn prepare_bodies_and_reports_unresolved() {
        let mut r = Request::new(Method::Post, "{{base}}/p");
        r.body = Body::raw(RawLanguage::Json, "{\"t\":\"{{nope}}\"}");
        let p = prepare(&r, &vars());
        assert_eq!(p.header("content-type"), Some("application/json"));
        assert_eq!(p.unresolved, vec!["nope".to_string()]);

        r.body = Body::urlencoded(vec![KeyValue::new("a b", "{{user}}&x")]);
        let p = prepare(&r, &vars());
        assert_eq!(p.body, PreparedBody::Bytes(b"a+b=alice%26x".to_vec()));
    }

    #[test]
    fn size_formatting() {
        assert_eq!(format_size(12), "12 B");
        assert_eq!(format_size(2048), "2.00 KB");
    }
}
