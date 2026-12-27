# Dịch Trận M3 · thiết kế Giải thế / Phân tích / Hồ sơ

Kế thừa `design-m1.md`, [ngôn ngữ thiết kế cập nhật](design-language.md), Cino UI draw-only 0.20.4 pinned cc66cef và gói thiết kế owner. A2 thử trên Host B2 thật, chưa phải nghiệm thu native hoặc mỹ thuật; A3 nối scoring/profile thật từ Host B3; chưa phải nghiệm thu Windows.

## Truy cập / trạng thái

- Trang chủ: vùng lựa chọn hiện tại giữ nguyên các mode đã có. Thêm một nút
  sơn mài **Giải thế** nếu `Capabilities.puzzles_v1` có version hợp lệ; không
  thêm ô giả khi capability thiếu. Tách **Hồ sơ** khi profiles_v1 có thật.
- Màn thư viện: tiêu đề serif, thẻ sơn mài chứa tên + mục tiêu + độ khó + nguồn
  + tiến độ; trạng thái chỉ đọc từ public catalog/profile. Filter bằng chip
  chọn một (mục tiêu, sát cục/phòng thủ/tàn cuộc, độ khó, đã giải). Empty state
  “Chưa có thế đã kiểm chứng”; lỗi tải ghi rõ, không tự dựng ván mẫu. Có danh sách
  cuộn, Tab/focus và text accessible rõ. Không lộ nước chuẩn dưới thumbnail.
- Bắt đầu thế: thẻ đã chọn, mục tiêu, luật, lượt, nguồn, cảnh báo nếu đã học,
  nút **Tự giải**. Cho tiếp tục attempt dở thay vì tự tạo lại, retry xác nhận, không
  reset solution_seen. B trả StartAttempt + AttemptView và ghế máy thật.
- Trong ván: **Tự giải**, **Đỏ thắng/Đỏ hòa**, bên đến lượt, số nước đã đi, nút
  Gợi ý, Nộp lời giải, Kỳ phổ, Học lời giải. Không dùng thuật ngữ DUEL. Ở lượt
  máy để engine phản hồi thật; tôn trọng khóa machine clock, không mở view
  làm máy hết giờ bất công. Nộp/Học cần Host freeze và receipt đúng rev.
- Gợi ý: mở popover tại nút cạnh vùng điều khiển (không phủ lên quân);
  “Gợi ý ý tưởng” hoặc “Gợi ý nước đi”, thông báo mức trợ giúp có ảnh hưởng
  điểm trước khi gửi. Hướng dẫn nước chỉ bằng kết quả engine thật; hiện
  vòng/đích hợp lệ tinh tế dưới men và text tọa độ. Không tự đi thay người.
- **Học lời giải**: xác nhận rõ “Xem đáp án kinh điển? Lần này không tính điểm
  tự giải độc lập.” Chỉ render StudyView đã cấp sau Host freeze và lưu seen.
  Màu/title riêng “Học lời giải — chỉ xem”, chọn nhánh trước/sau, quay về thế
  gốc. Study không commit, không trộn snapshot chính thức.
- **Kết quả giải**: board giữ thế cuối, thẻ nhỏ thông báo mục tiêu đạt/không
  đạt/chưa đủ căn cứ/đã hỗ trợ, điểm nếu có, nước đi và cách tham chiếu.
  Nếu chưa xem lời giải, chỉ hiển thị kết luận so sánh, không render line
  chuẩn. “Xem cách tốt hơn” có thể mở phân tích độc lập (không đáp án);
  “Học lời giải” riêng. Không dùng màu xanh/đỏ làm tín hiệu duy nhất.
- **Phân tích ván** chỉ từ ván finished (hoặc attempt submitted/frozen);
  panel có danh sách nước, độ chính xác (hoặc chưa chấm), bước ngoặt, Good
  Defence/bỏ lỡ sát cục, PV hợp lệ, chất lượng và độ bao phủ X/Y. Đọc lại
  bằng con trỏ; mọi input đi/click drag bị chặn. Không trình bày dự đoán hữu
  hạn như lời giải tối ưu đã chứng minh.
