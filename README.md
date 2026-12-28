# Dịch Trận — Sở Hà Hán Giới

Game Cờ tướng cho Windows. M1 có bản desktop chơi cục bộ hai người trên cùng máy; M2 đã nối engine offline và ghế máy thật. Cờ úp hai người chung máy dùng góc nhìn công khai. M3 đã nối Cờ thế, học lời giải theo yêu cầu, báo cáo phân tích và hồ sơ tiến bộ với Host/engine thật. Chưa hỗ trợ đấu mạng giữa hai người từ xa.

Đã có bản build để nghiệm thu, **chưa phải bản phát hành đã nghiệm thu**: cần chạy checklist [Windows thật](https://github.com/iamcino/Dich-Tran/issues/25), duyệt mỹ thuật và chốt giấy phép/nguồn gốc mạng đánh giá kèm ứng dụng (xem [engine](crates/engine/README.md)). CI xanh không thay các cổng này.

[Web QA](web-qa/) và [Web Full](web-full/README.md) là hai bản kiểm thử riêng. Web Full sử dụng Host thật qua HTTP, không phải đấu mạng đa người; [bàn giao VPS](web-full/DEPLOY-VPS.md) yêu cầu nghiệm thu staging/HTTPS, chính sách dữ liệu và tải trước khi chuyển traffic. Không tự động đưa kỳ phổ khách vào dữ liệu huấn luyện.

## Bắt đầu

- [Phân công và mốc tích hợp](docs/teams.md)
- [Giao ước v1 dự thảo](contracts/README.md)
- [Kế hoạch engine](docs/Dich-Tran-Engine.md)
- [Kế hoạch M3/E4 — Giải thế và đánh giá](docs/Dich-Tran-M3-E4.md)
- [Thiết kế M3](docs/design-m3.md)
- [Phiếu giao việc](docs/work/)

Chạy từ thư mục gốc với Node.js 18 trở lên để kiểm tra dữ liệu mẫu.

```sh
node contracts/check.mjs
```

Đội A quản lý giao thức, phiên bản và cấu hình workspace. Các đội gửi thay đổi trên nhánh riêng theo phiếu giao việc.

## Bản quyền

Dự án bảo lưu quyền theo [LICENSE](LICENSE). Liên hệ chủ sở hữu trước khi sử dụng lại ngoài phạm vi pháp luật và điều khoản GitHub cho phép.

## M1 · Đội A

| Thành phần | Mốc tương thích |
|---|---|
| Windows x64 | x86_64-pc-windows-msvc, Visual Studio Build Tools với C++ và Windows SDK |
| Rust | 1.95.0, edition 2021 của workspace; dt-engine dùng edition 2024; resolver 2 |
| dt-protocol | 0.1.0, JSON v1 và projection cờ úp v2, phụ thuộc theo Cargo.lock |
| Cino UI | 0.20.4, draw, [commit cc66cef](https://github.com/iamcino/Cino-UI/commit/cc66ceff6c6e8f2863aab73064adcd9a29209979) |
| Node | 18+ cho kiểm tra mẫu JSON độc lập |

Trong PowerShell tại gốc dự án, sau khi cài rustup và công cụ MSVC:

```powershell
rustup toolchain install 1.95.0 --profile minimal --component clippy,rustfmt
cargo +1.95.0 fmt --all --check
cargo +1.95.0 clippy --locked --workspace --all-targets -- -D warnings
cargo +1.95.0 test --locked --workspace
cargo +1.95.0 build --locked --workspace --release --target x86_64-pc-windows-msvc
```

EXE Windows x64 nằm tại `target/x86_64-pc-windows-msvc/release/Dich-Tran.exe`. Workflow [M1 Windows desktop](.github/workflows/m1-desktop.yml) lưu EXE, giấy phép font, README và `build.json` ghi SHA nguồn và SHA-256 EXE. Workflow chạy cho thay đổi build liên quan trên main và có thể chạy thủ công từ Actions. Chỉ dùng artifact của đúng commit cần thử; CI xanh không thay nghiệm thu UI thực tế.

Đọc [hướng dẫn desktop](crates/desktop/README.md) để chơi, nhập thế, chấp quân/nước và kiểm tra bằng `--db <file>` riêng. Không dùng lại DB đã nâng schema với bản cũ. M1 hỗ trợ luật cơ bản, WXF 2018, CXA 2020, đồng hồ, xem kỳ phổ và đề nghị hòa theo Host. Biến thể cờ úp mới dùng ván chuẩn, không đi lại/chấp/thế/đề nghị hòa, và chưa nghiệm thu tương tác native Windows.

Probe tương thích Cino UI lịch sử có workspace riêng (0.20.0, commit `ca8974986817a0c715501740a0abcb4d4b513e18`, feature draw-gpu), không phải pin desktop/render hiện hành. Bài thử chỉ biên dịch kiểu Card, không khởi tạo GPU và chưa khóa các phụ thuộc gián tiếp của phần đồ họa. Pin thực tế của desktop/render và README được đối chiếu với Cargo.lock trong `node contracts/check.mjs`.

```powershell
cargo +stable build --manifest-path contracts/ui-probe/Cargo.toml --target x86_64-pc-windows-msvc
```

- [Ngôn ngữ thiết kế, typography và design theory Cino UI 0.20.4](docs/design-language.md) (đề xuất chờ nghiệm thu mỹ thuật).
