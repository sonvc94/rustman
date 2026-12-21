# AGENTS.md: working on Rustman

Rustman is a desktop API client in Rust, built with eframe/egui and reqwest + tokio over rustls. It targets macOS and Windows.

## Layout

The repo is a Cargo workspace with two crates.

`crates/rustman-core/` is a library with no UI. It is reusable, for example by a load-testing runner.

| File | Contents |
| --- | --- |
| `model.rs` | `Request`, `Auth`, `Body`, `Collection` (folder tree `Item`), `Environment`, `HistoryEntry` |
| `vars.rs` | `VarContext`: `{{var}}` resolution with scopes, nesting and unresolved reporting |
| `urlparams.rs` | URL query ⇄ Params table sync |
| `http.rs` | `prepare(&Request, &VarContext) -> PreparedRequest` (pure) and `HttpEngine::execute` (async, cancel by dropping or aborting the task) |
| `postman.rs` | Postman Collection v2.1 import/export |
| `curl.rs` | cURL command parser |
| `storage.rs` | `Store` (atomic JSON files in the app-data dir, `RUSTMAN_DATA_DIR` override) and `Workspace` |
| `test_server.rs` | tiny in-process HTTP server used by the tests (`/echo`, `/status/N`, `/slow`, `/redirect`) |
| `tests/http_engine.rs` | end-to-end request execution tests |

`src/` holds the `rustman` desktop binary.

| File | Contents |
| --- | --- |
| `main.rs` | window setup and procedurally drawn app icon |
| `app.rs` | `RustmanApp` state. UI code pushes `Action`s while drawing, and `apply()` runs them after the frame. Sends run on a tokio runtime, and results come back over an mpsc channel. |
| `tabs.rs` | open tabs, dirty tracking, `session.json` |
| `theme.rs` | `Settings` (theme, accent, palettes, zoom), egui visuals, method/status colours |
| `automation.rs` | `RUSTMAN_AUTOMATION` scripted steps plus in-app screenshots (for verification) |
| `ui/` | `mod.rs` (layout, tab bar, toasts), `sidebar.rs`, `request.rs`, `response.rs`, `environment.rs`, `dialogs.rs`, `widgets.rs` (var-highlighting fields, key/value tables), `highlight.rs` (JSON colouring) |

## Commands

```sh
cargo build --release && cargo test
cargo clippy --all-targets -- -D warnings
scripts/check-windows.sh          # cargo check --target x86_64-pc-windows-gnu from macOS (clang as CC for ring)
cargo run --release
```

## Verifying the UI without OS screen capture

Run the app with a throwaway data dir and an automation script. It writes screenshots through egui itself, so no Screen Recording permission is needed:

```sh
RUSTMAN_DATA_DIR=/tmp/rm-data \
RUSTMAN_AUTOMATION="wait=1200;screenshot=/tmp/a.png;send;wait=500;screenshot=/tmp/b.png;theme=light;screenshot=/tmp/c.png;quit" \
  ./target/release/rustman
```

The steps are documented at the top of `src/automation.rs`. Seed the data dir with `collections.json`, `environments.json` and `session.json` to get a specific screen.

## Traps

- In egui 0.38, panels shrink to their content. Call `ui.set_min_height(ui.available_height())` inside resizable panels, or the stored size collapses.
- The default fonts lack some symbols (`🗀`, `✕` render as tofu). Check new glyphs in a screenshot.
- The rustls crypto provider is `ring`, not aws-lc, so that cross-checks do not need cmake or NASM. `http::ensure_crypto_provider()` must run before the first client is built; `HttpEngine::new` calls it.
- Sandboxed shells may block connections to other local processes. The core tests use the in-process `TestServer` for that reason.