- **Tiến độ**: hồ sơ cục bộ, header “Điểm giải thế”, “Chất lượng nước đi”,
  “Trình độ luyện tập” tách biệt; cỡ mẫu / confidence; nhóm khai-trung-tàn,
  chiến thuật/phòng thủ; đường xu hướng có nhãn ngày và version; danh sách
  bài luyện kế tiếp (chỉ key public đã được Host trả). Không công bố Elo.
  Nếu chưa đủ dữ liệu, card không tạo biểu đồ số 0 giả.

## Layout responsive và vật liệu

- Giao diện game/giải/học/phân tích tái sử dụng **cùng board geometry 90 ô**;
  tâm bàn tại tâm hình học của cửa sổ (đo sai số thiết kế trên renderer),
  người giải ở dưới, cùng orientation canonical. Các thẻ mục tiêu/kết quả
  nằm ở vùng trước/sau bàn; panel kỳ phổ/học phủ từ bên, không đẩy board.
- 760×520 (min QA hiện tại): ưu tiên board/action chính; gộp trường ít dùng
  vào ngăn kéo; chỉ một panel overlay tại một thời điểm. Thẻ mục tiêu ngắn
  một dòng, thông báo có chỗ wrap/ellipsis + full text accessible; không
  lấn giao điểm, không cắt nút Trang chủ, Học, Nộp, Gợi ý. Thư viện 1 cột
  card rộng; màn hình lớn chuyển 2–3 cột, list vẫn điều hướng phím.
- ≥1024×720: thêm vùng mô tả nguồn/tiến độ, card rộng, không kéo bàn lệch
  trung tâm. Phân tích vẫn ngăn kéo; màn Hồ sơ không có board game, dùng
  Card/Well/Key và biểu đồ tĩnh có text tương đương.
- Giữ sứ trắng/men navy tùy chọn, chữ Hán 14 loại đúng hai bên, cạnh bàn và
  men dưới nguồn sáng trên trái; thẻ/nút sơn mài thật từ Cino UI Surface.
  Gợi ý là highlight dưới men/chấm đích theo legitimate move, không glow
  lặp/nhạc nền. Âm chạm/nhấc/đặt theo sứ/gỗ, nút sơn mài; giảm chuyển động
  tức thời, chuyển cảnh không replay cue cũ. Học chỉ feedback khi người
  dùng chủ động chuyển bước, tuyệt đối không báo âm “commit” của Host.
- Trợ năng AccessKit: 90 ô định danh chuẩn, bên/quân/thế lựa chọn/đích rõ,
  read-only khi học hoặc review, focus quay lại đúng nút sau popover. Chip
  có selected state, disabled lý do rõ, score/coverage/tag text; không
  render đáp án bí mật trong accessibility tree của Tự giải. Khi phân tích
  đến muộn, cập nhật trạng thái live region, không giật focus khỏi người dùng.

## Tiêu chí kiểm hình và dữ liệu

Test layout ở 760×520, 1024×720, 1280×800, 1920×1080 và DPI 100/125/150/200%:
board center, hit geometry, chữ, focus, overlay, không clipping. Render
pose sứ nhấn/nhấc/đặt, phản chiếu đúng vật liệu, frame chỉ chạy khi cần.
Test mode/user input với actual Host/Rules/engine: capability absent → không
hiện; active mode với legal moves; stale trả lỗi; study không click/drag commit;
progress/reopen sticky; provisional không điểm giả. Code-render là chứng cứ
layout, không phải native. Sau khi API B và code A2 thật có, A chạy Windows
CI đúng head rồi kiểm native Evo-X1/DPI/GPU/UIA/audio và so ảnh mẫu với Cino
trước khi owner nghiệm thu mỹ thuật.

### Projection kết quả trước khi ghép UI

