# dt-render · M1

Bàn gỗ 2.5D 9 × 10 theo concept Sở Hà Hán Giới, 32 quân nhận từ
`dt_protocol::Board`. Cino UI 0.20.0 (commit ca89749) vẽ toàn bộ bề mặt sứ của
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

### Quân chữ Hán

Theo mẫu Cino chỉ định:
[Nhớ Hán Tự](https://nhohantu.com/vi-sao-trong-co-tuong-ten-goi-cua-cac-quan-ben-xanh-va-do-giong-nhau-nhung-cach-viet-lai-tuong-doi-khac-nhau).
Đỏ 帥仕相傌俥炮兵; Đen 將士象馬車砲卒. Bàn dùng 楚河 / 漢界.
Dùng subset 18 ký tự Noto Serif CJK TC Bold, đổi tên Dich Tran Han Pieces
Bold, 15 KB, kèm OFL. Không tải font khi chơi, không phụ thuộc font Hán
được cài trên máy. Mã piece và luật protocol giữ nguyên.

### Vật liệu theo phản hồi owner

Xem `docs/design-m1.md`. Bàn gỗ khắc trong khung sơn mài, quân render
toàn bộ men sứ; trạng thái chọn là màu nằm dưới men thay vì đĩa phẳng
đắp lên. Ngăn kéo preview và các hốc đồng hồ, nút sử dụng Card/Well/Key
của Cino UI. Có mặc định truyền thống sứ trắng chữ son/mực và lựa chọn
sứ đen tương phản. `preview <font> <dir> 100 [dark]` xuất ảnh kiểm nhanh.
Đây là vật liệu vẽ thực từ lõi Cino UI, chưa được duyệt thiết kế/Windows.

### Ca mẫu 00-DOC-TRUOC
Renderer độc lập kiểm đúng 11 đích trống của Pháo h2 và một đích bắt
Mã h9, vẽ vòng riêng ngoài quân ở đích bắt, không chấm h7/h8. Viền và
dấu góc khi chọn, mark Tướng đang bị chiếu, dấu góc nước cuối, bóng khi
nhấc, và sprite di chuyển theo thông số do desktop cấp. Preview tái tạo
DT01 rev 0 chọn h2; UI/Host còn được nghiệm thu ở PR tích hợp #9.


### 2.5D và tương tác vật liệu
Phép chiếu phối cảnh và hàm nghịch đảo dùng chung cho render/hit test.
Phím mũi tên đi đúng một giao điểm qua `BoardGeometry::neighbor`, không
phụ thuộc pitch nhìn thấy. `MaterialResponse` truyền lực, độ lan men và
tọa độ điểm chạm thực đến Cino core; cache nền và quân đứng yên, có
shadow và độ sâu khi nhấc/đặt. Preview Duel đặt bàn ở chính giữa.
