# Rustman

[English](README.md) | Tiếng Việt

**Ứng dụng gọi API nhỏ gọn, khởi động nhanh, chạy hoàn toàn trên máy bạn và có sẵn kiểm thử tải.** Rustman là ứng dụng native viết bằng Rust cho macOS, Windows và Linux. Không cần tài khoản, không cần cloud: collection được lưu trên máy bạn dưới dạng JSON.

![Màn hình request: một request GET với bảng Params và response JSON đã định dạng](docs/images/request.png)

![Màn hình Performance: kiểm thử tải tăng dần với biểu đồ và percentile độ trễ](docs/images/performance.png)

**[Tải bản mới nhất](https://github.com/sonvc94/rustman/releases/latest)** · [Cài đặt](#cài-đặt) · [So sánh với Postman](#so-sánh-rustman-và-postman) · [Build từ mã nguồn](#build-từ-mã-nguồn-và-đóng-gói)

## So sánh Rustman và Postman

| Trung vị trên một máy Mac | Rustman 0.1.1 | Postman 12.42.1 |
| --- | --- | --- |
| Dung lượng tải về, macOS | **18.3 MB** (Apple Silicon + Intel) | 211.8 MB (chỉ Apple Silicon) |
| Bộ cài Windows x64 | **12.3 MB** | 220.9 MB |
| Dung lượng sau khi cài, macOS | **39.9 MB** | 502.0 MB |
| Khởi động nguội, cửa sổ hiện ra | **0.45 s** | 1.76 s |
| Khởi động nguội, tải xong | **0.50 s** | 2.64 s |
| Khởi động lại, cửa sổ hiện ra | **0.16 s** | 0.37 s |
| Khởi động lại, tải xong | **0.21 s** | 1.17 s |
| RAM khi rảnh, tổng mọi tiến trình | **77 MB** | 497 MB |
| Số tiến trình khi rảnh | **1** | 5 |
| CPU khi rảnh, % của một nhân | 0.01% | 0.76% |
| Windows: dung lượng sau cài, khởi động, RAM, CPU | chưa đo | chưa đo |
| Linux | chưa đo | chưa đo |

Đo ngày 2026-12-22 trên máy Mac Apple M6, RAM 16 GB (macOS 27.2.1), cả hai dùng profile mới, không đăng nhập. "Tải xong" nghĩa là ứng dụng đã dùng dưới 10% của một nhân CPU trong một giây. Postman 12.42.1 là bản ổn định mới nhất vào ngày đo, tải từ [máy chủ của Postman](https://dl.pstmn.io/download/version/12.42.1/osx_arm64). Cách đo, số liệu từng lần chạy và các giới hạn: [docs/BENCHMARKS.md](docs/BENCHMARKS.md) (tiếng Anh).

| Tính năng | Rustman | Postman |
| --- | --- | --- |
| Collection và environment không cần tài khoản | Có | Không, [phải đăng nhập](https://blog.postman.com/announcing-new-lightweight-postman-api-client/) |
| Nơi lưu dữ liệu | File JSON trên máy | Trên máy khi chưa đăng nhập; đồng bộ lên tài khoản khi đăng nhập |
| Request HTTP, biến, lịch sử, nhập cURL | Có | Có |
| File Postman Collection v2.1 | Nhập và xuất | Định dạng gốc |
| Kiểm thử tải trong ứng dụng | Có: VU cố định, số vòng lặp hoặc tăng/giảm theo giai đoạn, có checks và thresholds đạt/không đạt | [Có](https://learning.postman.com/docs/tests-and-scripts/performance-testing/performance-test-configuration), và [chạy được từ cloud của Postman](https://www.postman.com/product/performance-testing/) |
| Chạy bằng dòng lệnh cho CI | Có: `rustman run`, để kiểm thử tải | [Có](https://learning.postman.com/docs/postman-cli/postman-cli-run-collection): Postman CLI, chạy collection kèm test script |
| Script pre-request và test | **Không** | [Có](https://learning.postman.com/docs/tests-and-scripts/write-scripts/intro-to-scripts/) |
| Kiểu xác thực | No Auth, Basic, Bearer, API Key | Các kiểu đó, [OAuth 2.0](https://learning.postman.com/docs/use/send-requests/authorization/oauth-20/) và nhiều kiểu khác |
| GraphQL, gRPC, WebSocket | **Không** | [Có](https://learning.postman.com/docs/use/send-requests/requests) |
| Nhập OpenAPI | **Không** | [Có](https://learning.postman.com/docs/integrations/available-integrations/working-with-openAPI/) |
| Sinh mã nguồn | **Không** | [Có](https://learning.postman.com/docs/use/send-requests/create-requests/generate-code-snippets/) |
| Mock server | **Không** | [Có](https://learning.postman.com/docs/design-apis/mock-apis/mock-servers/overview/) |
| Workspace nhóm và đồng bộ cloud | **Không** | [Có](https://learning.postman.com/docs/collaborating-in-postman/using-workspaces/create-workspaces/) |
| Mã nguồn | Mở, giấy phép MIT | Đóng |

**Chọn Rustman** nếu bạn cần một ứng dụng nhẹ, mở lên là dùng được, giữ mọi thứ trên máy, không cần tài khoản và kiểm thử tải được ngay trên các request có sẵn.

**Chọn Postman** nếu bạn cần script, OAuth 2.0, GraphQL/gRPC/WebSocket, OpenAPI, mock server hoặc làm việc nhóm. Rustman chưa có những tính năng này. Postman cũng trưởng thành hơn nhiều: Rustman còn ở phiên bản đầu, bản build chưa ký bằng chứng chỉ trả phí, bản Windows mới chỉ chạy thử qua Wine, chưa chạy trên máy Windows thật, còn bản Linux mới chỉ chạy thử trong container với màn hình ảo, chưa chạy trên máy Linux thật.

Chuyển sang rất đơn giản: xuất collection từ Postman ở định dạng v2.1 JSON rồi bấm **Import** trong Rustman.

## Cài đặt

Tải file từ [bản phát hành mới nhất](https://github.com/sonvc94/rustman/releases/latest). Danh sách tính năng đầy đủ bằng tiếng Việt: [RELEASE_NOTES.md](RELEASE_NOTES.md).

- **macOS 11 trở lên (Apple Silicon và Intel):** mở `Rustman-0.1.2-macos-universal.dmg`, kéo **Rustman** vào **Applications**. Ứng dụng chỉ được ký ad-hoc (không có Apple Developer ID) nên Gatekeeper sẽ chặn lần mở đầu tiên. Chuột phải vào `Rustman.app` → **Open** → **Open**, hoặc chạy lệnh `xattr -dr com.apple.quarantine /Applications/Rustman.app`. Trên macOS mới, có thể phải vào **System Settings → Privacy & Security → Open Anyway**.
- **Windows 10/11 x64:** chạy `Rustman-0.1.2-windows-x64-setup.exe`. Bộ cài đặt cho người dùng hiện tại vào `%LOCALAPPDATA%\Programs\Rustman`, không cần quyền admin, và tạo shortcut ở Start menu, Desktop cùng trình gỡ cài đặt. Hoặc giải nén `Rustman-0.1.2-windows-x64.zip` vào thư mục bất kỳ rồi chạy `Rustman.exe` (bản portable). File chưa được ký số: khi SmartScreen báo "Windows protected your PC", bấm **More info** → **Run anyway**.
- **Linux x86_64** (Ubuntu 22.04, Debian 12 trở lên và các bản phân phối khác có glibc 2.35 trở lên; cả X11 và Wayland):
  - **Ubuntu, Debian:** chạy `sudo apt install ./Rustman-0.1.2-linux-amd64.deb`, rồi mở **Rustman** từ menu ứng dụng hoặc gõ `rustman`. Gỡ bằng `sudo apt remove rustman`.
  - **Bản phân phối khác, hoặc không muốn cài:** chạy `chmod +x Rustman-0.1.2-linux-x86_64.AppImage`, rồi `./Rustman-0.1.2-linux-x86_64.AppImage`. Nếu báo lỗi FUSE, hãy cài gói `fuse3` hoặc thêm `--appimage-extract-and-run`.
  - Ứng dụng cần driver đồ hoạ có Vulkan hoặc OpenGL ES (Mesa là đủ) và `libxkbcommon`. Trên X11 cần thêm `libX11`, `libX11-xcb`, `libxcb`, `libXcursor`, `libXi`, `libxkbcommon-x11`; trên Wayland cần thêm `libwayland-client`, `libwayland-egl`. Các desktop phổ biến đã có sẵn, còn bản .deb tự cài. Hộp thoại chọn file dùng `xdg-desktop-portal`, hoặc `zenity` nếu máy không có portal.
  - Dòng lệnh không cần màn hình: `rustman run …`, hoặc `./Rustman-0.1.2-linux-x86_64.AppImage run …`.
  - Dữ liệu lưu ở `~/.local/share/rustman/`.
- Kiểm tra file tải về: `shasum -a 256 -c SHA256SUMS.txt` (macOS), `sha256sum -c --ignore-missing SHA256SUMS.txt` (Linux) hoặc `Get-FileHash <file>` (PowerShell).

## Build từ mã nguồn và đóng gói

Cần Rust stable 1.88 trở lên (cài bằng rustup), không cần OpenSSL. `cargo run --release` để build và mở ứng dụng; file chạy nằm ở `target/release/rustman` (`rustman.exe` trên Windows, build bằng MSVC toolchain). `cargo test` chạy toàn bộ test.

Trên macOS, chạy `scripts/release.sh` từ một bản checkout sạch để tạo mọi file phát hành trong `dist/`: DMG universal, file zip và bộ cài Windows, AppImage và .deb cho Linux, `RELEASE_NOTES.md` và `SHA256SUMS.txt`. Thêm `--copy-to <thư mục>` để chép kết quả ra nơi khác. Cần cài một lần: rustup, Xcode command line tools (`xcode-select --install`) `brew install mingw-w64 makensis` và Docker Desktop (phải đang chạy, dùng để build bản Linux).

## Giấy phép và thương hiệu

Rustman phát hành theo [giấy phép MIT](LICENSE). Giấy phép của các thư viện và font đi kèm nằm trong [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt). Phím tắt, nơi lưu dữ liệu và hướng dẫn kiểm thử hiệu năng chi tiết: xem [README tiếng Anh](README.md).

Rustman là dự án độc lập, không liên kết với, không được chứng thực hay tài trợ bởi Postman, Inc. hoặc Grafana Labs (đơn vị phát triển k6). "Postman" và "k6" là thương hiệu của chủ sở hữu tương ứng, chỉ được nhắc đến để mô tả khả năng tương thích và để so sánh.
