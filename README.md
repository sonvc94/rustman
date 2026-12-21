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

## Install

Release files (see `RELEASE_NOTES.md`):

- **macOS 11+ (Apple Silicon and Intel):** open `Rustman-0.1.0-macos-universal.dmg` and drag **Rustman** onto **Applications**. The app is only ad-hoc signed (no Apple Developer ID), so the first launch is blocked by Gatekeeper. Right-click `Rustman.app` → **Open** → **Open**, or run `xattr -dr com.apple.quarantine /Applications/Rustman.app`. On recent macOS you may instead need **System Settings → Privacy & Security → Open Anyway**.
- **Windows 10/11 x64:** run `Rustman-0.1.0-windows-x64-setup.exe`. It installs for the current user only into `%LOCALAPPDATA%\Programs\Rustman` without admin rights, and adds Start menu and desktop shortcuts and an uninstaller. Or unzip `Rustman-0.1.0-windows-x64.zip` anywhere and run `Rustman.exe` (portable). The files are not code-signed. When SmartScreen says "Windows protected your PC", click **More info** → **Run anyway**.
- Check downloads with `shasum -a 256 -c SHA256SUMS.txt` (macOS) or `Get-FileHash <file>` (PowerShell).

## Cài đặt (Tiếng Việt)

- **macOS 11 trở lên (Apple Silicon và Intel):** mở `Rustman-0.1.0-macos-universal.dmg`, kéo **Rustman** vào **Applications**. Ứng dụng chỉ được ký ad-hoc (không có Apple Developer ID) nên Gatekeeper sẽ chặn lần mở đầu tiên. Chuột phải vào `Rustman.app` → **Open** → **Open**, hoặc chạy lệnh `xattr -dr com.apple.quarantine /Applications/Rustman.app`. Trên macOS mới, có thể phải vào **System Settings → Privacy & Security → Open Anyway**.
- **Windows 10/11 x64:** chạy `Rustman-0.1.0-windows-x64-setup.exe`. Bộ cài đặt cho người dùng hiện tại vào `%LOCALAPPDATA%\Programs\Rustman`, không cần quyền admin, và tạo shortcut ở Start menu, Desktop cùng trình gỡ cài đặt. Hoặc giải nén `Rustman-0.1.0-windows-x64.zip` vào thư mục bất kỳ rồi chạy `Rustman.exe` (bản portable). File chưa được ký số: khi SmartScreen báo "Windows protected your PC", bấm **More info** → **Run anyway**.
- Kiểm tra file tải về: `shasum -a 256 -c SHA256SUMS.txt` (macOS) hoặc `Get-FileHash <file>` (PowerShell).

## Build and run

Requirements: a stable Rust toolchain (1.88 or newer; edition 2024 with let-chains). No OpenSSL or other system libraries are needed: TLS uses rustls.

```sh
cargo run --release              # build and start the app
cargo build --release            # binary at target/release/rustman(.exe)
cargo test                       # unit + integration tests
cargo clippy --all-targets -- -D warnings
```

On Windows, build natively with the MSVC toolchain (`cargo build --release`). From macOS you can type-check the Windows target with `scripts/check-windows.sh`.

### Release builds

Rustman is MIT licensed (`LICENSE`). `THIRD_PARTY_NOTICES.txt` lists the licences of every crate and font in the binaries; regenerate it with `scripts/gen-notices.py` after changing dependencies (`release.sh` fails if it is stale).

`scripts/release.sh` builds every release file into `dist/` from a clean checkout on macOS: the universal DMG, the Windows zip and installer, `RELEASE_NOTES.md` and `SHA256SUMS.txt`. Add `--copy-to <dir>` to copy them somewhere. `scripts/release-macos.sh` and `scripts/release-windows.sh` run each half on its own.

Tools needed (macOS, one time):

```sh
curl https://sh.rustup.rs -sSf | sh          # Rust (rustup)
xcode-select --install                       # clang, lipo, codesign, hdiutil
brew install mingw-w64 makensis              # Windows linker/windres and NSIS
scripts/release.sh                           # → dist/
```

The scripts add the rustup targets they need (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-gnu`). Windows binaries are cross-linked with MinGW-w64 and need only system DLLs (UCRT, which ships with Windows 10 and 11). `build.rs` embeds the icon, version info and manifest into `Rustman.exe`. The icon files in `assets/icon/` come from `scripts/make-icons.sh`.

### Build từ mã nguồn và đóng gói (Tiếng Việt)

Cần Rust stable 1.88 trở lên (cài bằng rustup), không cần OpenSSL. `cargo run --release` để build và mở ứng dụng; file chạy nằm ở `target/release/rustman` (`rustman.exe` trên Windows, build bằng MSVC toolchain). `cargo test` chạy toàn bộ test.

Trên macOS, chạy `scripts/release.sh` từ một bản checkout sạch để tạo mọi file phát hành trong `dist/`: DMG universal, file zip và bộ cài Windows, `RELEASE_NOTES.md` và `SHA256SUMS.txt`. Thêm `--copy-to <thư mục>` để chép kết quả ra nơi khác. Cần cài một lần: rustup, Xcode command line tools (`xcode-select --install`) và `brew install mingw-w64 makensis`.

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
