//! Request execution against a local test HTTP server.

use rustman_core::test_server::TestServer;
use rustman_core::*;
use serde_json::Value;
use std::time::Duration;

fn engine() -> HttpEngine {
    HttpEngine::new(&EngineOptions::default()).expect("engine")
}

fn echo(resp: &Response) -> Value {
    serde_json::from_slice(&resp.body).expect("echo json")
}

#[tokio::test]
async fn executes_get_with_resolved_variables_params_headers_and_auth() {
    let server = TestServer::start().await.unwrap();
    let vars = VarContext::new().with_scope(&[
        KeyValue::new("base", server.url("")),
        KeyValue::new("q", "rust"),
        KeyValue::new("token", "abc123"),
    ]);
    let mut req = Request::new(Method::Get, "{{base}}/echo?search={{q}}");
    req.headers.push(KeyValue::new("X-Custom", "{{q}}-header"));
    req.headers
        .push(KeyValue::new("X-Disabled", "1").disabled());
    req.auth = Auth::bearer("{{token}}");

    let resp = engine().send(&req, &vars).await.expect("response");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.status_text, "OK");
    assert_eq!(resp.header("x-test-server"), Some("rustman"));
    assert!(resp.looks_like_json());
    assert!(resp.elapsed >= resp.ttfb);
    assert!(resp.total_size() > resp.body_size());

    let e = echo(&resp);
    assert_eq!(e["method"], "GET");
    assert_eq!(e["path"], "/echo?search=rust");
    assert_eq!(e["headers"]["x-custom"], "rust-header");
    assert_eq!(e["headers"]["authorization"], "Bearer abc123");
    assert_eq!(e["headers"]["user-agent"], http::USER_AGENT);
    assert!(e["headers"].get("x-disabled").is_none());
}

