# Dịch Trận · sức mạnh thích ứng (đề xuất giao ước A/B)
Cino 27/12 21:09–21:12: Chơi nhanh giữ thiết lập máy gần nhất; Dễ, Vừa, Khó vẫn cố định, thêm Tự động. Người mạnh cần đối thủ có thể vượt Khó. Không ép người dùng thắng/thua hay bịa rank. Ván hấp dẫn khi ngang tài.

## A triển khai ngay với Host B3 hiện có
- Nhớ riêng thiết lập máy (bên cầm, thời gian có/không, luật, mức cố định gần nhất, chế độ tự động), không mất khi chuyển Hai người/Cờ úp hoặc mở lại app. Chơi nhanh bắt đầu thế chuẩn theo thiết lập ấy; không làm mất bản nháp cờ chấp/cờ thế. Nếu chưa từng chơi máy, mặc định Dễ, Đỏ, 10+5, phổ thông.
- Khi chọn Tự động, UI chỉ lấy band từ ProfileSummary đúng profile/model/eval/scoring-version và confidence đủ căn cứ do B cấp. Chưa có estimate: dùng mức cố định gần nhất, thông báo rõ. Không suy rank từ raw quality, không Elo giả. Mức cố định do người chơi chọn luôn được tôn trọng.
- Mỗi ván thường đấu máy đã kết thúc được đưa sang đánh giá nước người chơi thực bằng Host/engine khi rảnh; hủy trước khi có ván mới/engine đang chạy, giữ dữ liệu ván đã lưu để thử ở lần rảnh sau. Chỉ báo cáo hợp lệ từ Host được lưu; không chấm ghế máy hay hai người chung danh tính. Đọc profile sau đánh giá; chỉ thay sức mạnh ở đầu ván mới, không sửa ván đang chạy hay đang mở lại.
- Host hiện chỉ hỗ trợ EngineSeat.level easy/medium/hard. Bản hiện tại Tự động chỉ trong ba mức, minh bạch trần Khó, không tạo UI cấp Khó+ giả.

## B cần thiết kế và triển khai hỗ trợ vượt Khó
1. Dải sức mạnh thích ứng tách khỏi 3 mức cố định; có mức thực tế cao hơn Hard (ngân sách nút/thời gian/depth được đo), và đủ nhẹ cho người mới. Tôn trọng giới hạn tốc độ máy/đồng hồ và hủy tìm kiếm. Không chỉ đổi tên mức.
2. Host trả capability/version và effective strength cho mỗi ván thích ứng từ profile thật; lưu lựa chọn/mức thực tế cùng ván để mở lại không đổi. A không tự quy đổi cp/quality thành budget hoặc bù nước sai. B định nghĩa chính xác wire fields và migration.
3. Hiệu chỉnh bằng tỷ lệ thắng-hòa-thua/chất lượng nước của người chơi thật và self-play; thay mức từ từ khi đủ mẫu, kèm độ tin cậy, không nhảy mức vì một ván. Tự động có thể mạnh hơn Khó khi dữ liệu đủ, nhưng không tự nâng trần cố định Khó của ba mức cũ.
4. Test: người mới / người giỏi, mẫu thiếu, rank khác version, đánh lại không cộng trùng, ván đang chạy/reopen không đổi strength, profile đổi khi finished chỉ ảnh hưởng ván kế, vượt Hard thực tế, cancel latency/đồng hồ Windows, CPU/RAM. Đánh giá trải nghiệm bằng người chơi thật, không chỉ speed benchmark.

Chưa khóa giao ước wire mới cho tới khi A/B thống nhất tên trường và B có API thật. A sẽ nối capability mới sau khi B bàn giao.

### Đồng bộ scoring-v2 (PR 32, 27/12)
Host B trả band mới `beginner` khi có dữ liệu dưới mức Dễ. Nhãn hồ sơ là **Đang làm quen**. Với Tự động và band có độ tin cậy xác định, dùng Dễ (mức thực thấp nhất Host đang có), không dùng lại mức Khó gần nhất; mức chọn tay không bị thay đổi. Khi chưa có band / confidence Unknown, vẫn dùng thiết lập trước. Không giả có engine dưới Dễ hoặc trên Khó.
Báo cáo `complete` đã xếp loại mọi nước thuộc đối tượng dù chỉ một phần có điểm numeric theo scoring-v2. UI giữ số nước có điểm, ghi đã xét đủ và chỉ dùng "tạm tính" khi status thật là provisional; không đổi điểm, không tính lại ở UI.

### Kết nối tự học offline (PR 33, 27/12)
Desktop thực gọi AutoUpgrade::start trước khi mở ván qua Arc<Host>, giữ handle suốt đời ứng dụng, dừng/join khi thoát trước khi giải phóng khóa thư mục. Kho là thư mục learning-v1 riêng theo đường dẫn tệp SQLite đã canonicalize, không dùng chung giữa --db test và dữ liệu người dùng. Khóa file độc quyền cấp OS ngăn hai tiến trình cùng ghi; nếu mở thất bại, ứng dụng vẫn chạy, báo tự học chưa chạy, không tự ghi đè. Trạng thái trên sảnh là event thật, không tính phần trăm/rank giả. B quyết định model đã kiểm chứng và ghim model từng ván; UI không thay luật, điểm, phân tích, câu trả lời. Một luồng offline; chưa có kiểm định tải máy người dùng thật. Kho 1.039 thế công khai phân trang, lọc Dễ/Vừa/Khó, wheel/Page Up/Page Down/Home/End, giữ global ID để mở đúng thế; UI chỉ nhân bản ba dòng và một preview, không sao chép cả catalog mỗi frame.

### Host giữ cách chỉnh sức (29/12)
Theo yêu cầu của Cino, Dễ, Vừa, Khó và Thích nghi (trước gọi là Tự động) đều theo sức người chơi, thêm mức Kỳ Tiên dùng hết sức. Host chọn sức khi tạo ván và ghi cùng ván, UI chỉ gửi tên mức: `easy`, `medium`, `hard`, `auto`, `master`. `Host::rating` trả điểm luyện tập với máy và số ván đã tính. Phần "Chơi nhanh" và hồ sơ chất lượng nước đi ở trên giữ nguyên; `estimate.band` không còn quyết định sức máy. Cách tính và số đo ở `crates/engine/README.md`, mục "Mức chơi".
