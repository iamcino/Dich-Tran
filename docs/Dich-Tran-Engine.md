# Dịch Trận — Sở Hà Hán Giới
## Kế hoạch giao đội Engine · bản đề xuất 0.1

Mục tiêu là engine Cờ tướng Rust riêng chạy offline trên Windows x64. Bàn giao thư viện, chương trình đo không giao diện, báo cáo sức mạnh và hướng dẫn tích hợp. Không cần GPU, mạng, MCP, giao diện hay trọng số để khởi chạy bản cơ bản. Không tích hợp Pikafish. Chưa có kết quả benchmark native.

Đọc contracts/README.md và states.json trong gói bàn giao. Đội B sở hữu luật, E sở hữu tìm kiếm, F sở hữu huấn luyện, D sở hữu ván đấu. E không sửa trực tiếp SQLite, renderer hoặc dữ liệu ván thật. Hãy mở nhánh riêng cho mỗi đầu việc.

## Làm ngay, song song với luật và UI

1. E1 dựng SearchRequest, SearchEvent, SearchLimits, CancelToken và máy đo CLI nội bộ. Nhận vị trí bất biến, lịch sử, quy tắc, mã phiên và giới hạn. Adapter giả đọc legal từ dữ liệu mẫu, chọn phần tử đầu để thử giao tiếp. Tuyệt đối không dùng adapter này để đánh giá sức mạnh.
2. E2 dựng đánh giá vật chất và vị trí, kiểm tra đối xứng bằng cách đảo hàng và đổi dấu quân. Khởi tạo quan hệ giá trị Xe > Pháo hoặc Mã > Sĩ hoặc Tượng > Tốt. Giá trị cụ thể cần đo. Ghi phiên bản bảng điểm. Tướng bị chiếu hết phải xử lý bằng điểm kết thúc trước đánh giá tĩnh.
3. E3 dựng bộ đo một luồng, thứ tự nước ổn định, seed cố định, ngân sách nút và đồng hồ giả cho CI. Chạy cùng vị trí, cấu hình và binary phải lặp lại kết quả khi giới hạn bằng số nút. Tách phép đo thời gian thực khỏi kiểm thử tái lập.

## Lần ghép đầu với B

Rules cần cung cấp legal_moves, make, unmake, in_check, outcome(history, ruleset), position_key và kiểm tra tính hợp lệ. Một nước phải phục hồi đủ vị trí, lượt, khóa và thông tin lịch sử sau unmake. Không viết bộ luật thứ hai trong engine.

| Mốc | Thực hiện | Bằng chứng để nhận |
|---|---|---|
| E0 | Adapter giả, tìm kiếm nền, hủy và lọc rev | Đi được một lượt mẫu. Hủy khi đổi ván, kết quả cũ không được áp dụng |
| E1 | Negamax, alpha-beta, sâu dần, giữ kết quả vòng hoàn tất | Đối chiếu với minimax ở độ sâu 1–3 trên ít nhất 30 thế nhỏ, bằng điểm khi cùng hàm đánh giá và không bật cắt tỉa chọn lọc |
| E2 | Quiescence, sắp nước bắt, bảng chuyển vị có hạn RAM, PVS | Khi bị chiếu phải thử mọi nước đỡ hợp lệ. So bật/tắt từng tối ưu trên bộ cố định, ghi khác biệt |
| E3 | Thời gian, đa mức chơi, gợi ý, PV và số liệu | 1.000 vị trí hợp lệ không có nước sai. Chạy lại toàn bộ PV được. Ván kết thúc không đi tiếp |
| E4 | Giao diện đánh giá NNUE tùy chọn | So với bộ suy luận tham chiếu, kiểm tra cập nhật tăng dần sau make/unmake. Mô hình lỗi quay về baseline |

Không tái sử dụng kết quả bảng chuyển vị phụ thuộc lịch sử khi bối cảnh lặp khác nhau. Phân biệt cận trên, cận dưới và điểm chính xác. Chuẩn hóa khoảng cách tới chiếu hết theo độ sâu. Đặt giới hạn cho quiescence và kiểm tra hủy trong mọi vòng. Nếu chưa xong độ sâu đầu khi hết ngân sách, trả nước hợp lệ dự phòng. Nếu bị hủy, trả cancelled, không trả nước để đi.

## Luật và kiểm thử độc lập

