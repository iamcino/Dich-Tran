# Renderer cờ úp · chuẩn bị M2+

Phần này chỉ là renderer chuẩn bị cho giao ước cờ úp v2, không đăng ký
kiểu ván trong desktop M1. Không giả lập Host, nước hợp lệ, danh tính quân
ẩn, lịch sử hay kết quả.

- `BoardPainter::paint_co_up` nhận `BoardView<CoUpBoard>` đã chiếu theo
  quyền người xem. V1 vẫn dùng `BoardPainter::paint` và `Board`.
- Mã ±8 dùng đúng hai sprite mặt úp theo màu phe. Men, dấu tròn trung tính,
  bóng tiếp xúc, chạm/nhấn, chọn và kéo thả dùng cùng vật liệu sứ; không
  dùng danh tính bí mật để tạo glyph, seed, texture hoặc hình học.
- Khi nhận ply thật mà Host đã công khai `revealed`, tạo
  `CoUpFlip::from_committed_ply`. Renderer đối chiếu ô đích và chữ đã
  công khai trong board hiện tại. Nếu đang phát animation đi quân thì
  quân vẫn úp trong lúc di chuyển; sau khi đến đích dùng progress 0..1
  trong animation lật riêng. Nửa đầu vẫn úp, nửa sau mới vẽ mặt chữ.
  Không truyền kết quả bốc quân riêng cho renderer.
- Không tạo animation từ việc xem lại lịch sử, reconnect hoặc ván khác;
  desktop phải ràng buộc animation vào đúng match/rev/ply mới. Kỳ phổ,
  số quân chưa biết và khay quân bị bắt sẽ đọc projection v2, không đọc
  journal. Âm thanh lật sứ sẽ chạy khi desktop nhận ply đã commit thực tế,
  không dùng âm thanh để tiết lộ quân bị bắt úp.

Chạy bằng fixture công khai:
```sh
cargo run --locked -p dt-render --example co_up_preview -- ./co-up-preview
cargo test --locked -p dt-render
```
Ảnh preview là từ mã renderer, không phải ảnh game cờ úp đã chạy trên Windows.

## Accessibility desktop trước khi nối Host
`dt_desktop::co_up_accessibility` là adapter riêng, chưa gắn vào cửa sổ M1.
Nó nhận đúng `CoUpBoard` / `CoUpSnapshot` đã chiếu, không nhận quân bí mật,
và phát 90 mô tả ô theo chính hình chiếu bàn. Ô ±8 chỉ nói “Đỏ/Đen Quân úp”,
tọa độ, trạng thái chọn/đích nếu có. Tọa độ và focus không đổi khi đảo bàn.
`live_squares` chỉ bật tương tác từ quyền do desktop nhận từ Host và ván active;
`read_only_squares` không giữ đích hợp lệ hay thao tác từ ván live.

`RevealAnnouncements` nhận snapshot đã validate với nguồn giao nhận do desktop
quyết định: Baseline khi mở/reconnect/đổi viewer; Live với commit liền kề;
LiveWhileReviewing khi cập nhật live trong lúc đang xem kỳ phổ; Review với
bàn lịch sử. Chỉ Live liền kề trên cùng match/viewer mới phát cue lật công khai
một lần; không phát khi bắt kịp nhiều rev, trễ, trùng, mở lại, review hay chỉ
đổi trạng thái. Không đọc danh tính quân bị bắt úp từ cue. Sau khi B tích hợp,
AccessKit dùng `SquareAccess` để tạo node/focus; cue hợp lệ mới phát lời thông
báo, hiệu ứng lật và âm sứ (nếu bật) sau khi `matches_snapshot` xác nhận đúng match/viewer/rev/ply. Chưa có Windows UIA cờ úp
thật, không coi fixture là nghiệm thu chế độ chơi.

## Nối model với Host thật (đội A, dựa trên PR #22)
`dt_desktop::co_up_model::CoUpSession` nhận cùng `&Host` với ván thường,
không mở SQLite worker thứ hai. Tạo ván local giữ cả hai ghế, luôn yêu cầu
`Viewer::Public`, không xin góc nhìn riêng dù Host cho phép. Chọn/kéo thả
chỉ theo legal moves, lệnh v1 đúng rev nhận từ Host; nếu bị từ chối thì đọc
lại public baseline, không tự gửi lại hay phát hiệu ứng sai nước. UI không
cung cấp đi lại hoặc đề nghị hòa trong biến thể này. Kỳ phổ lấy prefix các
nước đã lọc, không đọc nhật ký riêng, không bốc lại danh tính. Khi xem lại
không gửi lệnh. Mở lại ván/dừng/tiếp tục/xin thua theo chính Host.

Đã có test tích hợp Host/SQLite thật cho hai nước lật và ăn úp, công khai
không lộ quân được ăn dù cùng danh tính có thể xin góc nhìn riêng, xem lại,
reopen giữ quân đã ghi, va chạm ID ván thường, từ chối rev cũ. Adapter không tự tạo chế độ giả. App đã nối bộ luật Cờ úp vào màn hình hai
người cùng máy, dùng cùng Host, bố cục bàn trung tâm và kỳ phổ công khai.
Nước đi đã commit hoạt hóa transit rồi lật mặt; giảm chuyển động hiện ngay
mặt đã công khai; thông báo trợ năng và âm thanh chỉ theo đúng cue
match/viewer/rev/ply. Chuyển sang kỳ phổ/mở lại/đổi ván không phát lại.
Fixture App render trực tiếp từ Host/SQLite thật; chưa nghiệm thu native Windows.
