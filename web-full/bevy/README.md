# Dịch Trận · bộ dựng GPU 2.5D thử nghiệm

Bộ dựng Bevy 0.20.1 / wgpu 30.0.2 là lớp trình bày tùy chọn, không thay
Rust Rules, Host, engine trên thiết bị hay thẩm quyền xử lý lệnh. Hình chiếu
đã xác thực chứa 90 ô, đích hợp lệ, khay quân công khai, vật liệu và góc nhìn.
Quân úp trước khi lật luôn trung tính. Không truyền bí mật người chơi.
Máy quay cố định, tọa độ khớp dt_hit; màn chỉnh thế/xem lại dùng renderer nhẹ.
Hình chiếu 2.5D theo giao ước raster gốc: tâm giao điểm, ellipse mặt quân
với tỷ lệ 0,78 độc lập độ nghiêng bàn, độ nâng mặt 0,112 đơn vị theo hàng,
độ dày thành theo vật liệu, khay quân ăn theo đúng hình chữ nhật và ô thích
ứng. Chỉ hình học trình bày được hiệu chỉnh, không đổi điểm nhận bấm quân.
Độ nổi nét chữ riêng với độ dày thành quân, giữ hình học nổi thật.

Mặc định dùng renderer nhẹ. Trong ván, chọn Hình thức → Hiển thị →
Bevy 2.5D thử nghiệm để tải một gói GPU. WebGPU khi có adapter tương thích,
WebGL2 là phương án phụ. Nếu mất thiết bị, sai tài nguyên, không khớp hình
chiếu hoặc tốc độ thấp, tự trở về renderer nhẹ, giữ nguyên ván. Không có
tải GPU ở menu; không xem SwiftShader là bằng chứng tốc độ GPU thật.

## Bảo toàn mỹ thuật gốc trên Web

Web dùng hai lớp trình bày cùng kích thước pixel. Lớp nền tĩnh gọi thẳng
`BoardPainter::paint_material_frame` và `paint_capture_drawer` từ raster đã
nghiệm thu, qua giao ước `dt_material_frame(w,h,compact,material)`. Nền chứa
mặt bàn, vân, nét rãnh, thành bàn, chân/bóng bàn và **khay rỗng**. Không có
quân, lịch sử, dấu chọn, danh tính, lệnh hoặc dữ liệu phiên chơi trong API.
Nền là Canvas 2D xác định theo cùng kích thước với raster; giữ đúng đường
hiển thị `Canvas::rgba`/`putImageData` của bản Web gốc, không giải mã alpha
hay sRGB lần nữa vào texture GPU. Nền được giữ trong cache một kích thước và
vật liệu, không dựng lại theo lượt đi hoặc khi đứng yên. Sai phiên bản API,
không có nền hoặc sai backing thì bộ dựng GPU không được hiện. Bản raster
mặc định không gọi export mới.

Lớp Bevy trong suốt dựng quân bằng mesh, chiều sâu, nét chữ nổi, dấu tương
tác và chuyển động; nền bàn và khay rỗng dùng lại mỹ thuật 2.5D gốc. Riêng
quân sứ đang đứng yên trên Web dùng cache GPU-local mô tả bên dưới.
Không chụp/copy hình bàn đang chơi để giả khung hình GPU. Native prototype
vẫn có mesh bàn riêng, chưa nghiệm thu thị giác hoặc GPU thật.

### Khử răng cưa 2D trên màu và độ nổi 3D

- Nét sứ dùng đường bao nonzero winding của font gốc; tích phân khoảng phủ
  ngang và tám mẫu dọc cho hai mặt nạ 256 × 256, trên hai lưới lồi liên tục
  ở đúng chiều cao hình học. Vai bo nổi thật, bóng chữ cục bộ và sắc tố
  giữ nguyên. Không dùng khe ghép dải tam giác mảnh làm biên nét.
- `tile_cache.rs` tạo render target GPU 2× cho từng quân sứ công khai,
  từ chính mesh, men, chữ nổi, đèn và bóng chữ hiện tại. Camera và tọa độ
  giữ nguyên hình chiếu cố định, đưa tâm ảnh và pha pixel vào cache key.
  Bóng tiếp xúc với mặt bàn vẫn là lớp riêng, không nướng vào ảnh màu quân.
  Khử răng cưa bình phương cạnh theo chính đường bao mesh đã chiếu 2D
  qua Tiny-Skia 0.12.0, fill rule winding, anti_alias=true như painter gốc.
  Shader `tile_resolve.wesl` đọc bốn mẫu màu thực trong đúng pixel, gộp
  premultiplied tuyến tính, dùng alpha phủ biên từ Tiny-Skia. Không nội suy
  màu từ pixel hàng xóm, không blur toàn bảng, không chiếu sáng lần hai.
  Texture lưu GPU; không readback ảnh qua CPU trong đường trình bày.
