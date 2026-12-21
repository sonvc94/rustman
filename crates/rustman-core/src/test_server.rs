//! A tiny HTTP/1.1 echo server for tests (no external dependencies).
//!
//! Routes:
//! * `/echo...` – 200 with JSON `{method, path, headers, body}`
//! * `/status/<code>` – empty response with that status
//! * `/slow` – waits 5 s before answering
//! * `/delay/<ms>` – waits `ms` milliseconds, then 200 with body `ok`
//! * `/redirect` – 302 to `/echo`
//! * anything else – 404

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Handle to a running server; it stops when the runtime shuts down or the
/// handle is dropped.
pub struct TestServer {
    pub addr: SocketAddr,
    task: tokio::task::JoinHandle<()>,
    seen: Arc<Mutex<Vec<String>>>,
}

impl TestServer {
    /// Binds to `127.0.0.1` on a free port and starts serving.
    pub async fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let log = log.clone();
                tokio::spawn(async move {
                    let _ = handle(stream, log).await;
                });
            }
        });
        Ok(Self { addr, task, seen })
    }

    /// Request targets (path and query) received so far, in arrival order.
    pub fn seen_paths(&self) -> Vec<String> {
        self.seen.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct RawRequest {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

async fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<RawRequest>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            break i;
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let path = first.next().unwrap_or("/").to_string();
    let mut headers = BTreeMap::new();
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            headers
                .entry(k.trim().to_ascii_lowercase())
                .and_modify(|e: &mut String| {
                    e.push_str(", ");
                    e.push_str(v.trim());
                })
                .or_insert_with(|| v.trim().to_string());
        }
    }
    let mut rest = buf[header_end + 4..].to_vec();
    let body = if let Some(len) = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        while rest.len() < len {
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                break;
            }
            rest.extend_from_slice(&chunk[..n]);
        }
        rest.truncate(len);
        rest
    } else if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.contains("chunked"))
    {
        loop {
            if let Some(decoded) = decode_chunked(&rest) {
                break decoded;
            }
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                break Vec::new();
            }
            rest.extend_from_slice(&chunk[..n]);
        }
    } else {
        Vec::new()
    };
    Ok(Some(RawRequest {
        method,
        path,
        headers,
        body,
    }))
}

/// Returns the decoded body once the terminating chunk has arrived.
fn decode_chunked(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut pos = 0;
    loop {
        let line_end = find(&data[pos..], b"\r\n")? + pos;
        let size_str = String::from_utf8_lossy(&data[pos..line_end]);
        let size = usize::from_str_radix(size_str.split(';').next()?.trim(), 16).ok()?;
        pos = line_end + 2;
        if size == 0 {
            return Some(out);
        }
        if data.len() < pos + size + 2 {
            return None;
        }
        out.extend_from_slice(&data[pos..pos + size]);
        pos += size + 2;
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

async fn handle(mut stream: TcpStream, log: Arc<Mutex<Vec<String>>>) -> std::io::Result<()> {
    let Some(req) = read_request(&mut stream).await? else {
        return Ok(());
    };
    if let Ok(mut g) = log.lock() {
        g.push(req.path.clone());
    }
    let (status, reason, ctype, body, extra): (u16, &str, &str, Vec<u8>, String) =
        if req.path.starts_with("/echo") {
            let v = serde_json::json!({
                "method": req.method,
                "path": req.path,
                "headers": req.headers,
                "body": String::from_utf8_lossy(&req.body),
            });
            (
                200,
                "OK",
                "application/json",
                v.to_string().into_bytes(),
                String::new(),
            )
        } else if let Some(code) = req.path.strip_prefix("/status/") {
            let code: u16 = code.parse().unwrap_or(500);
            (code, "Status", "text/plain", Vec::new(), String::new())
        } else if let Some(ms) = req.path.strip_prefix("/delay/") {
            let ms: u64 = ms.parse().unwrap_or(0);
            tokio::time::sleep(Duration::from_millis(ms)).await;
            (200, "OK", "text/plain", b"ok".to_vec(), String::new())
        } else if req.path == "/slow" {
            tokio::time::sleep(Duration::from_secs(5)).await;
            (200, "OK", "text/plain", b"slow".to_vec(), String::new())
        } else if req.path == "/redirect" {
            (
                302,
                "Found",
                "text/plain",
                Vec::new(),
                "Location: /echo/redirected\r\n".into(),
            )
        } else {
            (
                404,
                "Not Found",
                "text/plain",
                b"not found".to_vec(),
                String::new(),
            )
        };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nX-Test-Server: rustman\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    if req.method != "HEAD" {
        stream.write_all(&body).await?;
    }
    stream.shutdown().await
}
