# Dịch Trận · Ngôn ngữ thiết kế và design theory

**Bản đề xuất cập nhật 27/12/2026 — chờ Cino duyệt mỹ thuật.** Chuẩn nền:
[Cino UI 0.20.3 / 994a9ef](https://github.com/iamcino/Cino-UI/tree/994a9eff88ad2bd1b58c54314a4214e14d720efe).
Đối chiếu DESIGN.md, design-system.md, themes/{porcelain,tet}/theory.md,
themes/materials/{porcelain,lacquer}.md và skill motion. Các quyết định
owner về bàn cờ trung tâm, 2.5D, quân đẹp/nổi bật, vật lý, ánh sáng và âm
thanh là yêu cầu sản phẩm; không thay bằng skin Windows thông thường.
Cino UI lo nền và vật liệu; Dịch Trận quyết định bố cục nghiệp vụ và chữ.

## Câu chuyện: một bàn cờ cổ, một cuộc đối trí hiện tại

Không phải dashboard, không phải bàn casino, không phải tranh nền phong
cảnh. Khi vào ván bàn cờ là vật chính; trang thư viện mang tinh thần một
tập kỳ phổ, mỗi thẻ là một thế cờ thật. Hai bên phân biệt bằng chữ Hán
đúng vai, son và mực, không dựa vào màu đơn độc. Một nguồn sáng trên trái,
tĩnh và có chiều sâu; giữ logo Men-Su và bản sắc Việt, không lấy cảnh Tết.

## Hành → vật liệu → phản hồi (vật lý thắng hành)

| Phần | Hành chủ/phụ | Điều có thật và phản hồi |
|---|---|---|
| Quân sứ | Thổ + Kim | Cứng và nặng, sáng ở viền men, bóng tiếp xúc; màu/son dưới men, chạm ngắn 60 ms, không nảy; 190 ms chọn và 170 ms trả về như sứ Cino. Âm ngắn, có ngân nhẹ. |
| Bàn gỗ sơn mài | Mộc + Kim | Vân gỗ có hướng, bề dày cạnh và lớp sơn đánh bóng; một đường sáng sắc, vàng dưới lớp sơn, không lấp lánh trên mặt; lực chạm làm ánh bóng đổi ở điểm chạm, không làm mặt bàn lún như cao su. Âm gỗ khô/tròn. |
| Thẻ/nút sơn mài | Mộc + Kim | Card là phiến, well là hốc; giữ vị trí khi trạng thái đổi, chỉ một nút đặc ưu tiên hiện tại. Chọn dưới lớp men/sơn, phụ viền; không tự phát sáng. |
| Chữ mực/khắc | Biểu đạt, không giả thêm vật liệu chuyển động | Dấu dưới men và thớ khắc nhẹ; nét chữ Hán đọc được ở 90 ô, chữ Việt có dấu rõ. Không bắn mực, không đổ bóng trang trí lên nội dung. |

Không gán ngũ hành vào luật chơi hoặc dự đoán trình độ. Nhịp thao tác thường
ngắn; chỉ thứ thay đổi mới chuyển động, ở trạng thái nghỉ không loop. Nhấc
quân/bóng rời, đặt quân/bóng chạm có âm đồng bộ; giảm chuyển động thấy ngay
trạng thái cuối. Thời điểm phải căn receipt Host, không diễn trước việc thật.

## Typography: thư tịch + Khải tự

Phản hồi Cino 19:38: font UI Inter/Segoe mang sắc thái ứng dụng phổ thông,
chưa hợp cờ tướng. Thử cặp có nguồn OFL rõ ràng, không dùng font hệ thống
chênh Windows/Linux:

- Chữ Việt: **Dịch Trận Thư Tịch**, subset Noto Serif 500/600 (tiếng Việt
  đủ dấu, 500 nội dung/600 tiêu đề). Cỡ theo thang Cino UI: 28/20/18/14/12,
  chữ phụ không dưới 12 px logic, line wrap theo metrics thật. Kiểm dấu chồng
  tầng, từ dài, dấu nối, điều hướng bàn phím. Không dùng chữ thư pháp Latin
  quá tay khiến thông tin thi đấu khó đọc.
- Hán tự quân: **Dịch Trận Hán Khải**, subset LXGW WenKai TC Bold đúng 18
  ký tự (14 quân + 楚河漢界), giữ vai trò và mã quân từng bên. Nét Khải
  có khí chất thủ bút nhưng đủ đậm để khắc lên sứ; xem ở kích thước quân
  nhỏ nhất và men tối. Không đổi bàn, quân, luật hoặc notation.
- Đồng hồ, điểm và tọa độ số: Dịch Trận Clock (Inter Medium với cmap tabular thật vì fontdue không chạy GSUB), giữ cột và độ rộng ổn
  định. Không dùng serif biến thiên cho số chạy hoặc hiển thị kỹ thuật.

Nguồn chính thức, pin Google Fonts commit
[d50d12f](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl):
[Noto Serif](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/notoserif)
và [LXGW WenKai TC](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl/lxgwwenkaitc).
Font nguồn/lịch sử hash, subset/đổi tên và giấy phép: tools/build_typography.py;
font mới khoảng 145 KB, license OFL đi trong ZIP. Giữ font cũ cho lịch sử
asset; renderer sử dụng subset mới. Không gọi nguồn trực tuyến ở runtime.

## UX theo Ngũ trạng thái

Mỗi màn hình chỉ một việc **Vượng** (điều khiển chính), không dùng vàng
làm mọi nút đều quan trọng. **Tướng** sẵn sàng, **Hưu** đã hoàn tất giữ lại
kết quả, **Tù** tạm khóa kèm nguyên nhân, **Tử** chưa dùng/mờ. Dừng = phanh,
không xóa việc đã xong. Năm trạng thái là ngữ nghĩa, không phải năm màu
bắt người chơi đoán. Không biến coverage số nước thành phần trăm công việc.

- Trang thư viện: bàn gốc preview thật, chọn một thế; Tự giải là nút chính
  duy nhất; Mở lại là việc phụ. Thẻ chọn rõ bằng viền/nhãn, không tô vàng
  mọi thẻ. 760×520 danh sách, màn rộng 3 thẻ có preview lớn hơn.
- Ván cờ: bàn là trọng tâm, vòng chọn dựa legal của Host; hộp thoại theo
  hành động và không dịch tâm bàn. Nút cho lượt người/máy, đọc lại/học,
  dừng/chạy tiếp có lý do nếu khóa. Giữ phần đã được xác minh sau hủy job.
- Giải thế: cảnh báo trợ giúp/đáp án trước yêu cầu, chỉ ô đi nếu mức idea,
  học là bản riêng chỉ đọc, kết quả chưa đủ bằng chứng không cấp điểm giả.
- Tiến độ và phân tích ván thường chờ B advertise capability; không tạo
  hồ sơ hoặc đồ thị có số 0 giả.
- Nhịp 4 px, target desktop tối thiểu 28 px logic, chạm 44 px khi có
  density chạm. Focus rõ 3:1 và chữ 4.5:1 theo nền kết hợp. Anchor board
  giữa; không che controls ở kích thước nhỏ, không nhảy khi đổi theme,
  không đổi layout khi hover. Giữ status text cùng màu và một thông báo
  trợ năng cho mỗi transition, không cướp focus.

## Âm dương

Sáng/tối là hai nguồn sáng của cùng đồ vật, không đảo màu. Sứ trắng/men
navy về đêm, sơn mài đen/nâu ấm có vàng nằm dưới sơn; mặt sáng dùng nền
trứng/vỏ trứng hơn là trắng chói. **Bản ứng dụng đang dùng men navy tùy
chọn và bàn sơn mài tối; cặp sáng tối toàn app chưa được duyệt/triển khai
đầy đủ**. Trình bày proposal riêng khi owner duyệt, không gọi bản hiện tại
là hoàn chỉnh toàn bộ cặp âm dương.

## Cổng nghiệm thu

1. Kiểm glyph tiếng Việt/NFC + 18 chữ Hán; font tĩnh có nguồn/giấy phép, không fallback mạng.
2. Render thật từ build/Host ở 760×520 và ≥1100×720; ảnh idle/chạm, board center,
   target/focus, độ đọc ở 100–200% DPI; so ảnh mẫu owner.
3. Test trạng thái kết thúc/tạm dừng, hậu quả dùng gợi ý, hủy phân tích,
   không lộ Study, người giải đỏ dưới, không tái tạo luật ngoài Host.
4. Đo contrast trên màu đã compositing, không đo token thô; đo frame/âm
   vật liệu trên Evo-X1. Test Cino UI draw-only 0.20.3, không kéo Slint
   vào renderer wgpu.
5. Owner xem sáng/tối/chạm và typography, chấm mỹ thuật; CI/ảnh code-render
   xanh không tự thay phê duyệt. Không bật chức năng khi Host chưa thật.

### Never / Lessons

- Không dùng DUEL tiếng Anh, không bàn lệch tâm, không skin phẳng.
- Không làm quân cờ bằng emoji hoặc chữ đồng nhất hai bên.
- Không glow/vòng màu neon/animation lặp, không pháo hoa trong lúc chơi,
  không phủ đồ họa lên giao điểm hoặc UIA bí mật.
- 19:38: Cino chưa thích Inter/Segoe làm chữ giao diện cờ tướng. Từ nay
  kiểm font trên quân và thẻ thông tin thật, không chỉ trên trang mẫu chữ.

Kiểm ảnh code-render 1100×720 (catalog) với nền pixel ghép thực, lấy mẫu
4 vùng: ivory 15,93:1; gold 10,16:1; muted 8,81:1; chữ nút vàng 11,50:1.
Chỉ là mẫu cụ thể, không xác nhận mọi màu/nền, chủ đề sáng hay DPI/Windows.
