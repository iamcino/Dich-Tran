# Dịch Trận · Ngôn ngữ thiết kế và design theory

**Bản đề xuất cập nhật 27/12/2026 — chờ Cino duyệt mỹ thuật.** Chuẩn nền:
[Cino UI 0.20.4 / cc66cef](https://github.com/iamcino/Cino-UI/tree/cc66ceff6c6e8f2863aab73064adcd9a29209979).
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
   vật liệu trên Evo-X1. Test Cino UI draw-only 0.20.4, không kéo Slint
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

### Phản hồi vật liệu 19:53–19:54 · bàn và quân

Cino chưa duyệt vì bản 2.5D trước còn quá ít tương tác vật lý; bàn và quân
phải được coi như **một bộ vật thể**. Sửa renderer trực tiếp thay vì dán
phủ texture: sơn mài có các lớp cạnh, vân thớ gỗ liên tục có xoáy nhẹ và
phản xạ satin một đèn, đường lưới và dấu vị trí Pháo/Tốt khắc chìm. Mặt bàn
giữ hình chiếu và hit geometry cũ. Quân sứ dùng thành tiện tròn theo tầng
vật liệu, bóng tiếp xúc sát chân, vệt phản sáng gỗ dưới men, bóng mềm dời
theo độ nhấc; không phát sáng, không nảy. Chạm men không lún gỗ. Các lớp
thành và bóng nghỉ được raster hóa một lần theo pitch/men, chỉ phản ứng
đang nhấc/nhấn mới vẽ lại.

Hover quân có thể đi chỉ đổi ánh bóng trong 90 ms, không đổi lựa chọn hoặc
luật, không chạy loop. Khi kéo tới đúng đích Host cho phép, vân gỗ/viền
khắc nhận một dấu đích ngắn (không tự gửi nước). Click có ba pha vật lý:
nhấc ở ô gốc 60 ms, di chuyển 140 ms với độ cao giữ ổn định, đặt 60 ms.
Kéo trực tiếp chỉ chạy đoạn đặt 60 ms vì người đã nhấc/quét tay. Bóng đổ,
phản xạ và âm cue nhấc/đặt theo đúng pha sau receipt Host, reduced motion
bỏ chuyển động. Đây là đề xuất mỹ thuật thứ hai, không đánh dấu đã duyệt.

### Bộ vật liệu độc lập · mở rộng theo yêu cầu Cino 20:03–20:05

Không tạo skin tùy tiện. Giữ bàn 90 giao điểm, sông/cung, đĩa đồng cỡ,
14 chữ Hán, phân phía son/mực; không thay đổi luật, FEN, lịch sử, cơ chế chấp.
Tư liệu hiện vật cho thiết kế ân cần, **không sao chép ảnh hay tuyên bố tái
tạo nguyên bản cụ thể**:

- [Tokyo National Museum K-26027](https://colbase.nich.go.jp/collection_items/tnm/K-26027):
  bộ tượng kỳ bằng gỗ, Ryukyu thế kỷ XIX.
- [Horniman Museum 2002.153](https://www.horniman.ac.uk/object/2002.153/):
  bộ cờ từ Thành phố Hồ Chí Minh, quân gỗ tròn khảm xà cừ và bàn giấy in màu.
- [Chengdu Museum, quân đồng thời Tống](https://www.cdmuseum.com/en/tangsong/201901/50.html):
  vật liệu đồng có căn cứ khảo cổ, không suy bộ khai quật là bộ luật hiện đại đầy đủ.
- [National Palace Museum, 玉象棋 2465](https://digitalarchive.npm.gov.tw/Collection/Detail/2465?dep=U):
  quân cờ ngọc; [GIA](https://www.gia.edu/jade) ghi nhận độ dai và ánh nhìn xuyên
  một phần; ngọc có màu không đều chứ không phát sáng như kính.
- [Asian Civilisations Museum, Xiangqi](https://www.roots.gov.sg/MUSE/articles/LETS-PLAY-THE-ART-AND-DESIGN-OF-ASIAN-GAMES-AT-THE-ASIAN-CIVILISATIONS-MUSEUM):
  dạng đĩa cùng cỡ, nhận diện qua chữ. Chất liệu phục vụ hình thức này.

**Bàn chọn độc lập**: Gỗ mật (Mộc/Kim; vân, dầu, âm tròn), Sơn mài (Mộc/Kim;
lớp sơn, vệt bóng cứng và nét vàng khắc; lõi draw Tet Cino UI), Giấy mực
(Mộc/Thủy theo cảm nhận giấy-mực; mặt mờ, viền mỏng, nét in thay khắc, âm
hút/dập). Giấy là hướng lấy cảm hứng bộ cờ Việt trên, không giả thành
bàn gỗ mềm. Sơn mài không phát sáng hoặc lún.

**Quân chọn độc lập**: Sứ men (Thổ/Kim, lõi Porcelain, dừng cứng và màu dưới
men, ấn/chọn/thả 60/190/170 ms); Gỗ khắc (Mộc/Kim, vân và viền ánh sơn,
polish Cino Tet 60/420/170 ms); Ngọc (Thổ + Kim/Thủy phụ theo độ trong,
vân không đều, cứng dai, phản xạ dịu, 65/160/180); Đồng (Kim/Thổ, vệt sáng
kim loại và patina lì, 45/140/210). Ngọc và đồng dùng xử lý màu/ánh sáng
app-specific trên nền cứng Cino, không gắn nhãn vật liệu Cino nguyên bản
hay giả ngọc thành kính. Đây là đề xuất mỹ thuật có căn cứ, không phải mô
phỏng vật lý hay âm học đo từ di vật.

Độ nhấc/đặt/cảm giác khối lượng riêng: gỗ 50/130/50ms cao .38 pitch, sứ
60/140/60ms cao .34, ngọc 65/140/65ms cao .30, đồng 70/145/70ms cao .25.
Bàn điều chỉnh bóng/phản sáng và cộng hưởng điểm chạm; giấy hấp thụ,
sơn mài phản sáng rõ hơn, gỗ satin ở giữa. Âm nhấc/chạm lấy Cino UI,
với ngọc/đồng chỉnh cộng hưởng từ nguồn Cino (mô hình âm, không phải thu
âm cổ vật); đặt quân trộn thêm phản hồi bàn. Cache WAV theo sự kiện/cặp
vật liệu; nút thao tác vẫn âm sơn mài. Cache renderer theo vật liệu và
pitch; đổi A→B→A phải trở lại hình/âm A, không sửa snapshot.
Con trỏ native theo ngữ cảnh: pointer nút, grab quân đi được, grabbing
khi đang kéo; không có con trỏ tay trên ô cấm/Study/đang lượt máy. Hover
ánh men hữu hạn 90ms; chọn vật liệu riêng dưới men/viền inlay, bóng chuyển
theo cao độ; đích hợp lệ được chú giải tiếp xúc trên mặt bàn, không commit
trước receipt. Không dùng trò chơi để "sinh/khắc" ngũ hành thay luật.

Menu Chất liệu cho chọn 4 bàn × 4 quân độc lập, preview trực tiếp cùng
geometry. Mỗi nhóm chỉ một chọn, nút chính Xong. Chuyển chỉ trạng thái
trình bày, không tạo ván mới hoặc đổi luật. Cặp gỗ–sứ mặc định, không ép
cặp. Ưu tiên người dùng có thể đọc chữ trên mọi cặp; cặp không đạt
tương phản sẽ phải sửa hoặc khóa trước release. Không tự thêm kính neon.

### Cache bố cục vật lý (QA M3)

Tái sử dụng lớp đã ghép bàn và các quân đứng yên theo đúng hình học vật lý,
hướng bàn, quân công khai, nước hợp lệ/đánh dấu, lựa chọn và trạng thái vật liệu.
Quân đang nhấc/đặt và vòng nhận ở đích hợp lệ được vẽ riêng mỗi frame; không
đổi luật, độ cao/hit geometry hoặc cue âm thanh. Khi lật Cờ úp, bỏ cache lớp
đứng yên trong pha lật; khi đã lật xong dùng đúng mặt công khai bình thường.
Giới hạn bộ nhớ cache, hủy cache khi đổi vật liệu/men. Kiểm đối chiếu từng
pixel với painter mới khi đổi hướng, lựa chọn, vật liệu và kéo; test Cờ úp
vẫn phải không lộ mặt trước thời điểm lật và pose cuối khớp mặt công khai.

### Hướng UI phổ dụng (Cino, 27/12)

Ưu tiên người mới, trẻ em và người lớn tuổi, không đánh đổi bản sắc kỳ đài.
- Trang chủ tách ba cách chơi thành thẻ lớn có mô tả, đưa lựa chọn bên/độ khó ra
  trước; thời gian/luật nằm ở bước riêng, có ván không tính giờ thật. Nút bắt
  đầu nổi bật, tiếp tục ván lưu tách khỏi tạo ván mới.
- Bàn là tâm hình học cả hai trục, lớn hơn; đồng hồ bên trái, hướng dẫn một
  bước theo trạng thái (chọn quân → chọn ô), nút bên phải. Không phủ bàn bằng
  thanh công cụ luôn hiện; ngăn thêm là lựa chọn chủ động.
- Luồng chính nhắm vùng chạm ít nhất 48 logical px; chữ chính 16–25px,
  tương phản sáng/tối, chữ và hình thay vì chỉ màu. Đích hợp lệ viền đậm,
  tâm sáng; không đổi luật hoặc hit geometry. Chạm trực tiếp đơn ngón đi
  cùng đường intent mouse/keyboard; bỏ qua ngón thứ hai, Cancel không gửi
  nước; ngưỡng kéo theo DPI, hỗ trợ nhấp quân rồi nhấp ô mà không buộc kéo.
- Giải thế danh sách 3 thẻ/trang và xem trước thế thật; không thu nhỏ thẻ
  khi kho lớn. Tự giải, học và hồ sơ là các nhiệm vụ rõ ràng; các thông số
  kỹ thuật nằm trong phần phân tích. Chọn vật liệu điều khiển lớn hơn,
  giữ âm thanh và chuyển động vật liệu như trước.
- Chưa tuyên bố đạt phổ dụng: cần kiểm toàn bộ modal, trình đọc màn hình,
  DPI, tương phản, chạm native và người dùng thật. Ảnh App renderer và test
  hit/touch chỉ là chứng cứ kỹ thuật trước nghiệm thu.

## Lý thuyết kỳ đài — sửa hướng sau góp ý 21:19

Đọc trực tiếp Cino UI 0.20.4 tại commit `cc66ceff6c6e8f2863aab73064adcd9a29209979`: [design-system.md](https://github.com/iamcino/Cino-UI/blob/cc66ceff6c6e8f2863aab73064adcd9a29209979/docs/design-system.md), [cino-ui-design](https://github.com/iamcino/Cino-UI/blob/cc66ceff6c6e8f2863aab73064adcd9a29209979/tools/skills/cino-ui-design/SKILL.md), [cino-ui-layout](https://github.com/iamcino/Cino-UI/blob/cc66ceff6c6e8f2863aab73064adcd9a29209979/tools/skills/cino-ui-layout/SKILL.md), theory Sứ / Tết / Giấy. Không chỉ dùng hàm vẽ vật liệu. Hệ thống Hành → vật liệu → theme, ưu tiên sự dễ dùng và vật lý trước liên tưởng Ngũ hành; không dùng Ngũ hành như khoa học hoặc quy luật cờ.

**Câu chuyện:** đến kỳ đài, sẵn một bàn và quân thật, mời người chơi chọn cuộc cờ, thư án giữ kỳ phổ. Sứ/ngọc/đồng/gỗ của quân thực sự gặp mặt bàn; tấm giấy ghi kết quả, thẻ nhỏ sơn mài ra lệnh, không đẩy một cụm card giống dashboard vào giữa. Một đèn trên trái, nhiều khoảng lặng quanh bàn cờ, không dùng trang trí Á Đông làm nền nếu không có công dụng. Thiết lập riêng chỉ là bước chuẩn bị, không phải trang chủ.

**Ba chất trong luồng**: giúp (thiết lập máy nhớ được; hồ sơ có thật), kết quả (bàn cờ/động tác), phanh (tùy chỉnh hoặc dừng/thoát rõ ràng mà giữ ván). Không giả tiến trình, không tự di chuyển quân khi xem lời giải.

| Vai | Sảnh cờ | Đang chơi | Giải thế / phân tích |
|---|---|---|---|
| Vượng | Một nút đặc Chơi nhanh, hoặc Tiếp tục ván đang dở | Chính bàn cờ, giờ bên tới lượt; Tiếp tục khi tạm dừng / Chơi lại khi hết ván | Tự giải khi đã chọn thế; nước sau trong Study |
| Tướng | Các thẻ lệnh yên, Tùy chỉnh, Hai người, Đấu máy | Gợi ý và hành động phụ, không tranh ánh sáng với quân đang chọn | Chọn thế có dấu tích/đường viền, không tô đặc cùng CTA |
| Hưu | Ván cũ / thiết lập đã lưu | Nước trước ghi lại, kết quả đã xong | Bản đánh giá đầy đủ đã lưu, chú thích tạm tính |
| Tù | Không mở mode nếu Host thiếu capability | Luật không cho đi lại, máy đang tính giờ | Đáp án chưa mở, xác nhận trước khi xem hoặc nộp sớm |
| Tử | Lệnh không dùng ở trạng thái hiện tại | Đối phương chờ lượt; không nhấp được quân sai bên | Nước không đủ căn cứ không có điểm |

**Never:** không dùng loạt thẻ giống nhau làm vật chủ, không nhiều nút đặc cùng màn, không màn nào cũng một layout dashboard. Không vẽ viền/trang trí lấn chữ Việt, không phát sáng tự thân trên sứ, không mô phỏng xiêu/lắc của vật cứng. Giữ hit 48px của luồng chính vì người dùng mọi lứa tuổi; dùng trạng thái chữ/dấu, không chỉ màu. Đây là hướng thiết kế đang thực hiện, owner chưa duyệt; vẫn cần bản sáng và đêm cùng vật, đối chiếu tương phản pixel, xem native và trải nghiệm thật trước khi đạt.


### Kỳ án khảm trai và khay thu quân (27/12)

Nghiên cứu vật thể trước khi vẽ: [bàn cờ Tứ quý thời Thanh, National Palace Museum](https://digitalarchive.npm.gov.tw/Collection/Detail/47704?dep=U), [quân cờ ngọc của NPM](https://digitalarchive.npm.gov.tw/Collection/Detail/2465?dep=U), [bộ cờ Việt Nam có quân gỗ khảm xà cừ, Horniman Museum](https://www.horniman.ac.uk/object/2002.153/) và [kỹ thuật sơn mài Việt Nam, National Gallery Singapore](https://www.nationalgallery.sg/sg/en/learn-about-art/magazine/vietnamese-lacquer-painting-between-materiality-and-history.html).
Đây là thiết kế mới lấy cảm hứng từ chất liệu, không sao chép cổ vật. Bàn gỗ màu nâu trầm phủ bóng, sông liền vân gỗ với hai đường khảm mảnh, chữ 楚河 / 漢界 sáng rõ, đường cờ trắng ngà, góc khảm hoa và chân án thấp. Núi nước khắc chìm chỉ ở khoảng trống giữa chữ, không thay đổi giao điểm. Ánh xà cừ tán xạ nhẹ, không phát sáng, không chảy như nước. Va chạm có phản chiếu lạnh trên mặt khảm và âm của nền gỗ sơn mài, pha theo vật liệu quân. Bốn bàn × bốn chất quân, 16 cặp; ưu tiên nhận dạng chữ, quân hai bên và giao điểm. Bàn gỗ/sứ vẫn mặc định.

Hai khay thu quân nằm cạnh kỳ án, dưới thông tin bên bắt quân. Khay dùng cùng sprite chất liệu với quân trên bàn, có bóng tiếp xúc, số quân và tên có thể đọc bằng công nghệ hỗ trợ. Không đè lên bàn; ở chế độ giải thế, đặt khay phía dưới; không dựng quân bắt giả trong Study. Với ván thường, dựng từ vị trí đầu và lịch sử nước đã được Host xác nhận; khi xem lại chỉ hiển thị phần lịch sử đang xem. Cờ úp chỉ sử dụng thông tin công khai; quân bị bắt khi còn úp hiển thị mặt úp, không suy diễn danh tính. Không thay đổi luật, trạng thái ván hay ghi dữ liệu riêng. Quân bị bắt chuyển vào khay theo chuyển động vật liệu sau receipt Host: nhấc, dịch chuyển, đặt xuống, bóng bám mặt bàn và khay; ngọc/đồng/gỗ/sứ có thời gian và độ cao riêng. Vị trí đích tính từ số quân đã bắt đầy đủ, các quân trong khay không nhảy khi quân mới hạ. Cờ úp chỉ dùng token công khai, không bao giờ dùng danh tính kín. Khi xem lại, đi lại, đổi vật liệu, giảm chuyển động, thao tác mới, rời ván hoặc đổi revision thì chuyển về vị trí tĩnh; không phát lại và không chặn đồng hồ/Host. Nhãn số lượng và trình đọc màn hình cập nhật theo receipt, không đợi diễn hoạt. Cần nghiệm thu native và người dùng trước khi gọi đạt mỹ thuật/phổ dụng.


#### Đối chiếu mẫu thủ công Việt Nam, Cino gửi 21:39
- [Kỳ án gỗ Cẩm Lai chân quỳ, khảm trai](https://bancotuong.vn/ban-co-tuong-go-cam-lai-kham-trai-p330.html): ảnh thật có vân gỗ nâu ấm xuyên suốt, chỉ khảm mảnh, họa tiết hoa trên khung và yếm, chân thấp. Tôn chất liệu nền, không phủ sông bằng một dải trắng sáng. Dịch Trận dùng núi nước nguyên bản và một dải lá nhỏ trên yếm, giữ chữ Sở Hà/Hán Giới.
- [Gõ đỏ cuốn thư hoa mai](https://bancotuong.vn/https-bancotuong-vn.html): ảnh ngăn kéo thật có lòng sâu, ray/thành và núm đồng nhỏ. Khay số phỏng theo cấu tạo đó, cùng tông vật liệu bàn và bóng tiếp xúc, ở vùng cạnh bàn không chặn quân hay vùng bấm. Không bắt người chơi kéo ngăn ra mới thấy quân.
- [Quân gỗ trắc khảm xà cừ](https://bancotuong.vn/bo-ban-co-tuong-kham-oc-xa-cu-p315.html), [quân gỗ nhãn tang trống](https://bancotuong.vn/ban-co-tuong-go-huong-quan-co-go-nhan-p341.html): viền màu phân biệt hai bên, mặt chữ khắc và thành quân dày, tay cầm cong. Ưu tiên chữ dễ đọc hơn hoa văn; tiếp tục nghiên cứu bộ quân khảm với mặt chữ và vật lý đúng, không sao chép ảnh thương mại hay quảng cáo. Không dùng tư liệu làm yêu cầu phong thủy.

#### Vân gỗ và cấu kiện (góp ý Cino 22:05)
Mặt gỗ dùng các dải thớ không chu kỳ, vân rộng kiểu cathedral, chỗ xoáy cục bộ, sợi và lỗ li ti ngắt quãng; không lặp sọc sin. Sắc ấm từng thớ tách khỏi ánh phản xạ satin của một nguồn sáng. Khung gỗ tối hơn mặt, yếm là cấu kiện ghép riêng với thớ dọc và đường tiếp giáp, không kéo đường kẻ ô xuống thành bàn. Vân sinh thủ tục xác định theo vật liệu, cache cùng geometry; không dùng ảnh gỗ thương mại, không làm yếu đường ô, chữ, cue hợp lệ hoặc hit geometry.

### Phanh trước hành động không thể hoàn tác trong Giải thế
Lần đầu mở lời giải có xác nhận riêng, nói rõ dấu đã học là sticky theo hồ sơ/thế và không còn được tính tự giải độc lập. Nộp từ ván còn hoạt động có xác nhận riêng và nói không được tính là đã giải; ván đã kết thúc nộp trực tiếp. Nút Vượng và focus mặc định là Quay lại, mở lời giải/nộp sớm là hành động phụ có chủ đích. Điểm bấm bên dưới, bàn, keyboard và trợ năng không thể gửi lệnh qua lớp xác nhận. Chỉ gửi lệnh tới Host khi người chơi chọn xác nhận và attempt ID + revision + state revision còn khớp; nếu ván thay đổi, xem lại rồi mới yêu cầu lại. Không tự bỏ thời gian, không tự xem đáp án, không giải bằng UI, không thay nghiệp vụ Host.

### Cino UI 0.20.4: kỳ án ngày/đêm, thao tác chạm và âm sắc
Cập nhật theo Cino UI 0.20.4, đối chiếu thiết kế/motion/sound/material và tiêu chí reflow 320–390 ở upstream `8d631007aceb8e23fc2081cd94c7a7ff78220528`; native vẫn dùng pin renderer 0.20.4 `cc66ceff6c6e8f2863aab73064adcd9a29209979`, không nâng dependency giả. Tài sản web Cino UI có hồ sơ nguồn trong `web-qa/static/cino-material/`. Ánh sáng phòng ngày dùng sơn mài son và nền giấy ấm; đêm dùng nền gỗ trầm. Không đổi danh tính quân, luật, lượt hoặc vật liệu bàn vì đổi ánh sáng phòng.

Kỳ án là trung tâm. Web có đầu ghế/lượt trước bàn, dải hành động ngay dưới bàn và các ngăn thiết lập/phổ cờ/chất liệu mở riêng. Trên màn hẹp dùng phép chiếu ít xiên hơn để tăng vùng chạm hàng xa, vẫn cùng hình học cho vân mặt bàn, quân và hit-test. Tư thế ngang giới hạn bàn theo chiều cao và đặt điều khiển bên cạnh. Vượng chỉ nổi ở hành động chính, nút phụ không cạnh tranh. Không bắt kéo quân; chạm quân rồi chạm đích vẫn đủ. Các tương tác bàn chỉ theo nước hợp lệ đã xác nhận; hoạt ảnh nhấc, đi, hạ dùng thời gian từ vật liệu quân và không tạo thêm nước, lịch sử hay điểm. Giảm chuyển động dùng trạng thái tức thì.

Âm sắc dùng cùng PCM vật liệu Rust ở desktop và WASM, với âm lượng tiếng quân riêng. Lời xướng “Chiếu tướng!” tùy chọn theo **nước thật đã xác nhận**, không phát lại khi mở lịch sử, đổi giao diện hay xoay bàn. Ban đầu dùng giọng tiếng Việt của máy; xem cập nhật WAV chung dưới đây. Hai âm lượng độc lập. Nhạc nền cổ phong đang duyệt mỹ thuật với Cino, chưa đưa bản nhạc bị từ chối vào gói. Chưa tuyên bố nghiệm thu hình ảnh/âm thanh trên thiết bị Windows khi chưa kiểm thử thực tế.

Sau góp ý 08:57 VN, lời “Chiếu tướng!” chuyển thành một WAV tiếng Việt tổng hợp offline, nhúng chung trong Rust audio/WASM (ghi nguồn và giấy phép ở `crates/audio/assets/VOICE-CREDITS.md`). Không cần giọng hệ thống, không gọi TTS qua mạng; bật mặc định cho cấu hình mới, giữ quyền tắt và âm lượng riêng. Native trộn cue vật liệu cùng lời xướng, web phát cùng PCM trên hai gain độc lập; lời bắt đầu sau va chạm 50ms. Vẫn chỉ phát theo nước đã xác nhận, không phát lại lúc review, đổi đèn, xoay hay mở ván.

### Bút mực Kỳ đài

Dùng Charm Regular OFL cho tên Dịch Trận, Kỳ đài, các tên lối chơi.
Mặt nạ nét bút được tô từ biến thiên sắc độ vật liệu Ink của Cino UI
(cùng mẫu có nguồn trong Web Full), tông chữ chọn theo nền để vẫn dễ
đọc. Không đổi thư tịch dùng cho hướng dẫn, nút chức năng, báo cáo và
chữ Hán khắc trên quân; đồng hồ vẫn dùng số tabular. Đặt tên “Đấu tại
chỗ” (hai người chung thiết bị) và “Cờ thế”, không ngầm chỉ chơi mạng.

Nút Vượng chính ưu tiên khả năng đọc: chữ thư tịch đậm, cỡ lớn hơn,
không dùng nét thư pháp mảnh. Mặt bàn, thành dưới và bóng tiếp xúc cùng
một contour bo tròn được chiếu phối cảnh; không có đa giác góc nhọn
chồng sau mặt bảng. Tọa độ giao điểm và kích thước hit target giữ nguyên.

Phần nhạc nền là kênh riêng (Trúc Vân, Tĩnh Án, Cino đã duyệt dùng tạm).
Âm lượng mặc định nhỏ; có bật/tắt, âm lượng và chuyển bản. Không làm ngắt
tiếng quân/lời xướng, không lấy tiếng từ mạng. Bản web chỉ phát sau tương tác.
