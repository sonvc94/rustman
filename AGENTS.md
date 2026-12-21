# AGENTS.md: working on Rustman

Rustman is a desktop API client in Rust, built with eframe/egui and reqwest + tokio over rustls. It targets macOS and Windows.

## Layout

The repo is a Cargo workspace with two crates.

`crates/rustman-core/` is a library with no UI. It is reusable, for example by a load-testing runner.

| File | Contents |
| --- | --- |
| `model.rs` | `Request`, `Auth`, `Body`, `Collection` (folder tree `Item`), `Environment`, `HistoryEntry` |
| `vars.rs` | `VarContext`: `{{var}}` resolution with scopes, nesting and unresolved reporting; unknown `{{$name}}` falls through to `dynamic.rs` |
| `dynamic.rs` | Postman dynamic variables (`$guid`, `$timestamp`, `$isoTimestamp`, `$randomInt`, `$randomUUID`, `$randomEmail`), generated fresh on every resolve |
| `urlparams.rs` | URL query ⇄ Params table sync |
| `http.rs` | `prepare(&Request, &VarContext) -> PreparedRequest` (pure; `.dynamic` says it used `{{$…}}`), `HttpEngine::execute` (async, cancel by dropping or aborting the task) and `RequestSettings` (SSL verify, timeout, redirects → `EngineOptions`) |
| `postman.rs` | Postman Collection v2.1 import/export, plus Postman environment / globals files (`import_environment`, `export_environment`, `export_globals`) |
| `curl.rs` | cURL command parser |
| `storage.rs` | `Store` (atomic JSON files in the app-data dir, `RUSTMAN_DATA_DIR` override) and `Workspace` |
| `test_server.rs` | tiny in-process HTTP server used by the tests (`/echo`, `/status/N`, `/delay/<ms>`, `/slow`, `/redirect`) |
| `load/config.rs` | `LoadProfile` (constant VUs, iterations, ramping stages), `Check`, `Threshold`, `Scenario`, `LoadOptions`, with string parsers shared by the CLI |
| `load/runner.rs` | `run(LoadTest, RunControl)`: a controller task scales VU tasks to the profile, and each VU loops `prepare` + `HttpEngine::execute` over the scenario. `RunControl` is the shared handle for stop, live `snapshot()` and `active_vus()`. |
| `load/metrics.rs` | HDR histograms (total and TTFB per request, iterations) plus one-second `TimePoint` buckets for the charts |
| `load/summary.rs` | `LoadSummary` (serde, saved as history), threshold evaluation, the k6-style text summary and `fmt_*` helpers |
| `load/report.rs` | self-contained HTML report with SVG charts |
| `load/cli.rs` | `rustman run <collection.json> …` argument parsing and output (exit 0 / 99 thresholds failed / 1 error) |
| `bin/rustman-cli.rs` | console binary that calls `load::cli` |
| `tests/http_engine.rs` | end-to-end request execution tests, including settings (timeout, redirects, SSL off against `tests/common` `TlsServer` with the self-signed cert in `tests/fixtures/`) |
| `tests/load_runner.rs` | runner counts, percentiles, ramping, stop, timeouts and CLI exit codes against `TestServer` |

`src/` holds the `rustman` desktop binary.

