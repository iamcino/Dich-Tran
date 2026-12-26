# Dịch Trận — Sở Hà Hán Giới

Game Cờ tướng cho Windows. Dự án đang ở M0, giai đoạn thống nhất giao thức. Chưa có bản chơi được.

## Bắt đầu

- [Phân công và mốc tích hợp](docs/teams.md)
- [Giao ước v1 dự thảo](contracts/README.md)
- [Kế hoạch engine](docs/Dich-Tran-Engine.md)
- [Phiếu giao việc](docs/work/)

Chạy từ thư mục gốc với Node.js 18 trở lên để kiểm tra dữ liệu mẫu.

```sh
node contracts/check.mjs
```

Đội A quản lý giao thức, phiên bản và cấu hình workspace. Các đội gửi thay đổi trên nhánh riêng theo phiếu giao việc.

## Bản quyền

Dự án bảo lưu quyền theo [LICENSE](LICENSE). Liên hệ chủ sở hữu trước khi sử dụng lại ngoài phạm vi pháp luật và điều khoản GitHub cho phép.

## M0 · Đội A

| Thành phần | Mốc tương thích |
|---|---|
| Windows x64 | x86_64-pc-windows-msvc, Visual Studio Build Tools với C++ và Windows SDK |
| Rust | 1.95.0, edition 2021, resolver 2 |
| dt-protocol | 0.1.0, JSON v1, phụ thuộc theo Cargo.lock |
| Cino UI | 0.20.0, draw-gpu, [commit ca89749](https://github.com/iamcino/Cino-UI/commit/ca8974986817a0c715501740a0abcb4d4b513e18) |
| Node | 18+ cho kiểm tra mẫu JSON độc lập |

Trong PowerShell tại gốc dự án, sau khi cài rustup và công cụ MSVC:

```powershell
rustup toolchain install 1.95.0 --profile minimal --component clippy,rustfmt
cargo +1.95.0 fmt --all --check
cargo +1.95.0 clippy --locked --workspace --all-targets -- -D warnings
cargo +1.95.0 test --locked --workspace
cargo +1.95.0 build --locked --workspace --release --target x86_64-pc-windows-msvc
```

M0 tạo thư viện, chưa tạo game .exe. Kiểm tra tích hợp Cino UI riêng với Rust stable bằng lệnh dưới đây. Bài thử chỉ biên dịch kiểu Card, không khởi tạo GPU. Bản thử có workspace riêng, khóa commit Cino UI nhưng chưa khóa các phụ thuộc gián tiếp của phần đồ họa.

```powershell
cargo +stable build --manifest-path contracts/ui-probe/Cargo.toml --target x86_64-pc-windows-msvc
```