`dt_desktop::m3_presentation` chỉ trả nhãn từ report đã validate và khớp
active source/job/current profile-version, không mở chế độ. Fixture:
- Solved observed_terminal không gợi ý vẫn có kết quả hoàn thành, nhưng
  hiện “chưa chứng minh bắt buộc hoặc tối ưu”; chỉ proven mới được gọi
  phương án khác tương đương/tốt hơn. Independent_eligible là điều kiện để
  B xét, không phải kết luận trình độ.
- Report provisional có 100/100 từ một nước trong hai nước: luôn kèm
  “1/2 nước đã chấm”, “chất lượng tạm tính”; không suy nâng trình độ.
  Profile thiếu estimate phải hiện chưa đủ dữ liệu dù chất lượng cao.
- Không render report hủy/stale/khác profile/model/scoring, không chèn đáp án
  vào summary; quyền đọc solution vẫn theo Host StudyView. Đây là test
  presentation trên fixture, không phải chế độ chạy thật.

### A2/A3 · trạng thái phân tích và nối Host B2

Bộ điều khiển `dt_desktop::m3_analysis_session::AnalysisSession` chỉ nhận job
thật do Host cấp. Tách trạng thái job đang chạy khỏi báo cáo gần nhất và kết
luận mục tiêu đã chứng minh. Nút Dừng lập tức vô hiệu job tại client rồi gửi
`AnalysisCancel`; không chờ ACK, không tự retry. Báo cáo cũ, trùng, sai nguồn,
sai context hoặc sai cấu trúc không thay đổi UI. Một job có một kết quả cuối
(complete/provisional/cancelled); nếu B muốn streaming phải thống nhất riêng.

Chỉ giữ báo cáo/kết luận cũ trong cùng toàn bộ context (source, digest,
model, eval, scoring và limits). Job khác id nhưng cùng context có thể phân
tích lại; khi đổi ván, attempt, model hoặc về Home gọi reset, gửi cancel nếu
có. Không gộp kết luận cũ với điểm tạm tính mới: nhãn riêng “Kết luận đã kiểm
chứng trước đó”, “Báo cáo gần nhất”; nếu B báo kết quả mâu thuẫn thì cần
đối chiếu trước khi trình bày như kết luận mới. Không biến 1/2 nước đã chấm
thành 50% tiến độ công việc. Khi chạy chỉ hiện “Đang phân tích”; không có
phần trăm giả. Trạng thái Dừng/lỗi không xóa kết quả trước đó. Khi renderer
nối thật, tham chiếu tinh thần Cino UI StepFlow: một trạng thái hiện tại nổi
bật, giữ kết quả xong, thông báo trợ năng mỗi transition một lần không cướp
focus. Test màn nhỏ/chữ lớn, xuống dòng và không che nút bàn cờ. Component
Slint/Web không được đưa vào desktop wgpu, không nâng dependency vì mục này.

Học lời giải: B cần thống nhất nguồn biến sách và phương án đã kiểm chứng,
outcome chỉ khi replay thật kết thúc. Thế Thu binh bãi chiến chỉ có một nước
in trong sách; không gắn winner hòa giả cho đoạn trích. Replay từ bàn gốc,
không từ vị trí người chơi đã rẽ nhánh; chỉ đọc, không sửa kết quả/rev chính
thức sau reveal; không hiển thị liên kết đáp án trong chế độ Tự giải/UIA.

Tích hợp A2 thử trên nhánh kết hợp B2 #30: menu Giải thế chỉ hiện khi
Host gắn thành công kho verified. Ba thế thật hiện preview bàn gốc; chọn
Tự giải tạo attempt thật, Mở lại lấy attempt đã lưu gần nhất của từng thế.
Nước người/máy qua Host và engine thường; chỉ lệnh hint đã được ghi mới được
tìm, mức idea hiển thị ô quân và không có đích/PV. Nộp đóng lượt giải rồi
đánh giá bất đồng bộ; Dừng hủy token/active ngay, tránh ghi kết luận cũ.
Học chỉ khi bấm Học lời giải, kiểm StudyView đúng attempt/rev; B2 có
book_lines ở ngoài wire. Desktop chạy lại từng biến bằng Rules đúng Terms từ
bàn gốc; đoạn sách chưa đến terminal không được hiển thị winner. Đóng Study
hoặc về Home loại bản replay khỏi UI và cây trợ năng; giải lại theo Host
tạo attempt mới giữ sticky. B2 chưa cấp scoring và capability hồ sơ/phân
tích ván thường, nên A không bật chúng, không suy điểm hoặc Elo. DB v4 chỉ
dùng tệp thử riêng; giữ sao lưu trước khi nâng bản thật.

