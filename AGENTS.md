# AGENTS.md: working on Rustman

Rustman is a desktop API client in Rust, built with eframe/egui and reqwest + tokio over rustls. It targets macOS, Windows and Linux (x86_64).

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
| `main.rs` | window setup and the window icon (`assets/icon/window.png`); `rustman run …` goes to the headless load CLI before any window opens (on Windows it attaches to the parent console) |
| `fonts.rs` | bundled fonts installed by `RustmanApp::with_store`: Phosphor icons (`fonts::icon::*`, crate `egui-phosphor`), Noto Vietnamese subsets after Ubuntu-Light / Hack, Hack as symbol fallback for proportional text; eframe's system fonts stay last, for user content only |
| `perf.rs` | Performance tab state (`PerfConfig` ⇄ `LoadOptions`, `PerfTab`, `ActiveRun`), plus start, stop, poll and export of load runs on the separate `load_runtime` |
| `app.rs` | `RustmanApp` state. UI code pushes `Action`s while drawing, and `apply()` runs them after the frame. Sends run on a tokio runtime, and results come back over an mpsc channel. Keyboard shortcuts are in `shortcuts()`. Environment edits are written 800 ms after the last change (`flush`), and always on exit. Its unit tests build the app on a headless `egui::Context` with `RustmanApp::with_store`. |
| `tabs.rs` | open tabs, dirty tracking, `session.json` |
| `theme.rs` | `Settings` (theme, accent, palettes, zoom, `request: RequestSettings`), egui visuals, method/status colours |
| `automation.rs` | `RUSTMAN_AUTOMATION` scripted steps plus in-app screenshots (for verification); every `rfd` dialog goes through its `save_file` / `pick_file` so `dialog=<path>` can answer it |
| `ui/` | `perf.rs` (performance config editor, live cards and charts, summary tables), `mod.rs` (layout, tab bar, toasts), `sidebar.rs` (including the Performance runs list), `request.rs`, `response.rs`, `environment.rs`, `dialogs.rs`, `widgets.rs` (var-highlighting fields, key/value tables), `highlight.rs` (JSON colouring) |

Release packaging lives outside `src/`:

| Path | Contents |
| --- | --- |
| `build.rs` | embeds `assets/windows/rustman.rc.in` (icon, version info, manifest) into `rustman.exe` on Windows targets via `embed-resource`; no-op elsewhere |
| `assets/icon/` | committed icon files (`rustman.icns`, `rustman.ico`, `rustman.png`, `window.png`, `hicolor/<size>.png` for Linux), regenerated by `scripts/make-icons.sh` from `scripts/make-icon.swift` |
| `assets/fonts/` | Noto Sans / Noto Sans Mono Vietnamese subsets (OFL) regenerated by `scripts/make-fonts.sh`, plus the Noto and Phosphor licence texts |
| `packaging/macos/Info.plist.in` | bundle metadata (`dev.rustman.app`, version filled in from Cargo.toml, `LSRequiresNativeExecution`). The macOS About panel is the system one and shows these values: version, and the author from `NSHumanReadableCopyright` |
| `packaging/windows/` | NSIS `installer.nsi` (per-user install) and the zip's `README.txt` |
| `packaging/linux/` | `Dockerfile` (Ubuntu 22.04 build image with the pinned AppImage runtime), `rustman.desktop`, `control.in` (.deb metadata; libraries loaded at run time are listed by hand) |
| `scripts/release*.sh` | `release.sh` = `release-macos.sh` (universal app, ad-hoc signed, DMG) + `release-windows.sh` (MinGW cross-build, zip, NSIS) + `release-linux.sh` (amd64 container, AppImage and .deb) + `SHA256SUMS.txt` in `dist/` |
| `LICENSE`, `THIRD_PARTY_NOTICES.txt` | MIT for Rustman; notices for every linked crate and embedded font, generated by `scripts/gen-notices.py` (`--check` runs in `release.sh`). Rerun it after any `Cargo.lock` or font change. Shipped in the DMG (beside the app and in `Contents/Resources`), the zip, the installer, and `usr/share/doc/rustman` of both Linux packages |
| `scripts/release-env.sh` | sourced by the three platform scripts: remaps build paths out of the binaries and fails the release if one is still embedded |
| `README.md`, `README.vi.md`, `docs/` | public front page (English, Vietnamese), its screenshots, and `docs/BENCHMARKS.md` with the raw runs behind the "Rustman vs Postman" table. Change numbers in all three together, from `scripts/bench-compare.py` |
| `RELEASE_NOTES.md` | notes shipped next to the artifacts (English and Vietnamese) |

## Commands

