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
| Ctrl/Cmd + Enter, or Enter in the URL bar | Send |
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

Set `RUSTMAN_DATA_DIR=/some/dir` to use another directory, for example a portable install or a test profile.

## Variables

Variables are resolved in this order, and the first match wins:

1. Active environment
2. The request's collection variables
3. Globals

Values can reference other variables (`{{baseUrl}}` = `https://{{host}}/v1`).
