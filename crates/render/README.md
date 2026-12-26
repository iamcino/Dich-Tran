# dt-render · M1

Bàn gỗ 9 × 10 theo concept Sở Hà Hán Giới, 32 quân nhận từ
`dt_protocol::Board`. Cino UI 0.20.0 (commit ca89749) vẽ viền sứ của
quân; tiny-skia vẽ lưới/gỗ và fontdue vẽ chữ. Nền tĩnh và 14 sprite
được cache khi kích thước không đổi. Không dùng hình mockup làm bàn cờ.
Desktop tiếp theo sử dụng winit/wgpu để đưa surface RGBA lên cửa sổ,
ưu tiên D3D12; hiện đây là bộ vẽ độc lập, chưa phải app Windows.

`BoardGeometry` nhận vùng pixel vật lý, lấy tỷ lệ DPI do shell cung cấp.
Phép đảo bàn chỉ thay hướng vẽ, không đổi tọa độ protocol. `BoardView`
nhận legal do Host cấp, highlight chọn/đích, nước cuối, focus bàn phím
và preview kéo. Không tự kiểm luật, không gửi lệnh hay thay rev.

Kiểm thử:
- `cargo +1.95.0 test --locked -p dt-render` kiểm 90 giao điểm mỗi hướng
  ở 6 scale 100/125/150/175/200/300%, không clipping quân, h2e2 = 70 → 67,
  32 quân và DT01.
- `cargo +1.95.0 run --locked -p dt-render --example preview -- <font.ttf> <dir>`
  xuất 6 ảnh preview thực từ renderer (không phải ảnh runtime DPI của Windows).
- Ảnh M1 cuối cùng và số đo GPU/p50/p95 cần lấy từ desktop thật.
