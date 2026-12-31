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
node web-full/bevy-scheduler-test.mjs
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

## Nền vật liệu và ánh sáng có thể tái dùng

- `src/materials.rs`: Finish/Profile (sắc tố, độ nhám, metallic, độ dày
  theo đơn vị cảnh), Motion (thời gian, độ nâng, độ lún khi tiếp xúc),
  Lighting (nguồn sáng và ánh sáng môi trường). Vân dùng seed xác định,
  không trộn hướng sáng vào màu vật liệu.
- Maps tách albedo sRGB, normal tuyến tính và roughness/metallic tuyến tính.
  Mipmap albedo được tính trong không gian ánh sáng; normal được chuẩn hóa
  lại, các kênh khác lọc tuyến tính. Các bản đồ vật liệu và mười bốn hình
  học chữ công khai được dùng chung, không nhân bản ảnh trên từng quân.
  Mực khắc nổi là mặt hình học có sắc tố đặc, không phải texture chữ
  phát sáng. Không tải thêm texture từ mạng.
- `src/board_art.rs`, `src/piece_art.rs`, `src/glyph_geometry.rs`:
  hình học bàn cố định, vật liệu, đường viền và chữ Hán riêng Dịch Trận.
  Mặt quân úp trung tính, không dùng dữ liệu bí mật hay tự phát lệnh.

Mộc có vân và phản hồi nhẹ; Thổ giữ mặt sứ/ngọc cứng, dứt; Kim dùng
độ phản xạ và dừng nhanh. Giấy mực mỏng, nhám, in không giả rãnh sâu.
Âm thanh tiếp xúc vẫn do ứng dụng phát theo vật liệu.

Ánh sáng studio: nguồn cầu trung tính bán kính 8,5 đơn vị cảnh xấp xỉ
nguồn sáng diện rộng; ánh sáng môi trường dịu và ánh sáng phản xạ,
nén vùng sáng bằng biến đổi màu không cần LUT. Không giả đây là đèn
hộp chữ nhật LTC. Ngày/đêm thay năng lượng ánh sáng và độ lấp, không
đổi căn tính vật liệu. Bóng tiếp xúc phân tích nhẹ, mềm, tập trung
dưới từng quân thay cho bản đồ bóng đổ cứng/nhiễu. Bóng toàn bàn nhỏ,
mép bàn có các lớp tạp dề thuôn, giữ nguyên kích thước mặt chơi.

Chữ Hán khắc nổi là hình học thật từ đường bao của font OFL đã ghim,
đọc bởi ttf-parser đã có trong lock. Phép chia dải theo nonzero winding
giữ các khoảng rỗng và đường bao chồng nhau; mỗi chữ có mặt trên đặc
và sườn vát hẹp nhận ánh sáng studio. Độ nổi 0,0175, độ rộng vát 0,0065
trên đơn vị cảnh (bán kính đĩa 0,416), không giả bằng rãnh lõm hay bóng
đổ 2D. Mép ngoài thân quân lượn tròn, vai mặt chỉ thay ngoài bán kính
tương đối 0,82; khoảng hở chữ giữ nguyên. Men sứ satin phi kim loại,
một vòng mực nung tối và vai màu chuyển dịu, không có sọc sáng mép
như kim loại. Vật liệu khác giữ đặc tính riêng.

Hướng tái sử dụng kế tiếp: chuẩn hóa Profile + bộ sinh Maps/Mip +
Motion + Lighting thành `cino-material-profile-v1`. Adapter Bevy,
raster và ứng dụng khác có thể cùng đọc dữ liệu thuần đã chuẩn hóa;
hệ đơn vị, camera, chữ/hoa văn vẫn thuộc ứng dụng. Hiện chưa có thư
viện chung cho hai bộ dựng, không sửa Cino UI runtime và không chia sẻ
thẩm quyền lệnh, luật, ghi ván, Host hay engine.

## Dựng theo yêu cầu và bảo vệ trải nghiệm

Winit nhận sự kiện đánh thức khi hình chiếu đã xác thực hoặc điều kiện
trình bày thay đổi. Mỗi phiên dựng có epoch; chỉ hiện ảnh GPU khi xác
nhận đúng epoch sau bước dọn khung hình. Sau đó ngủ, không vẽ liên tục.
Hình chiếu raster chính xác vẫn hiện trong lúc chờ; không dùng ảnh GPU
cũ cho trạng thái mới.

WebGL2 yếu hoặc chưa biết khả năng (kể cả software adapter) dùng bộ
dựng nhẹ trong chuyển động và lúc engine cục bộ tìm nước, sau khoảng
lặng 150 ms mới gửi cảnh tĩnh đúng epoch. WebGL2 giữ MSAA tắt, dùng FXAA
và mipmap; WebGPU giữ MSAA 4x. Không tăng độ phân giải ngầm trên thiết bị
yếu. Bộ dựng có khả năng chuyển động GPU xác nhận mỗi epoch trong 100 ms
và kiểm nhịp chuyển động mục tiêu 30 khung/giây; cảnh mới đã khởi động
có hạn 500 ms, lần đầu 30 giây. Sai epoch, quá hạn, thiết bị lỗi hay
tài nguyên sai thì tự quay về bộ dựng nhẹ. Khi ẩn rồi hiện trang, phải
xin epoch mới. Kiểm tra thiết bị khi đứng yên không gửi cảnh mới.

Số xung cleanup, thời gian xác nhận epoch và nhịp callback JavaScript
không phải FPS màn hình hoặc GPU thật. Kiểm thử phần mềm chỉ chứng
minh khung hình, hình chiếu, giao tác và đường quay về raster; chưa
nghiệm thu WebGPU runtime, GPU thật trên Windows/điện thoại, mỹ thuật
hay độ mượt chuyển động phần cứng. Giữ bộ dựng nhẹ mặc định và cho
người dùng tự bật thử Bevy, không coi đây là bản thay thế đã đạt chuẩn
mỹ thuật.
