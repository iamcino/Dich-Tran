# Dịch Trận M1 · định hướng vật liệu

Bàn cờ là vật chính, không phải dashboard trang trí.

1. Hai người mở ván local đang dở hoặc tạo ván mới.
2. Họ phải thấy bàn, bên đến lượt, thời gian và trạng thái đã lưu trước.
3. Họ chọn quân/đích nhiều lần mỗi ván, xem kỳ phổ hoặc tạm dừng ít hơn.
4. Họ sợ đi sai lượt, mất nước đã lưu, hoặc mất giờ khi đóng ứng dụng.

Dùng tài liệu Cino UI đúng commit ca89749: docs/agents.md, docs/core.md,
docs/design-system.md, tools/skills/cino-ui-design và cino-ui-material;
themes/porcelain/theory.md, themes/materials/porcelain.md,
themes/materials/lacquer.md. Không sửa kit upstream.

- **Thổ + Kim / sứ:** quân cứng, men tráng bóng, chỉ một nguồn sáng phía
  trên trái, viền sáng do men, bóng tiếp xúc mềm. Chữ Hán khác nhau cho
  hai bên; mặc định cùng sứ trắng, chữ son và mực. Có tùy chọn sứ đen
  đối lập (men navy của Cino UI) chứ không giả làm hai loại quân khác
  nhau. Vệt chọn nhúng màu ngọc dưới men đến viền, không phủ đĩa phẳng.
  Không nảy, không crackle, không glow tự chạy.
- **Mộc + Kim / sơn mài và gỗ:** viền bàn là sơn mài Cino UI, lớp ánh
  vàng nằm dưới nước sơn; phần mặt gỗ có thớ chạy ngang không lặp ô,
  ánh sáng trên trái, rãnh khắc và lòng bàn. Không dùng cảnh Tết mùa vụ.
- **Khung điều khiển:** thẻ sơn mài tối, hốc đồng hồ của vật liệu, một
  nút chính nổi; nút phụ cùng chất liệu. Kỳ phổ ở ngay bên cạnh bàn.
  Dùng Cino UI core Surface cho cả Card/Well/Key, không chỉ màu và radius.
- Bàn phím có focus rõ, chữ trạng thái đi kèm màu. Xem lại dùng con trỏ
  riêng, không đổi bàn live. Không hiệu ứng lặp lúc đứng yên. Chữ Hán
  là font subset OFL mang theo bản cài, không phụ thuộc mạng.
- Khi mở preview, font body đối chiếu Linux có thể khác Segoe UI trên
  Windows; cần đo ánh sáng/tương phản từ ảnh Windows thực. Các ảnh
  headless chưa phải ảnh DPI máy thật, chưa tính GPU/frame budget.

Phản hồi Cino 04:15–04:17: dùng đúng 14 chữ truyền thống theo nguồn
Nhớ Hán Tự, và không chấp nhận skin phẳng. Bản sửa thay mặt quân phủ
màu phẳng bằng sứ thật, và thay panel/nút phẳng bằng vật liệu Cino UI.
Bản sáng/tối và lựa chọn material còn cần nghiệm thu với owner.

## Bàn giao gói mới 04:31
Đọc 00-DOC-TRUOC.md, views/04,05,08,09 trong ZIP owner giao. Giữ tiêu đề
serif, body Segoe UI khi có, Inter fallback, dùng đúng Men-Su. Pháo h2 có
11 chấm trống và đúng một vòng quanh Mã h9; không chấm h7/h8. Khi hẹp,
bảng phụ mở như ngăn kéo, giữ đồng hồ/lượt trên dải cố định và đủ 90
giao điểm ở hai hướng. Cú nhấc 90 ms, đi 180 ms, đặt 60 ms và chế độ
giảm chuyển động. Chỉ phản hồi sau Host xác nhận. Ký pháp tiếng Việt
mặc định, tọa độ tùy chọn. Bật âm thanh nếu người chơi muốn: cue
men sứ của Cino UI, không có nhạc nền. Trình đọc màn hình dùng
AccessKit/UI Automation với tên bên, quân, tọa độ, trạng thái.
