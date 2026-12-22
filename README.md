# Rustman

English | [Tiếng Việt](README.vi.md)

**A small, fast, local-first desktop API client with load testing built in.** Rustman is a native app written in Rust for macOS, Windows and Linux. It needs no account and no cloud: your collections stay on your machine as plain JSON.

![Request view: a GET request with params and a formatted JSON response](docs/images/request.png)

![Performance view: a ramping load test with live charts and latency percentiles](docs/images/performance.png)

**[Download the latest release](https://github.com/sonvc94/rustman/releases/latest)** · [Install steps](#install) · [Rustman vs Postman](#rustman-vs-postman) · [Build from source](#build-and-run)

## Rustman vs Postman

| Median on one Mac | Rustman 0.1.1 | Postman 12.42.1 |
| --- | --- | --- |
| Download, macOS | **18.3 MB** (Apple Silicon + Intel) | 211.8 MB (Apple Silicon only) |
| Download, Windows x64 installer | **12.3 MB** | 220.9 MB |
| Installed size, macOS | **39.9 MB** | 502.0 MB |
| Cold start, window on screen | **0.45 s** | 1.76 s |
| Cold start, finished loading | **0.50 s** | 2.64 s |
| Warm start, window on screen | **0.16 s** | 0.37 s |
| Warm start, finished loading | **0.21 s** | 1.17 s |
| Idle memory, all processes | **77 MB** | 497 MB |
| Processes when idle | **1** | 5 |
| Idle CPU, % of one core | 0.01% | 0.76% |
| Windows: installed size, startup, memory, CPU | not measured | not measured |
| Linux | not measured | not measured |

Measured on 2026-12-22 on an Apple M6 Mac with 16 GB RAM (macOS 27.2.1), with fresh, signed-out profiles. "Finished loading" means the app's CPU use has dropped below 10% of one core for a second. Postman 12.42.1 was the current stable version that day, downloaded from [Postman's own server](https://dl.pstmn.io/download/version/12.42.1/osx_arm64). Method, raw runs and limitations: [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

| Feature | Rustman | Postman |
| --- | --- | --- |
| Collections and environments without an account | Yes | No, [signing in is required](https://blog.postman.com/announcing-new-lightweight-postman-api-client/) |
| Where your data lives | Local JSON files | Local when signed out; synced to your account when signed in |
| HTTP requests, variables, history, cURL import | Yes | Yes |
| Postman Collection v2.1 files | Import and export | Native format |
| Load testing in the app | Yes: fixed VUs, iterations or ramping stages, with checks and pass/fail thresholds | [Yes](https://learning.postman.com/docs/tests-and-scripts/performance-testing/performance-test-configuration), and it can also [run from Postman's cloud](https://www.postman.com/product/performance-testing/) |
| Command line runs for CI | Yes: `rustman run`, for load tests | [Yes](https://learning.postman.com/docs/postman-cli/postman-cli-run-collection): Postman CLI, for collections with test scripts |
| Pre-request and test scripts | **No** | [Yes](https://learning.postman.com/docs/tests-and-scripts/write-scripts/intro-to-scripts/) |
| Auth types | No Auth, Basic, Bearer, API Key | Those, [OAuth 2.0](https://learning.postman.com/docs/use/send-requests/authorization/oauth-20/) and more |
| GraphQL, gRPC, WebSocket | **No** | [Yes](https://learning.postman.com/docs/use/send-requests/requests) |
| OpenAPI import | **No** | [Yes](https://learning.postman.com/docs/integrations/available-integrations/working-with-openAPI/) |
| Code generation | **No** | [Yes](https://learning.postman.com/docs/use/send-requests/create-requests/generate-code-snippets/) |
| Mock servers | **No** | [Yes](https://learning.postman.com/docs/design-apis/mock-apis/mock-servers/overview/) |
| Team workspaces and cloud sync | **No** | [Yes](https://learning.postman.com/docs/collaborating-in-postman/using-workspaces/create-workspaces/) |
| Source code | Open, MIT | Proprietary |

**Choose Rustman** if you want a light client that opens at once, keeps everything local, works without an account and can load-test the same requests.

**Choose Postman** if you need scripts, OAuth 2.0, GraphQL/gRPC/WebSocket, OpenAPI, mock servers or team collaboration. Rustman has none of these. Postman is also far more mature: Rustman is at an early version, its builds are not signed with a paid certificate, the Windows build has only been run under Wine, not on a real Windows PC, and the Linux build only in containers with virtual displays, not on a real Linux desktop.

Moving over is simple: export a collection from Postman as v2.1 JSON and use **Import** in Rustman.

## Features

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

## Install

Get the files from the [latest release](https://github.com/sonvc94/rustman/releases/latest). What is in it: [RELEASE_NOTES.md](RELEASE_NOTES.md).

- **macOS 11+ (Apple Silicon and Intel):** open `Rustman-0.1.2-macos-universal.dmg` and drag **Rustman** onto **Applications**. The app is only ad-hoc signed (no Apple Developer ID), so the first launch is blocked by Gatekeeper. Right-click `Rustman.app` → **Open** → **Open**, or run `xattr -dr com.apple.quarantine /Applications/Rustman.app`. On recent macOS you may instead need **System Settings → Privacy & Security → Open Anyway**.
- **Windows 10/11 x64:** run `Rustman-0.1.2-windows-x64-setup.exe`. It installs for the current user only into `%LOCALAPPDATA%\Programs\Rustman` without admin rights, and adds Start menu and desktop shortcuts and an uninstaller. Or unzip `Rustman-0.1.2-windows-x64.zip` anywhere and run `Rustman.exe` (portable). The files are not code-signed. When SmartScreen says "Windows protected your PC", click **More info** → **Run anyway**.
- **Linux x86_64** (Ubuntu 22.04, Debian 12 or newer, and other distributions with glibc 2.35 or newer; X11 and Wayland):
  - **Ubuntu, Debian:** `sudo apt install ./Rustman-0.1.2-linux-amd64.deb`, then open **Rustman** from the applications menu or run `rustman`. Remove it with `sudo apt remove rustman`.
  - **Other distributions, or without installing:** `chmod +x Rustman-0.1.2-linux-x86_64.AppImage`, then run `./Rustman-0.1.2-linux-x86_64.AppImage`. If it reports a FUSE error, install your distribution's `fuse3` package or add `--appimage-extract-and-run`.
  - The app needs a graphics driver with Vulkan or OpenGL ES (Mesa is enough) and `libxkbcommon`. On X11 it also needs `libX11`, `libX11-xcb`, `libxcb`, `libXcursor`, `libXi` and `libxkbcommon-x11`, and on Wayland `libwayland-client` and `libwayland-egl`. Common desktops have them, and the .deb installs them. File dialogs use the desktop portal (`xdg-desktop-portal`), or `zenity` where there is none.
  - The command line needs no display: `rustman run …`, or `./Rustman-0.1.2-linux-x86_64.AppImage run …`.
- Check downloads with `shasum -a 256 -c SHA256SUMS.txt` (macOS), `sha256sum -c --ignore-missing SHA256SUMS.txt` (Linux) or `Get-FileHash <file>` (PowerShell).

## Build and run

Requirements: a stable Rust toolchain (1.88 or newer; edition 2024 with let-chains). No OpenSSL or other system libraries are needed to build: TLS uses rustls. On Linux you also need a C compiler (`build-essential`).

```sh
cargo run --release              # build and start the app
cargo build --release            # binary at target/release/rustman(.exe)
cargo test                       # unit + integration tests
cargo clippy --all-targets -- -D warnings
```

On Windows, build natively with the MSVC toolchain (`cargo build --release`). From macOS you can type-check the Windows target with `scripts/check-windows.sh`.

### Release builds

Rustman is MIT licensed (`LICENSE`). `THIRD_PARTY_NOTICES.txt` lists the licences of every crate and font in the binaries; regenerate it with `scripts/gen-notices.py` after changing dependencies (`release.sh` fails if it is stale).

`scripts/release.sh` builds every release file into `dist/` from a clean checkout on macOS: the universal DMG, the Windows zip and installer, the Linux AppImage and .deb, `RELEASE_NOTES.md` and `SHA256SUMS.txt`. Add `--copy-to <dir>` to copy them somewhere. `scripts/release-macos.sh`, `scripts/release-windows.sh` and `scripts/release-linux.sh` each build one platform.

Tools needed (macOS, one time):

```sh
curl https://sh.rustup.rs -sSf | sh          # Rust (rustup)
xcode-select --install                       # clang, lipo, codesign, hdiutil
brew install mingw-w64 makensis              # Windows linker/windres and NSIS
                                             # Docker Desktop, running: the Linux build
scripts/release.sh                           # → dist/
```

The scripts add the rustup targets they need (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-gnu`). Windows binaries are cross-linked with MinGW-w64 and need only system DLLs (UCRT, which ships with Windows 10 and 11). `build.rs` embeds the icon, version info and manifest into `Rustman.exe`. Linux binaries are built in an amd64 Ubuntu 22.04 container (`packaging/linux/Dockerfile`). The icon files in `assets/icon/` come from `scripts/make-icons.sh`.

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
- Linux: `~/.local/share/rustman/` (or `$XDG_DATA_HOME/rustman/`)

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

## License and trademarks

Rustman is released under the [MIT License](LICENSE). Licences of the bundled crates and fonts are in [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).

Rustman is an independent project. It is not affiliated with, endorsed by or sponsored by Postman, Inc., or by Grafana Labs, the makers of k6. "Postman" and "k6" are trademarks of their respective owners and are used here only to describe compatibility and for comparison.
