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
