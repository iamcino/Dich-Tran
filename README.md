# Dịch Trận — Sở Hà Hán Giới

Game Cờ tướng cho Windows. M1 có bản desktop chơi cục bộ hai người trên cùng máy; M2 đã nối engine offline và ghế máy thật. Cờ úp hai người chung máy dùng góc nhìn công khai. Chưa phải bản phát hành đã nghiệm thu: cần kiểm tra trên Windows thật và duyệt mỹ thuật. Chưa hỗ trợ đấu mạng. M3 Giải thế/phân tích đang chuẩn bị giao ước, chưa có chế độ chơi thật.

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
| Rust | 1.95.0, edition 2021, resolver 2 |
| dt-protocol | 0.1.0, JSON v1 và projection cờ úp v2, phụ thuộc theo Cargo.lock |
| Cino UI | 0.20.0, draw, [commit ca89749](https://github.com/iamcino/Cino-UI/commit/ca8974986817a0c715501740a0abcb4d4b513e18) |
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

Kiểm tra tích hợp Cino UI riêng với Rust stable bằng lệnh dưới đây. Bài thử chỉ biên dịch kiểu Card, không khởi tạo GPU. Bản thử có workspace riêng, khóa commit Cino UI nhưng chưa khóa các phụ thuộc gián tiếp của phần đồ họa.

```powershell
cargo +stable build --manifest-path contracts/ui-probe/Cargo.toml --target x86_64-pc-windows-msvc
```

- [Ngôn ngữ thiết kế, typography và design theory Cino UI 0.20.4](docs/design-language.md) (đề xuất chờ nghiệm thu mỹ thuật).