#[tokio::test]
async fn executes_post_bodies() {
    let server = TestServer::start().await.unwrap();
    let vars = VarContext::new().with_scope(&[KeyValue::new("name", "Ann")]);
    let eng = engine();

    let mut req = Request::new(Method::Post, server.url("/echo"));
    req.body = Body::raw(RawLanguage::Json, r#"{"name":"{{name}}"}"#);
    let e = echo(&eng.send(&req, &vars).await.unwrap());
    assert_eq!(e["body"], r#"{"name":"Ann"}"#);
    assert_eq!(e["headers"]["content-type"], "application/json");

    req.method = Method::Put;
    req.body = Body::urlencoded(vec![
        KeyValue::new("a", "1 2"),
        KeyValue::new("b", "{{name}}"),
    ]);
    let e = echo(&eng.send(&req, &vars).await.unwrap());
    assert_eq!(e["method"], "PUT");
    assert_eq!(e["body"], "a=1+2&b=Ann");
    assert_eq!(
        e["headers"]["content-type"],
        "application/x-www-form-urlencoded"
    );

    let file = std::env::temp_dir().join(format!("rustman-upload-{}.txt", new_id()));
    std::fs::write(&file, "file-contents-xyz").unwrap();
    req.method = Method::Patch;
    req.body = Body::form_data(vec![
        FormField::text("title", "{{name}}"),
        FormField::file("upload", file.to_string_lossy()),
    ]);
    let e = echo(&eng.send(&req, &vars).await.unwrap());
    let body = e["body"].as_str().unwrap();
    assert!(
        e["headers"]["content-type"]
            .as_str()
            .unwrap()
            .starts_with("multipart/form-data; boundary=")
    );
    assert!(body.contains("name=\"title\""));
    assert!(body.contains("Ann"));
    assert!(body.contains("name=\"upload\""));
    assert!(body.contains("file-contents-xyz"));
    let _ = std::fs::remove_file(file);
}

#[tokio::test]
async fn reports_status_redirects_and_head() {
    let server = TestServer::start().await.unwrap();
    let vars = VarContext::new();
    let eng = engine();

    let resp = eng
        .send(
            &Request::new(Method::Delete, server.url("/status/418")),
            &vars,
        )
        .await
        .unwrap();
    assert_eq!(resp.status, 418);
    assert_eq!(resp.status_text, "I'm a teapot");

    let resp = eng
        .send(&Request::new(Method::Get, server.url("/redirect")), &vars)
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    assert!(resp.url.ends_with("/echo/redirected"));

    let no_follow = HttpEngine::new(&EngineOptions {
        follow_redirects: false,
        ..Default::default()
    })
    .unwrap();
    let resp = no_follow
        .send(&Request::new(Method::Get, server.url("/redirect")), &vars)
        .await
        .unwrap();
    assert_eq!(resp.status, 302);

    let resp = eng
        .send(&Request::new(Method::Head, server.url("/echo")), &vars)
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    assert!(resp.body.is_empty());

    let resp = eng
        .send(
            &Request::new(Method::Options, server.url("/nothing")),
            &vars,
        )
        .await
        .unwrap();
    assert_eq!(resp.status, 404);
}

#[tokio::test]
async fn api_key_in_query_and_header() {
    let server = TestServer::start().await.unwrap();
    let mut req = Request::new(Method::Get, server.url("/echo?x=1"));
    req.auth = Auth::api_key("key", "v", ApiKeyLocation::Query);
    let e = echo(&engine().send(&req, &VarContext::new()).await.unwrap());
    assert_eq!(e["path"], "/echo?x=1&key=v");

    req.auth = Auth::api_key("X-Key", "v", ApiKeyLocation::Header);
    let e = echo(&engine().send(&req, &VarContext::new()).await.unwrap());
    assert_eq!(e["headers"]["x-key"], "v");
}

#[tokio::test]
async fn timeout_cancel_and_errors() {
    let server = TestServer::start().await.unwrap();
    let vars = VarContext::new();

    let quick = HttpEngine::new(&EngineOptions {
        timeout: Some(Duration::from_millis(200)),
        ..Default::default()
    })
    .unwrap();
    let err = quick
        .send(&Request::new(Method::Get, server.url("/slow")), &vars)
        .await
        .unwrap_err();
    assert_eq!(err, HttpError::Timeout);

    // Cancelling = aborting the task that runs the request.
    let eng = engine();
    let url = server.url("/slow");
    let task = tokio::spawn(async move {
        eng.send(&Request::new(Method::Get, url), &VarContext::new())
            .await
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());

    let err = engine()
        .send(&Request::new(Method::Get, "http://"), &vars)
        .await
        .unwrap_err();
    assert!(matches!(err, HttpError::InvalidUrl(_)));

    let mut bad = Request::new(Method::Get, server.url("/echo"));
    bad.headers.push(KeyValue::new("Bad Header", "x"));
    let err = engine().send(&bad, &vars).await.unwrap_err();
    assert!(matches!(err, HttpError::InvalidHeader(_)));

    // Nothing listens on port 1.
    let err = engine()
        .send(&Request::new(Method::Get, "http://127.0.0.1:1/"), &vars)
        .await
        .unwrap_err();
    assert!(matches!(err, HttpError::Connect(_)));

    let mut missing = Request::new(Method::Post, server.url("/echo"));
    missing.body = Body::form_data(vec![FormField::file("f", "/definitely/not/here.bin")]);
    let err = engine().send(&missing, &vars).await.unwrap_err();
    assert!(matches!(err, HttpError::File { .. }));
}

mod common;

#[tokio::test]
async fn request_settings_apply_timeout_redirects_and_ssl() {
    let server = TestServer::start().await.unwrap();
    let vars = VarContext::new();
    let with = |s: RequestSettings| HttpEngine::new(&s.engine_options()).unwrap();
    let get = |path: &str| Request::new(Method::Get, server.url(path));

    // Older settings files without the section load as the defaults.
    let defaults: RequestSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(defaults, RequestSettings::default());
    assert!(defaults.verify_ssl && defaults.follow_redirects && defaults.timeout_ms == 0);
    assert_eq!(defaults.engine_options(), EngineOptions::default());

    // Timeout.
    let quick = with(RequestSettings {
        timeout_ms: 150,
        ..Default::default()
    });
    assert_eq!(
        quick.send(&get("/slow"), &vars).await.unwrap_err(),
        HttpError::Timeout
    );
    let resp = with(RequestSettings {
        timeout_ms: 2_000,
        ..Default::default()
    })
    .send(&get("/delay/50"), &vars)
    .await
    .unwrap();
    assert_eq!(resp.status, 200);

    // Redirects: off returns the 302, a limit of 0 refuses to follow, on follows.
    let off = with(RequestSettings {
        follow_redirects: false,
        ..Default::default()
    });
    assert_eq!(
        off.send(&get("/redirect"), &vars).await.unwrap().status,
        302
    );
    let none = with(RequestSettings {
        max_redirects: 0,
        ..Default::default()
    });
    assert!(none.send(&get("/redirect"), &vars).await.is_err());
    let on = with(RequestSettings::default());
    let resp = on.send(&get("/redirect"), &vars).await.unwrap();
    assert_eq!(
        (resp.status, resp.url.ends_with("/echo/redirected")),
        (200, true)
    );

    // SSL verification against a self-signed certificate.
    let tls = common::TlsServer::start();
    let https = Request::new(Method::Get, tls.url());
    let err = on.send(&https, &vars).await.unwrap_err();
    assert!(
        matches!(err, HttpError::Connect(_) | HttpError::Other(_)),
        "{err:?}"
    );
    let insecure = with(RequestSettings {
        verify_ssl: false,
        ..Default::default()
    });
    let resp = insecure.send(&https, &vars).await.unwrap();
    assert_eq!((resp.status, resp.body_text().as_str()), (200, "secure"));
}

#[tokio::test]
async fn dynamic_variables_are_fresh_per_send() {
    let server = TestServer::start().await.unwrap();
    let vars = VarContext::new().with_scope(&[KeyValue::new("id", "{{$guid}}")]);
    let mut req = Request::new(Method::Post, server.url("/echo?id={{id}}&n={{$randomInt}}"));
    req.headers.push(KeyValue::new("X-Ts", "{{$timestamp}}"));
    req.body = Body::raw(
        RawLanguage::Json,
        "{\"email\":\"{{$randomEmail}}\",\"at\":\"{{$isoTimestamp}}\",\"u\":\"{{$randomUUID}}\"}",
    );
    let prepared = prepare(&req, &vars);
    assert!(prepared.dynamic && prepared.unresolved.is_empty());
    assert!(!prepare(&Request::new(Method::Get, server.url("/echo")), &vars).dynamic);

    let eng = engine();
    let a = echo(&eng.send(&req, &vars).await.unwrap());
    let b = echo(&eng.send(&req, &vars).await.unwrap());
    assert_ne!(a["path"], b["path"], "a new {{$guid}} per send");
    assert!(
        a["headers"]["x-ts"]
            .as_str()
            .unwrap()
            .parse::<i64>()
            .is_ok()
    );
    let body: Value = serde_json::from_str(a["body"].as_str().unwrap()).unwrap();
    assert!(body["email"].as_str().unwrap().contains('@'));
    assert!(!a["body"].as_str().unwrap().contains("{{"));
    assert_ne!(a["body"], b["body"]);
}
