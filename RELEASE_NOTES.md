# Rustman 0.1.2

**English**

- Rustman now runs on Linux x86_64, with the same features as on macOS and Windows: an AppImage for most distributions and a .deb for Ubuntu 22.04, Debian 12 and newer. It supports X11 and Wayland.
- Ubuntu, Debian: `sudo apt install ./Rustman-0.1.2-linux-amd64.deb`. Elsewhere: `chmod +x` the AppImage and run it.
- The Linux build has been tested in containers with virtual displays, not yet on a physical Linux desktop.
- macOS and Windows: no changes to the app.

**Tiếng Việt**

- Rustman đã có bản cho Linux x86_64, đủ tính năng như trên macOS và Windows: file AppImage cho hầu hết các bản phân phối và file .deb cho Ubuntu 22.04, Debian 12 trở lên. Hỗ trợ cả X11 và Wayland.
- Ubuntu, Debian: `sudo apt install ./Rustman-0.1.2-linux-amd64.deb`. Bản phân phối khác: `chmod +x` file AppImage rồi chạy.
- Bản Linux mới được thử trong container với màn hình ảo, chưa thử trên máy Linux thật.
- macOS và Windows: ứng dụng không có thay đổi.

| File / Tệp | Platform / Nền tảng |
| --- | --- |
| `Rustman-0.1.2-macos-universal.dmg` | macOS 11+, Apple Silicon + Intel |
| `Rustman-0.1.2-windows-x64-setup.exe` | Windows 10/11 x64, installer / bộ cài |
| `Rustman-0.1.2-windows-x64.zip` | Windows 10/11 x64, portable |
| `Rustman-0.1.2-linux-x86_64.AppImage` | Linux x86_64, no install / không cần cài |
| `Rustman-0.1.2-linux-amd64.deb` | Ubuntu 22.04+, Debian 12+ (x86_64) |
| `SHA256SUMS.txt` | checksums |

---

# Rustman 0.1.1

**English**

- The app now shows Rustman's own "R" icon in the header and in the empty response panel, instead of the old ring logo.
- The header now reads "Rustman (by sonvc)". On macOS, **About rustman** shows the version and the author.
- macOS: the app now asks macOS to run it natively. macOS warns that apps running through Rosetta will stop being supported; on Apple Silicon, opening Rustman normally always uses its Apple Silicon code. The download still contains both the Apple Silicon and Intel versions.

**Tiếng Việt**

- Ứng dụng dùng biểu tượng "R" của Rustman ở thanh tiêu đề và ở khung response trống, thay cho logo hình vòng tròn cũ.
- Cạnh logo giờ ghi "Rustman (by sonvc)". Trên macOS, mục **About rustman** hiển thị phiên bản và tác giả.
- macOS: ứng dụng yêu cầu macOS luôn chạy ở chế độ native. macOS cảnh báo rằng ứng dụng chạy qua Rosetta sẽ không còn được hỗ trợ; trên máy Apple Silicon, mở Rustman theo cách thông thường luôn dùng mã Apple Silicon. File tải về vẫn gồm cả bản Apple Silicon và Intel.

| File / Tệp | Platform / Nền tảng |
| --- | --- |
| `Rustman-0.1.1-macos-universal.dmg` | macOS 11+, Apple Silicon + Intel |
| `Rustman-0.1.1-windows-x64-setup.exe` | Windows 10/11 x64, installer / bộ cài |
| `Rustman-0.1.1-windows-x64.zip` | Windows 10/11 x64, portable |
| `SHA256SUMS.txt` | checksums |

Everything else is as in 0.1.0, below. / Các phần khác giống bản 0.1.0 bên dưới.

---

# Rustman 0.1.0

First release of Rustman, a local-first desktop API client written in Rust, with k6-style load testing built in. No account, no login, no cloud.

## Downloads