- Mẫu casual-v1 kế thừa HTML. Hết nước đi là thua kể cả khi không bị chiếu. Kiểm tra hết nước trước xét hòa. Lặp ba lần cùng bàn và lượt hoặc 120 lượt liên tiếp không bắt quân thì hòa. Đây là luật chơi thường đề xuất. Chưa dùng cho giải chính thức. Quy tắc chiếu dai và đuổi dai cần chốt bộ luật riêng, ghi mã phiên bản vào ván và tập dữ liệu.
- Từ khai cuộc, mẫu HTML cho 44, 1.920, 79.666 chuỗi ở độ sâu 1, 2, 3. B phải kiểm từng nhánh và đối chiếu bằng test độc lập. Tạo bộ riêng cho cản chân Mã, mắt Tượng, giới hạn sông và cung, ngòi Pháo 0/1/2, Tướng đối mặt, Tốt qua sông, chiếu đôi, hết nước, thế lặp và chiếu bí ngắn.
- Đo release x64, lưu CPU, RAM, Windows, commit, model, luồng, hash MB, vị trí, seed, số nút, thời gian, độ sâu, kết quả và PV. Đề xuất thử 100/500/2.000 ms, một luồng, bảng 64 MiB. Mục tiêu hủy p95 dưới 50 ms trên máy tham chiếu cần thống nhất. Không so tốc độ giữa máy khác nhau.
- Dễ, Vừa, Khó ban đầu dùng ngân sách nút tăng dần, hiệu chỉnh sau thử chơi. Không công bố Elo tuyệt đối từ tự đấu. Hint chạy chỉ đọc, ưu tiên thấp hơn lượt thật.

## Tự học sau khi E3 ổn định

F phát triển song song bộ đọc ván và lọc dữ liệu từ đầu. Chỉ bắt đầu tự đấu quy mô lớn khi kiểm tra luật và tái hiện ván đạt. Ghi nguồn, quyền sử dụng, phiên bản engine, mã luật, khai cuộc, seed, từng vị trí, lượt, nước đi, score, độ sâu, kết quả và lý do dừng. Loại ván dở, sai luật, bị can thiệp và dữ liệu không có phép. Khử trùng theo ván và vị trí. Chia tập theo họ khai cuộc trước khi tạo biến thể để tránh rò rỉ.

1. Tự đấu là nguồn chính. Dùng cùng khai cuộc đổi màu hai lượt. Dữ liệu người và agent chỉ bổ sung khi bật riêng, đánh giá lại bằng engine. Không lưu token hoặc suy luận riêng của agent.
2. Đào tạo NNUE ngoại tuyến tùy chọn, đề xuất PyTorch cho Trainer riêng. Kết hợp kết quả ván và đánh giá tìm kiếm đã chuẩn hóa cùng góc nhìn. Ghi cấu hình, seed, đặc trưng, thang điểm, phiên bản tập dữ liệu và checksum. Dừng và tiếp tục từ checkpoint.
3. Chốt trước một đợt thử 200 cặp đổi màu, khai cuộc giữ riêng, cùng tài nguyên, không xem giữa chừng để quyết định thắng. Điểm thắng 1, hòa 0,5, thua 0. Lấy trung bình theo cặp, bootstrap theo cặp 10.000 lần, seed cố định. Chỉ đề nghị nâng khi cận dưới khoảng tin cậy 95% vượt 0,5, không có lỗi luật, hồi quy chiến thuật hoặc vượt ngân sách. 200 cặp là đề xuất thử nghiệm, không bảo đảm phát hiện mức tăng nhỏ. Không đủ bằng chứng thì giữ bản cũ. Mỗi đợt xác nhận dùng mẫu độc lập.
4. Khi người dùng bật tự nâng, chuyển con trỏ mô hình nguyên tử sau kiểm định, giữ bản trước. Không đổi giữa ván. Nếu lỗi nạp hoặc mất điện, quay về bản cuối hợp lệ. Luôn cho phép khôi phục thủ công. Nâng mô hình không tự thay binary.

## Bàn giao và giới hạn

Mỗi PR có lệnh build/test thực chạy, test hồi quy, log JSON, commit và kết quả đo. Mốc đầu E0 chỉ yêu cầu demo bằng mẫu. E1 cần Rules thật. E4 không chặn phát hành chế độ hai người hoặc đấu máy cơ bản. Ưu tiên đúng luật, hủy an toàn và khả năng tái hiện trước khi tối ưu tốc độ.