QA tích hợp: test Host thật với 3 thế, replay đoạn sách Thu binh từ bàn gốc
sau khi người giải đi nước khác, read-only và không có banner hòa; thật
sự lưu hint, submit sớm provisional, retry sticky; kiểm App click/tương tác
và 90 ô UIA Study disabled tại 760×520, render catalog 1100×720.
Chưa phải nghiệm thu native Windows hoặc phê duyệt mỹ thuật.

### A3 · Phân tích ván thường và hồ sơ (Host B3)

- Nút Phân tích ván chỉ xuất hiện ở ván thường đã kết thúc, không xuất hiện khi đang chơi, đang giải thế hoặc Cờ úp. Chọn Đỏ/Đen; Host tạo immutable job từ saved snapshot, rule edition/pace và subject/profile. A kiểm nguồn, scoring/model/eval và dùng luồng `dt_engine::review` thực. Tiến độ `n/all` là số nước đã xét, không phải độ bao phủ điểm. Nút Dừng/drop/context switch hủy token trước khi bỏ receiver; completion cũ không gửi Host.
- Kết quả đến từ Host.finish_review, reload bằng game_report, score và coverage riêng. Từng nước có class, confidence, điểm nếu B đã chấm, chi tiết điểm cp/mate/cận/độ sâu và PV (tối đa 7 nước hiển thị), tag do B trả. Xem thế trước nước bằng kỳ phổ chỉ đọc; không thực thi biến máy. Không cộng điểm cho hai ghế chung danh tính hoặc ghế máy. Báo cáo tạm tính không biến thành trình độ.
- Hồ sơ đọc Host.profile đúng người dùng và đúng ba phiên bản; điểm giải thế, chất lượng/100, ước lượng luyện tập kèm cỡ mẫu, năm facet, mốc đầu/cuối UTC nếu có và hai đề xuất có key/version khớp catalog thật. Không có Elo, không tự tính điểm/cấp độ hay dựng dữ liệu; không tạo đường biểu đồ giả khi thiếu mẫu. Giao diện hiện tại là tóm tắt các mốc, biểu đồ theo ngày đầy đủ có thể mở rộng.
- Modal sơn mài có hit/focus riêng, che board trong AccessKit; ngăn action stale dưới modal, Escape/Đóng/Bàn phím Tab và live status. Giữ nguyên renderer, vật liệu và bàn chính diện. Kiểm ảnh thực trên 760×520 trước; phải kiểm native Windows trước nghiệm thu.

Khi đánh giá lại rơi vào tạm tính nhưng Host giữ bản đầy đủ đã lưu, UI đọc lại
`game_report` và hiển thị đúng bản được lưu, thông báo lần chấm mới chưa đủ
căn cứ. Test tính điểm dựa trên số nước Host thật đã chấm (có thể bằng 0 nếu
hết ngân sách), không buộc máy yếu phải đạt độ sâu cố định; kiểm tổng hồ sơ
khớp báo cáo bền vững, không cộng lặp hay quy danh tính ghế máy.

### Hướng truy cập dễ dùng

Danh mục dùng danh sách 3 thế mỗi trang, thẻ cao 76 logical px và preview
riêng; nút Tự giải/Mở lượt cũ cao 48. Bàn chơi/học ở trung tâm lớn hơn,
các bước và hành động ở hai cạnh. Modal phân tích và vật liệu tăng vùng
chạm; tiến độ/điểm vẫn đến từ Host, không giấu giới hạn bằng chứng. Tiếp
tục hoàn thiện cảnh báo trước khi xem lời giải hoặc nộp sớm, tối giản
hộp phân tích/hồ sơ và kiểm native trước khi chấm đạt.