```sh
cargo build --release && cargo test
cargo clippy --all-targets -- -D warnings
scripts/check-windows.sh          # cargo check --target x86_64-pc-windows-gnu from macOS (clang as CC for ring)
cargo run --release
scripts/release.sh [--copy-to <dir>]   # dist/: macOS DMG, Windows zip + setup.exe, Linux AppImage + .deb, SHA256SUMS.txt (Docker must run)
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
- Never use emoji or dingbats (📁 ⚙ ✔ ⚠ ⌘ …) in UI strings: egui 0.38 bundles no emoji font, so they come from system fonts and draw as boxes where those are missing (wine, some Windows/macOS). Use `crate::fonts::icon::*` (Phosphor) and add the icon to the list in the `fonts` test, which checks coverage without any system font. Plain symbols that Hack has (→ ⋯ ▾ ● ·) are fine.
- The rustls crypto provider is `ring`, not aws-lc, so that cross-checks do not need cmake or NASM. `http::ensure_crypto_provider()` must run before the first client is built; `HttpEngine::new` calls it.
- Sandboxed shells may block connections to other local processes. The core tests use the in-process `TestServer` for that reason.
- Load runs use their own multi-threaded tokio runtime (`load_runtime` in `app.rs`), not the UI's send runtime, so a heavy run does not starve single sends. The UI only polls `RunControl::snapshot()` about every 250 ms.
- A sandboxed shell cannot reach a local server process, and the GUI, CLI and server must all run outside the sandbox. On this Mac, `python3 -m http.server` accepted no connections even unsandboxed. A small Rust copy of `TestServer` works as a load target.
- egui `Grid` has a default minimum column width (about 40 pt), so a computed column layout overflows its card. Tables in `ui/perf.rs` use `.min_col_width(0.0)` plus `fit_columns`.
- A widget asking for `ui.available_width()` plus a sibling in a `horizontal` makes a side panel grow every frame. Leave the sibling's exact width.
- Never run the installed Postman for a test, even with `--user-data-path`: it still logs into the real `~/Library/Application Support/Postman` through `os.homedir()` and updates itself in place. `scripts/bench-compare.py` shows how to isolate it (cloned app, `HOME` and `CFFIXED_USER_HOME` redirected, updater blocked).
- Never run `arch -x86_64` on the Rustman bundle (or its binary) on a Mac someone uses: it runs the Intel slice through Rosetta, and macOS then notifies the user that Rustman will lose support. `LSRequiresNativeExecution` in `Info.plist.in` stops this only for launches through LaunchServices (Finder, Dock, `open`), not for `arch`. Check the Intel slice with `lipo -archs`.
- Replace a DMG by renaming a new file over it, never by `cp` onto it: it may be mounted with an app running from it. `release.sh --copy-to` does this.
- The repo is `cargo fmt` clean; keep it that way (`cargo fmt --all -- --check` is a gate).
- The release GUI is a `windows_subsystem = "windows"` binary, so `rustman run` calls `AttachConsole` to print. `rustman-cli` is the plain console alternative.
- Windows release binaries are linked with Homebrew `mingw-w64` (`x86_64-w64-mingw32-gcc` as linker and CC for ring); `scripts/release-windows.sh` sets the env. They can be smoke-tested under wine: Homebrew's wine casks are disabled (Gatekeeper), but the upstream build `Gcenx/macOS_Wine_builds` (`wine-devel-*-macos-x64.tar.xz`) runs under Rosetta. The wine prefix needs a directory you own (not `/tmp` itself), and its `Desktop`/`Documents` folders are symlinks to your real home folders, so replace them with plain directories before running an installer. Wine has no Windows fonts, so it shows any glyph that is not bundled as a box: a good check for system-font dependence.
- Linux: the binary links only libc, libm and libgcc_s. X11, Wayland, xkbcommon, EGL and Vulkan are opened at run time, so `dpkg-shlibdeps` and `ldd` do not see them: after an eframe/winit upgrade, compare `LD_DEBUG=libs` with `Depends` in `packaging/linux/control.in`, and start the GUI in a container that has only the .deb installed with `--no-install-recommends`. `libgl1-mesa-dri` is listed because `libegl1` alone brings no driver on Ubuntu 22.04.
- `scripts/release-linux.sh` keeps a Docker image and two volumes (`rustman-linux-release*`) as its cache; the first build takes about 7 minutes on Apple Silicon, later ones are incremental. It mounts the checkout at `/rustman-checkout` with `HOME=/home/rustman-build` because the leak check searches the binary for those paths, and short ones like `/root` and `/src` occur in it for other reasons.
- Under Docker on Apple Silicon (Rosetta) an AppImage fails with "Exec format error": the `AI\x02` marker at byte 8 hides the ELF header from the emulator. Test a copy with those three bytes zeroed, with `APPIMAGE_EXTRACT_AND_RUN=1` as containers have no FUSE; ship the untouched file.
- Emulated x86_64 also stalls the first requests when many tests start at once, so three timing tests in `tests/load_runner.rs` fail there. Use `cargo test -- --test-threads=1`; they pass in parallel on native Linux (checked on arm64).
- To check the Linux GUI on this Mac, run Xvfb and `weston --backend=headless-backend.so` in one container, and the app in another that shares the socket volumes, `--ipc` and `--network`: the app's container then holds nothing but what the package installs.