- Chỉ cache quân sứ đứng yên, không chọn quân, không khay. Mỗi key gồm mã
  công khai (±8 luôn là mặt úp trung tính), hình chiếu/kích thước, ngày/đêm
  và pha pixel. Không đọc danh tính quân chưa lật, không trộn dữ liệu luật
  hoặc ván vào texture. Vật liệu khác, chuyển động và khay quân giữ đường
  mesh hiện tại; WebGL2 yếu vẫn dùng raster trong chọn/đi quân.
- Tối đa 40 key LRU, 24 MiB dữ liệu ảnh màu/mặt nạ nguồn; tối đa bốn
  camera/mảnh đang tạo mỗi lần dựng. Texture MSAA tạm có chi phí riêng,
  không phải số RAM/VRAM đo trên máy người dùng. Camera/mảnh đang tạo
  hủy khi cảnh mới đến; chỉ dựng key còn thiếu, không dựng lại mỗi lượt
  hay khi đứng yên. Hình chiếu mới hoặc đổi đèn tạo lại các key cần thiết.
- Xác nhận cảnh thông thường không bị chặn bởi cache mỹ thuật. Rust chỉ
  xác nhận quality epoch sau cleanup render target đúng kích thước, đủ
  mesh/quads hiện diện trong render phase đã xếp hàng và pipeline sẵn sàng.
  Nếu toàn bộ key còn thiếu vừa lô cuối (tối đa bốn), camera tile được
  xếp trước camera bảng trong cùng lượt dựng; chỉ xác nhận sau cleanup
  của cả hai lượt. Điều này không buộc chờ thêm một RAF riêng sau tile.
  Giao ước lớp vật liệu v2 yêu cầu export trạng thái quality; loader mới
  vẫn đọc v1 cũ, loader cũ từ chối v2 trước khi bật renderer.
  JS giữ raster đúng trạng thái
  cho tới đúng quality epoch đã dựng; chọn quân/đổi cảnh hủy chờ. Thời hạn
  riêng tối đa 6 giây cho cache lạnh, 2 giây nếu ít key thiếu, bắt đầu sau
  core ack. Hỏng/quá hạn thì giữ raster, không lặp lại tạo cache cùng
  profile đã hỏng trong phiên. Các thời hạn surface/resize/cảnh/chuyển
  động không đổi. Không chặn đầu vào, luật hay Worker tìm nước.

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
  không trộn hướng sáng vào màu PBR. Men sứ Web dùng phong cách ánh sáng
  đã vẽ của nguồn gốc như mô tả bên dưới.
- Maps tách albedo sRGB, normal tuyến tính và roughness/metallic tuyến tính.
  Mipmap albedo được tính trong không gian ánh sáng; normal được chuẩn hóa
  lại, các kênh khác lọc tuyến tính. Các bản đồ vật liệu và mười bốn hình
  học chữ công khai được dùng chung, không nhân bản ảnh trên từng quân.
  Mực chạm nổi giữ sắc tố và chiều cao hình học, không phải texture chữ
  phát sáng. Riêng men sứ, bề mặt và sườn chữ có phản quang cục bộ theo
  đúng đường bao/normal của hình học, cùng mặt nạ bóng tiếp xúc mềm
  160×160 dùng chung theo chữ công khai, tạo một lần khi dựng renderer.
  Men sứ dùng `src/heritage_porcelain.rs` với vật liệu đã bao hàm
  ánh sáng studio của Cino UI 0.20.4 (`cc66ceff`) và `paint_ceramic_wall` /
  `piece_sprite` gốc. Đây là màu mỹ thuật phụ thuộc góc nhìn cố định, không
  phải albedo PBR. Đảo biến đổi màu Bevy hiện hành theo từng texel để không
  chiếu sáng hai lần; không đổi exposure toàn cảnh. `build.rs` tạo bốn
  bảng mip sRGB 192→1 xác định: gộp màu đã vẽ rồi mới đảo tone-map, nhúng
  vào bundle WASM. Không tải thêm texture từ mạng hay tính bake khi mở ván.
  Các atlas sắc tố thân sứ đặc 100%; mesh động dùng MSAA, quân sứ tĩnh Web dùng phủ biên riêng như trên. Không giải mã alpha hai lần.