| File | Contents |
| --- | --- |
| `main.rs` | window setup and procedurally drawn app icon; `rustman run …` goes to the headless load CLI before any window opens (on Windows it attaches to the parent console) |
| `perf.rs` | Performance tab state (`PerfConfig` ⇄ `LoadOptions`, `PerfTab`, `ActiveRun`), plus start, stop, poll and export of load runs on the separate `load_runtime` |
| `app.rs` | `RustmanApp` state. UI code pushes `Action`s while drawing, and `apply()` runs them after the frame. Sends run on a tokio runtime, and results come back over an mpsc channel. Keyboard shortcuts are in `shortcuts()`. Environment edits are written 800 ms after the last change (`flush`), and always on exit. Its unit tests build the app on a headless `egui::Context` with `RustmanApp::with_store`. |
| `tabs.rs` | open tabs, dirty tracking, `session.json` |
| `theme.rs` | `Settings` (theme, accent, palettes, zoom, `request: RequestSettings`), egui visuals, method/status colours |
| `automation.rs` | `RUSTMAN_AUTOMATION` scripted steps plus in-app screenshots (for verification); every `rfd` dialog goes through its `save_file` / `pick_file` so `dialog=<path>` can answer it |
| `ui/` | `perf.rs` (performance config editor, live cards and charts, summary tables), `mod.rs` (layout, tab bar, toasts), `sidebar.rs` (including the Performance runs list), `request.rs`, `response.rs`, `environment.rs`, `dialogs.rs`, `widgets.rs` (var-highlighting fields, key/value tables), `highlight.rs` (JSON colouring) |

## Commands

```sh
cargo build --release && cargo test
cargo clippy --all-targets -- -D warnings
scripts/check-windows.sh          # cargo check --target x86_64-pc-windows-gnu from macOS (clang as CC for ring)
cargo run --release
./target/release/rustman run <collection.json> --vus 10 --duration 10s --threshold 'p95<500'   # headless load test
```

## Verifying the UI without OS screen capture

Run the app with a throwaway data dir and an automation script. It writes screenshots through egui itself, so no Screen Recording permission is needed:

```sh
RUSTMAN_DATA_DIR=/tmp/rm-data \
RUSTMAN_AUTOMATION="wait=1200;screenshot=/tmp/a.png;send;wait=500;screenshot=/tmp/b.png;theme=light;screenshot=/tmp/c.png;quit" \
  ./target/release/rustman
```

The steps are documented at the top of `src/automation.rs`. For the Performance view use `perf` / `perf=<collection>`, `perf-run`, `perf-wait` (waits until the run ends), `perf-stop` and `perf-view=overview|requests|checks`. Seeding `session.json` with a `{"kind": "Performance", "config": {...}}` tab sets the profile. Seed the data dir with `collections.json`, `environments.json` and `session.json` to get a specific screen.

Real input steps drive widgets like a user: `size=1100x750`, `click=x,y`, `right-click=x,y`, `scroll=x,y,dy`, `key=cmd+w`, `type=text`, and `dialog=/tmp/out.json` (answers the next file dialog without showing it). Coordinates are points; on this Mac screenshots are 1×, so pixel = point.

## Traps

- In egui 0.38, panels shrink to their content. Call `ui.set_min_height(ui.available_height())` inside resizable panels, or the stored size collapses.
- The default fonts lack some symbols (`🗀`, `✕` render as tofu). Check new glyphs in a screenshot.
- The rustls crypto provider is `ring`, not aws-lc, so that cross-checks do not need cmake or NASM. `http::ensure_crypto_provider()` must run before the first client is built; `HttpEngine::new` calls it.
- Sandboxed shells may block connections to other local processes. The core tests use the in-process `TestServer` for that reason.
- Load runs use their own multi-threaded tokio runtime (`load_runtime` in `app.rs`), not the UI's send runtime, so a heavy run does not starve single sends. The UI only polls `RunControl::snapshot()` about every 250 ms.
- A sandboxed shell cannot reach a local server process, and the GUI, CLI and server must all run outside the sandbox. On this Mac, `python3 -m http.server` accepted no connections even unsandboxed. A small Rust copy of `TestServer` works as a load target.
- egui `Grid` has a default minimum column width (about 40 pt), so a computed column layout overflows its card. Tables in `ui/perf.rs` use `.min_col_width(0.0)` plus `fit_columns`.
- A widget asking for `ui.available_width()` plus a sibling in a `horizontal` makes a side panel grow every frame. Leave the sibling's exact width.
- `cargo fmt` is not applied in this repo (main is not fmt-clean), so do not run it over whole files.
- The release GUI is a `windows_subsystem = "windows"` binary, so `rustman run` calls `AttachConsole` to print. `rustman-cli` is the plain console alternative.