| File | Platform |
| --- | --- |
| `Rustman-0.1.0-macos-universal.dmg` | macOS 11 or newer, Apple Silicon and Intel |
| `Rustman-0.1.0-windows-x64-setup.exe` | Windows 10/11 x64 installer (per-user, no admin rights) |
| `Rustman-0.1.0-windows-x64.zip` | Windows 10/11 x64 portable: `Rustman.exe` + `rustman-cli.exe` |
| `SHA256SUMS.txt` | checksums: `shasum -a 256 -c SHA256SUMS.txt` |

Every download contains `LICENSE` (MIT) and `THIRD_PARTY_NOTICES.txt` (licences of the bundled crates and fonts).

The builds are not signed with a paid certificate. On **macOS**, right-click `Rustman.app` → **Open** the first time, or run `xattr -dr com.apple.quarantine /Applications/Rustman.app`. On **Windows**, if SmartScreen shows "Windows protected your PC", click **More info** → **Run anyway**.

## Features (English)

- **Requests:** GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS; URL ⇄ Params sync; headers with per-row toggles; body none / raw (JSON, Text, XML) / x-www-form-urlencoded / form-data with files; auth No Auth, Basic, Bearer, API Key.
- **Responses:** background send with cancel; status, time and size; Pretty (coloured JSON) and Raw body, find, copy; response headers.
- **Workspace:** tabs with unsaved markers; collections with nested folders; environments and globals with `{{variables}}` and Postman dynamic variables (`{{$guid}}`, `{{$timestamp}}`, …); history; per-request settings (SSL verification, timeout, redirects).
- **Interop:** import/export Postman Collection v2.1 and Postman environments/globals; import cURL commands.
- **Performance testing (like k6):** fixed VUs, fixed iterations or ramping stages; checks and thresholds; live charts (VUs, requests/s, p50/p95 latency, error rate); k6-style summary with percentiles and TTFB; run history with JSON and HTML report export.
- **Command line:** `rustman run collection.json --vus 20 --duration 30s --threshold 'p95<300'` (or `rustman-cli run …` on Windows) for CI, exit code 99 when a threshold fails.
- **Themes:** light and dark, any accent colour, editable main colours, UI scale.

## Tính năng (Tiếng Việt)

- **Request:** GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS; URL đồng bộ với bảng Params; header bật/tắt từng dòng; body none / raw (JSON, Text, XML) / x-www-form-urlencoded / form-data có file; xác thực No Auth, Basic, Bearer, API Key.
- **Response:** gửi nền, có thể huỷ; hiển thị mã trạng thái, thời gian, dung lượng; body dạng Pretty (JSON tô màu) và Raw, tìm kiếm, sao chép; xem response header.
- **Không gian làm việc:** nhiều tab, đánh dấu thay đổi chưa lưu; collection với thư mục lồng nhau; environment và globals với `{{biến}}` và biến động kiểu Postman (`{{$guid}}`, `{{$timestamp}}`, …); lịch sử; cài đặt theo request (kiểm tra SSL, timeout, redirect).
- **Tương thích:** nhập/xuất Postman Collection v2.1 và environment/globals của Postman; nhập lệnh cURL.
- **Kiểm thử hiệu năng (giống k6):** số VU cố định, số vòng lặp cố định hoặc tăng/giảm theo giai đoạn; checks và thresholds; biểu đồ trực tiếp (VU, request/giây, độ trễ p50/p95, tỉ lệ lỗi); bảng tổng kết kiểu k6 với percentile và TTFB; lịch sử chạy, xuất báo cáo JSON và HTML.
- **Dòng lệnh:** `rustman run collection.json --vus 20 --duration 30s --threshold 'p95<300'` (hoặc `rustman-cli run …` trên Windows) cho CI, trả mã thoát 99 khi threshold không đạt.
- **Giao diện:** sáng và tối, đổi màu nhấn tuỳ ý, chỉnh các màu chính, phóng to/thu nhỏ giao diện.

Bản build chưa được ký bằng chứng chỉ trả phí. Trên **macOS**, lần đầu hãy chuột phải vào `Rustman.app` → **Open**, hoặc chạy `xattr -dr com.apple.quarantine /Applications/Rustman.app`. Trên **Windows**, nếu SmartScreen báo "Windows protected your PC", bấm **More info** → **Run anyway**.