- `src/board_art.rs`, `src/piece_art.rs`, `src/glyph_geometry.rs`:
  hình học bàn cố định, vật liệu, đường viền và chữ Hán riêng Dịch Trận.
  Mặt quân úp trung tính, không dùng dữ liệu bí mật hay tự phát lệnh.

Mộc có vân và phản hồi nhẹ; Thổ giữ mặt sứ/ngọc cứng, dứt; Kim dùng
độ phản xạ và dừng nhanh. Giấy mực mỏng, nhám, in không giả rãnh sâu.
Âm thanh tiếp xúc vẫn do ứng dụng phát theo vật liệu.

Ánh sáng studio: nguồn cầu trung tính bán kính 8,5 đơn vị cảnh xấp xỉ
nguồn sáng diện rộng; ánh sáng môi trường dịu và ánh sáng phản xạ,
nén vùng sáng bằng biến đổi màu không cần LUT. Không giả đây là đèn
hộp chữ nhật LTC. Ngày/đêm thay năng lượng ánh sáng và độ lấp cho hình học PBR, không
đổi căn tính vật liệu; men sứ và nền đã vẽ giữ mỹ thuật gốc dưới đèn
định hướng cố định như raster. Bóng tiếp xúc phân tích nhẹ, mềm, tập trung
dưới từng quân thay cho bản đồ bóng đổ cứng/nhiễu. Bóng toàn bàn, mép và tạp dề Web lấy đúng từ painter gốc, giữ nguyên
kích thước mặt chơi.

Chữ Hán khắc nổi là hình học thật từ đường bao của font OFL đã ghim,
đọc bởi ttf-parser đã có trong lock. Nonzero winding giữ khoảng rỗng và
đường bao chồng nhau; vai bo hai đoạn có độ nổi thật 0,030 trên đơn vị
cảnh (bán kính đĩa 0,416). Men sứ dùng mặt phủ liên tục; vật liệu còn lại
giữ mesh chia dải. Mặt trên lùi vào tối đa 0,009 theo khoảng hở nét; vai giữa đi
đúng đường bao gốc, chân chỉ mở ra 0,0025. Đo kiểm 14 chữ Hán cho
mặt trên giữ 74,1–81,4% diện tích nét gốc, không có điểm ảnh mẫu vượt
đường bao gốc. Phản quang men ở vai phía nguồn studio dựa trên normal
thật; nền mực đặc bên trong giữ sắc tố, bóng tiếp xúc mềm lấy từ chính
đường bao, không dùng shadow-map toàn cảnh. Không hiện bóng chữ của quân
úp chưa lật hay quân ăn trong khay. Mép ngoài thân quân lượn tròn, vai
mặt chỉ thay ngoài bán kính tương đối 0,82; khoảng hở chữ giữ nguyên.
Men sứ satin phi kim loại,
một vòng mực nung tối và vai màu chuyển dịu, không có sọc sáng mép
như kim loại. Vật liệu khác giữ đặc tính riêng.

Hướng tái sử dụng kế tiếp: chuẩn hóa Profile + bộ sinh Maps/Mip +
Motion + Lighting thành `cino-material-profile-v1`. Adapter Bevy,
raster và ứng dụng khác có thể cùng đọc dữ liệu thuần đã chuẩn hóa;
hệ đơn vị, camera, chữ/hoa văn vẫn thuộc ứng dụng. Nền vật liệu đã có API thuần dùng lại `dt-render`; các profile PBR chưa
thành thư viện chung. Không sửa Cino UI runtime và không chia sẻ
thẩm quyền lệnh, luật, ghi ván, Host hay engine.

## Dựng theo yêu cầu và bảo vệ trải nghiệm

Winit nhận sự kiện đánh thức khi hình chiếu đã xác thực hoặc điều kiện
trình bày thay đổi. Khởi tạo gửi một redraw thật, mỗi update cần khung
tiếp theo chỉ gửi một RequestRedraw; không dùng timer tự hủy RAF đang
chờ. Khi chuẩn bị surface không hoạt động, nhận sự kiện window thật và
probe giới hạn từ JS. Mỗi phiên dựng có epoch; chỉ hiện ảnh GPU khi xác
nhận đúng epoch sau bước dọn khung hình. Sau đó ngủ, không vẽ liên tục.
Hình chiếu raster chính xác vẫn hiện trong lúc chờ; không dùng ảnh GPU
cũ cho trạng thái mới.

