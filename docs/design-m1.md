# Dịch Trận M1 · định hướng vật liệu

Bàn cờ là vật chính, không phải dashboard trang trí.

1. Hai người mở ván local đang dở hoặc tạo ván mới.
2. Họ phải thấy bàn, bên đến lượt, thời gian và trạng thái đã lưu trước.
3. Họ chọn quân/đích nhiều lần mỗi ván, xem kỳ phổ hoặc tạm dừng ít hơn.
4. Họ sợ đi sai lượt, mất nước đã lưu, hoặc mất giờ khi đóng ứng dụng.

Bản M1 gốc dùng Cino UI ca89749; chuẩn cập nhật theo [ngôn ngữ thiết kế](design-language.md) (0.20.4, cc66cef): docs/agents.md, docs/core.md,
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
  nút chính nổi; nút phụ cùng chất liệu. Kỳ phổ mở trong ngăn kéo, không làm bàn dịch khỏi trung tâm.
  Dùng Cino UI core Surface cho cả Card/Well/Key, không chỉ màu và radius.
- Bàn phím có focus rõ, chữ trạng thái đi kèm màu. Xem lại dùng con trỏ
  riêng, không đổi bàn live. Không hiệu ứng lặp lúc đứng yên. Chữ Hán
  là font subset OFL mang theo bản cài, không phụ thuộc mạng.
- Typography cập nhật dùng font subset tĩnh đi kèm, thống nhất Windows/Linux. Cần đo ánh sáng/tương phản từ ảnh Windows thực. Các ảnh
  headless chưa phải ảnh DPI máy thật, chưa tính GPU/frame budget.

Phản hồi Cino 04:15–04:17: dùng đúng 14 chữ truyền thống theo nguồn
Nhớ Hán Tự, và không chấp nhận skin phẳng. Bản sửa thay mặt quân phủ
màu phẳng bằng sứ thật, và thay panel/nút phẳng bằng vật liệu Cino UI.
Bản sáng/tối và lựa chọn material còn cần nghiệm thu với owner.

## Bàn giao gói mới 04:31
Đọc 00-DOC-TRUOC.md, views/04,05,08,09 trong ZIP owner giao. Giữ tiêu đề
serif, dùng đúng Men-Su. Body Segoe UI/Inter trước đây được thay theo đề xuất Thư Tịch/Hán Khải ở design-language.md. Pháo h2 có
11 chấm trống và đúng một vòng quanh Mã h9; không chấm h7/h8. Duel dùng bảng phụ dạng ngăn kéo ở mọi kích thước, đồng hồ hai đầu bàn và đủ 90 giao điểm ở hai hướng. Cú nhấc 90 ms, đi 180 ms, đặt 60 ms và chế độ
giảm chuyển động. Chỉ phản hồi sau Host xác nhận. Ký pháp tiếng Việt
mặc định, tọa độ tùy chọn. Âm thanh vật liệu bật mặc định, có tùy chọn tắt; không có nhạc nền. Trình đọc màn hình dùng
AccessKit/UI Automation với tên bên, quân, tọa độ, trạng thái.


## Cino 04:53–04:58: Duel 2.5D và tương tác vật lý

Yêu cầu này thay thế layout bàn trái/panel phải và các preview trước đó.
Bàn cờ là tâm hình học của Duel ở mọi tỷ lệ; đồng hồ hai người nằm hai
đầu bàn. Kỳ phổ/luật/hiển thị là ngăn kéo phủ bên, không làm đổi tâm.
Khi lật bàn, hai đồng hồ đổi phía theo quân. Bàn gỗ sơn mài nhìn từ
góc thấp: cạnh xa thu hẹp, mặt bảng và 90 giao điểm cùng phép chiếu;
ánh sáng trên trái; bề dày gỗ thật, quân sứ có thành men và bóng tiếp
xúc trên mặt gỗ. Bóng rời khỏi quân và mềm đi khi nhấc.

- Nhấn sứ: 60 ms. Vệt màu men bắt đầu tại đúng điểm chạm, 190 ms lan
  dưới men; thả/tắt 170 ms. Không scale nảy; lực nhấn làm quân hạ
  nhẹ, vùng phản chiếu thay đổi theo pose Cino core.
- Nút sơn mài: 60 ms nén; đánh bóng ánh sáng tại điểm chạm đến 420 ms;
  trở về sau 170 ms. Card/well và vật thể bất động giữ cache.
- Nhấc/kéo/đặt: hình chiếu giao điểm và vật thể riêng, bóng chiếu lên
  bàn. 90 ms nhấc, hành trình 180 ms (bấm đích), 60 ms hạ. Cue âm
  thanh chạm/lift/drop theo vật liệu Cino; khi chạm bàn, trộn cộng hưởng
  men sứ với sơn mài/gỗ. Nút dùng âm sơn mài, có công tắc tắt tiếng.
- Nhịp render chỉ tiếp tục khi có tương tác/chuyển tiếp; giảm chuyển
  động áp dụng ngay. Không thay luật hay trạng thái Host từ renderer.

Test desktop xuất chuỗi ảnh theo pose/thời điểm điều khiển và WAV chính
của ứng dụng khi đặt DT_RENDER_EVIDENCE_DIR; đây là kiểm chứng renderer,
không phải video quay Windows hoặc số liệu FPS. Cần nghiệm thu gói CI
Windows đúng commit trên máy thật.
