# Dịch Trận · bộ dựng GPU 2.5D thử nghiệm

Bộ dựng Bevy 0.20.1 / wgpu 30.0.2 là lớp trình bày tùy chọn, không thay
Rust Rules, Host, engine trên thiết bị hay thẩm quyền xử lý lệnh. Hình chiếu
đã xác thực chứa 90 ô, đích hợp lệ, khay quân công khai, vật liệu và góc nhìn.
Quân úp trước khi lật luôn trung tính. Không truyền bí mật người chơi.
Máy quay cố định, tọa độ khớp dt_hit; màn chỉnh thế/xem lại dùng renderer nhẹ.

Mặc định dùng renderer nhẹ. Trong ván, chọn Hình thức → Hiển thị →
Bevy 2.5D thử nghiệm để tải một gói GPU. WebGPU khi có adapter tương thích,
WebGL2 là phương án phụ. Nếu mất thiết bị, sai tài nguyên, không khớp hình
chiếu hoặc tốc độ thấp, tự trở về renderer nhẹ, giữ nguyên ván. Không có
tải GPU ở menu; không xem SwiftShader là bằng chứng tốc độ GPU thật.

## Build và kiểm thử

Bộ dựng GPU dùng Rust 1.101.0 và wasm-bindgen-cli 0.2.131; các thành phần
khác giữ Rust 1.95.0.
```sh
rustup toolchain install 1.101.0 --profile minimal --target wasm32-unknown-unknown
cargo +1.101.0 install wasm-bindgen-cli --version 0.2.131 --locked
DT_WEB_BEVY=1 node web-full/build.mjs
```
Release mặc định tối ưu cấp 2, không LTO/debug symbols. DT_BEVY_PROFILE=dev
chỉ để thử nhanh, không đóng gói để bàn giao. Gói kèm HEAD, SHA-256 từng
payload nén/giải nén, JS, và toàn bộ notice phụ thuộc runtime được chọn.

```sh
node web-full/bevy-projection-test.mjs
cd web-full
npm ci --ignore-scripts
CHROME=/path/to/chrome node bevy-browser-smoke.mjs /path/to/cino-host /tmp/dt-bevy-evidence
```

Kiểm tra trên thiết bị thật trước thay mặc định: Android, iOS/Safari,
Windows; độ tương phản, vật liệu, tốc độ và chức năng. Software adapter
chỉ xác nhận có khung hình thật và đường fallback, không xác nhận FPS.

## Phục vụ tài nguyên

HTTPS cho crypto/WebGPU. GPU gzip là file nén mà ứng dụng tự giải nén
(DecompressionStream); phục vụ application/gzip hoặc octet-stream, không
đặt Content-Encoding: gzip, không tự giải nén trong reverse proxy/CDN.
Giữ đầy đủ manifest, hai biến thể, JS glue và thư mục third-party.
Cache immutable chỉ cho payload có mã SHA trong tên; manifest và JS no-cache.

## Giấy phép

Phần tích hợp riêng của dự án tuân giấy phép dự án. Bevy và thư viện được
phân phối theo notice gốc đi cùng gói. Font HanKai giữ nguyên OFL, không
thay nội dung giấy phép. Cargo metadata theo đúng target và hai bộ feature
định danh phụ thuộc runtime; với crate không đóng gói notice trong registry,
dùng bản gốc tại git commit nguồn đã ghi. Không thay giấy phép của chúng.