WebGL2 yếu hoặc chưa biết khả năng (kể cả software adapter) dùng bộ
dựng nhẹ từ lúc chọn quân, trong chuyển động và lúc engine cục bộ tìm nước,
sau khoảng lặng 150 ms (300 ms khi backing vượt 350.000 pixel) mới gửi cảnh
tĩnh không còn quân được chọn đúng epoch. Cả WebGL2 và WebGPU dùng MSAA 4x cho mesh; riêng cache sứ tĩnh thêm lấy mẫu 2× trên tile và phủ biên Tiny-Skia, không tăng backing toàn bảng.
Độ phân giải backing GPU và nền vật liệu khớp tuyệt đối backing raster được gói hình chiếu
cấp (DPR giới hạn 1,7 và tối đa 1440 × 1440). Lớp GPU độc lập bố cục nhận
kích thước content box theo số pixel thực mà Winit quan sát, rồi khớp kích
thước nhìn thấy bằng transform; không thay đổi canvas nhận bấm hay tọa độ
chuột/chạm. Khi đổi kích thước hoặc DPR, chỉ hiện raster đúng trạng thái
trong lúc chờ xác nhận backing mới; có hạn riêng 2 giây cho việc cấp lại
surface. Tách chuẩn bị backing bằng epoch không hoạt động (tối đa 2 giây,
không tính là khung hình) khỏi lần dựng xác nhận resize (2 giây); chỉ gửi
lần dựng khi canvas GPU đã đúng backing. Raster vẫn chơi được trong cả
hai bước; chỉ xác nhận đúng epoch hiện hành mới xóa trạng thái resize.
Không nới thời hạn chuyển động hay cảnh thường. Khi DPR đổi mà trình duyệt không
phát sự kiện, lần kiểm tra thiết bị đứng yên kế tiếp phát hiện và xin lại
epoch; không dựng liên tục khi không đổi. Bộ dựng có khả năng chuyển động GPU xác nhận mỗi epoch trong 100 ms
và kiểm nhịp chuyển động mục tiêu 30 khung/giây; cảnh mới đã khởi động
có hạn 500 ms, lần đầu 30 giây. Sai epoch, quá hạn, thiết bị lỗi hay
tài nguyên sai thì tự quay về bộ dựng nhẹ. Khi ẩn rồi hiện trang, phải
xin epoch mới. Kiểm tra thiết bị khi đứng yên không gửi cảnh mới.

Số xung cleanup, thời gian xác nhận epoch và nhịp callback JavaScript
không phải FPS màn hình hoặc GPU thật. Kiểm thử phần mềm chỉ chứng
minh khung hình, hình chiếu, giao tác và đường quay về raster; chưa
nghiệm thu WebGPU runtime, GPU thật trên Windows/điện thoại hay độ mượt
chuyển động phần cứng. Nền mỹ thuật Web dùng đúng raster cũ; quân mesh
có độ nổi thật và vẫn phải được người dùng đánh giá riêng. Giữ bộ dựng
nhẹ mặc định và cho người dùng tự bật thử Bevy.

### Kiểm tra khả năng phần cứng (E2)

Bevy chỉ tải khi trình duyệt xác nhận bộ dựng phần cứng phù hợp. Bộ dựng phần mềm đã biết (SwiftShader, llvmpipe, lavapipe, Microsoft Basic Render Driver/WARP và các tín hiệu tương tự), hoặc khả năng không xác định, giữ bản nhẹ và hiện lý do; không tải WASM Bevy, không thu thập danh tính GPU. Worker một lần kiểm tra OffscreenCanvas/WebGPU trong tối đa 5 giây, giữ kết quả thô chỉ trong phiên trang rồi tự kết thúc; không tạo ngữ cảnh dò GPU trên luồng giao diện. Kiểm tra nội bộ GL phần mềm chỉ dùng tuyến thử nghiệm của trình duyệt ngoài mã sản phẩm; đây không phải nghiệm thu GPU thật.

Bản sao Cino UI được ghim trong `web-qa/static/cino-material/material.js` giữ nguyên công thức lens 132×74 và thiết kế; Dịch Trận chỉ dùng ngữ cảnh 2D đọc lại từ CPU cho bitmap đầu ra `toDataURL` để không chặn bộ dựng GPU dùng chung. Không sửa repo Cino UI.
