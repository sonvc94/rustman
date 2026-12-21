Rustman - local-first API client with k6-style load testing
===========================================================

Rustman.exe      the desktop app (double-click to start)
rustman-cli.exe  console load-test runner:
                   rustman-cli run my.postman_collection.json --vus 10 --duration 30s --threshold "p95<500"
                 (Rustman.exe run ... does the same from a terminal)

LICENSE, THIRD_PARTY_NOTICES.txt
                 Rustman's MIT licence and the licences of the open-source
                 crates and fonts it contains

The exes are not code-signed. If Windows SmartScreen says "Windows protected
your PC", click "More info" and then "Run anyway".
Data (collections, environments, history, settings) is stored in
%APPDATA%\Rustman\Rustman\data. Set RUSTMAN_DATA_DIR to use another folder,
for example for a portable install on a USB stick.

---

Rustman.exe      ứng dụng desktop (nhấp đúp để mở)
rustman-cli.exe  chạy kiểm thử tải (load test) từ dòng lệnh, ví dụ:
                   rustman-cli run my.postman_collection.json --vus 10 --duration 30s --threshold "p95<500"

LICENSE, THIRD_PARTY_NOTICES.txt
                 giấy phép của Rustman (MIT) và của các thư viện, font mã
                 nguồn mở được dùng

Các file .exe chưa được ký số. Nếu Windows SmartScreen báo "Windows protected
your PC", bấm "More info" rồi "Run anyway".
Dữ liệu được lưu tại %APPDATA%\Rustman\Rustman\data; đặt biến môi trường
RUSTMAN_DATA_DIR để dùng thư mục khác (ví dụ bản portable trên USB).
