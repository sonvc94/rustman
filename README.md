# Rustman

Rustman is a local-first desktop API client written in Rust. It runs natively on macOS and Windows, with no account, no login and no cloud.

- **Requests:** GET, POST, PUT, PATCH, DELETE, HEAD and OPTIONS.
  - The URL bar stays in sync with the Params table.
  - Headers have per-row enable checkboxes.
  - Body can be none, raw (JSON / Text / XML), x-www-form-urlencoded, or form-data with text and file fields.
  - Authorization can be No Auth, Basic, Bearer Token, or API Key (sent as a header or a query param).
- **Responses:**
  - Requests are sent in the background and can be cancelled.
  - The status line shows code, text, time and size.
  - The body has a Pretty view (formatted, syntax-coloured JSON) and a Raw view, and can be copied to the clipboard.
  - Response headers have their own view.
- **Workspace:**
  - Multiple tabs, each with an unsaved-changes marker.
  - Collections with nested folders: create, rename, duplicate, delete, save and open.
  - Environments plus a Globals scope, with `{{variables}}` resolved in the URL, params, headers, body and auth.
  - Unresolved variables are shown in red and reported before sending.
  - History of sent requests.
- **Interop:**
  - Import and export Postman Collection v2.1 JSON (v2.0 import is also accepted).
  - Import a cURL command, either by pasting it into the URL bar or through Import.
- **Performance testing (k6-style):** see [Performance testing](#performance-testing).
- **Themes:**
  - Light and Dark themes.
  - Any accent colour.
  - Editable main colours (background, sidebar, inputs, borders, text).
  - UI scale.
  - Saved across restarts.

## Build and run

Requirements: a stable Rust toolchain (1.88 or newer; edition 2024 with let-chains). No OpenSSL or other system libraries are needed: TLS uses rustls.

```sh
cargo run --release              # build and start the app
cargo build --release            # binary at target/release/rustman(.exe)
cargo test                       # unit + integration tests
cargo clippy --all-targets -- -D warnings
```

On Windows, build natively with the MSVC toolchain (`cargo build --release`). From macOS you can type-check the Windows target with `scripts/check-windows.sh`.

## Shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl/Cmd + Enter, or Enter in the URL bar | Send (on a performance tab: Run) |
| Ctrl/Cmd + S | Save (asks where, the first time) |
| Ctrl/Cmd + T | New request tab |
| Ctrl/Cmd + W | Close tab |

## Where data is stored

Everything is plain JSON in the OS app-data directory:

- macOS: `~/Library/Application Support/dev.Rustman.Rustman/`
- Windows: `%APPDATA%\Rustman\Rustman\data\`

| File | Contents |
| --- | --- |
| `collections.json` | collections |
| `environments.json` | environments, globals and the active environment |
| `history.json` | last 500 sent requests |
| `settings.json` | theme and colours |
| `session.json` | open tabs |
| `load_runs.json` | last 50 performance test results |

Set `RUSTMAN_DATA_DIR=/some/dir` to use another directory, for example a portable install or a test profile.

## Variables

Variables are resolved in this order, and the first match wins:

1. Active environment
2. The request's collection variables
3. Globals

Values can reference other variables (`{{baseUrl}}` = `https://{{host}}/v1`).

## Performance testing

Rustman can load-test a saved request, a folder or a whole collection, in the spirit of [k6](https://k6.io). Open it with **Run performance test** on a collection, folder or request (right-click in the sidebar), with **New → Performance test**, or from the **Performance** section of the sidebar.

- **Scenario:** each virtual user (VU) loops over the chosen requests in collection order. Variables resolve as for a normal send (active environment, collection, globals).
- **Load profile:**
  - **Fixed VUs:** N VUs for a duration.
  - **Fixed iterations:** N iterations shared by the VUs.
  - **Ramp up / down:** stages of (duration, target VUs), like k6 `stages`.
  - Optional think time between iterations and a per-request timeout.
- **Checks:** status equals, status in range, body contains, and response time below N ms. Each applies to every request or to one.
- **Thresholds:** pass/fail rules over the run, such as `p(95) < 500ms`, `error rate < 1%`, `requests/s > 50` or `checks > 99%`. Any failed threshold fails the run.
- **While running:** elapsed time and a progress bar, active VUs, requests, throughput, average and p95 response time, and error rate. Live charts show VUs, requests/s, response time p50/p95 and error rate, one per second. **Stop** ends the run early.
- **Summary:** totals, iterations, data sent and received, and requests/s. Latency min/avg/med/p90/p95/p99/max is shown for `http_req_duration`, `http_req_waiting` (TTFB) and `iteration_duration`. Also a per-request breakdown with status codes and errors, check pass rates, and threshold results.
- **History:** finished runs are kept locally (last 50) in the Performance sidebar. Each run can be exported as JSON or as a self-contained HTML report.

The engine (`rustman_core::load`) runs on its own multi-threaded tokio runtime, so the UI stays responsive. It records latencies in HDR histograms. Failed requests (transport errors, timeouts and HTTP 4xx/5xx) count toward the error rate.

### Command line

The same runner works headless, for CI or scripts. It prints a k6-like summary and exits `0` when every threshold passes, `99` when one fails (as k6 does) and `1` on errors:

```sh
rustman run api.postman_collection.json --vus 20 --duration 30s \
  --check status=200-299 --check 'duration<500' \
  --threshold 'p95<300' --threshold 'error_rate<1%' --threshold 'rps>100' \
  --out-json result.json --out-html report.html

rustman run api.json --item "Orders" --stage 10s:20 --stage 30s:20 --stage 10s:0 --env staging.json
rustman run api.json --iterations 1000 --vus 50 --var base=http://localhost:8080
```

`rustman run --help` lists every option. The collection file can be Postman v2.1 or a Rustman export. On Windows, `rustman.exe run …` attaches to the calling console. The console-only `rustman-cli` binary (`cargo build --release -p rustman-core`) offers the same command as `rustman-cli run …`.
