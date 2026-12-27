# M2 · giao diện nối engine của đội A

Không đưa adapter giả vào bản chơi thật. Engine B/E là thư viện tìm kiếm,
Host D giữ ván, quyền, luật và đồng hồ. A chỉ cung cấp giao ước, lọc kết quả
và điều phối UI. Các test giao ước không đo sức mạnh hay tốc độ engine.

## Danh tính tìm kiếm

Mỗi lần tìm có search_id mới, match_id, rev, model và snapshot bất biến.
Kết quả info được lọc bằng `matches_active_search`, best bằng `candidate_for`.
Không đổi model giữa một request; fallback model phải được Host/UI chọn
tường minh rồi bắt đầu request mới. Hủy, đổi ván, xem lại, tạm dừng,
kết thúc, mất kết nối hoặc đổi rev đều xóa request hoạt động ngay.
Best chỉ được tiêu thụ một lần; Host kiểm lại quyền ghế, rev và Rules.
Không tự gửi lại khi stale. Hint chạy riêng, không được commit nước.

## Bối cảnh luật (chốt trong PR #24)

Snapshot v1 mang ruleset, bàn, lượt, lịch sử và thế gốc, nhưng chưa mang
pace hoặc edition luật. PR 11 dùng CXA nhanh khi <=15 phút; PR 14 thêm
edition lưu bền để ván cũ giữ kết quả cũ. Engine không suy đoán pace từ
ngân sách tìm kiếm hoặc edition từ binary đang chạy. Host phải cung cấp
hai giá trị từ setup/metadata thật bên cạnh snapshot.

Đề xuất bối cảnh nội bộ: `pace` là `standard` hoặc `rapid` và
`rule_edition` là số phiên bản hiệu lực trong ván. Đội B xác nhận cách
truyền và kiểm tra recovery trước khi sửa wire v1. Không mở chế độ đấu
máy cho luật/edition mà engine chưa hỗ trợ đúng. Ván mới không được
tự đổi edition sau khi chạy.

## Kiểm thử ghép

- Cùng ván, cùng rev nhưng sai model hoặc snapshot: bỏ toàn bộ kết quả.
- Hủy rồi tìm lại ở cùng rev nhưng search_id mới: bỏ best/info cũ.
- Pause/offer hòa đổi rev, dù ply và bàn không đổi: bỏ kết quả cũ.
- Info không commit; best chỉ lấy nước hợp lệ, kiểm PV bắt đầu từ nước đó.
- Engine trả terminal/fail/cancel: không gửi nước; Host là nguồn kết quả.
- Ghế máy là danh tính được Host cấp; không giả lập thành người chơi.
- Đo riêng hủy thật, latency mở, giới hạn CPU/RAM, 100/500/2000ms và
  PV replay bằng Rules. Không quảng bá Elo từ fixture hoặc UI render.

Phần trên là giao ước chuẩn bị M2; triển khai desktop thực tế bên dưới.

## Desktop M2 (nối Host #24)

Desktop sử dụng `dt_engine::Engine` nền, một luồng, tạo lười khi cần, giới
hạn bảng 64 MiB; không có tìm kiếm giả. Người chọn Đỏ hoặc Đen và Dễ/Vừa/Khó;
ghế máy được Host cấp qua `create_vs_engine`, người ở dưới cả khi mở lại và
tái đấu. Đỏ đi trước trong khai cuộc thường; thế tùy chọn theo lượt đã chọn.
Chỉ Host nhận `submit_best` cho search đang hoạt động khớp tuyệt đối snapshot,
rev, model và search_id; gợi ý từ `hint` hiện nước, độ sâu và PV ngắn, không ghi ván.
Tạm dừng, đổi rev, đổi ván, rời bàn, xem kỳ phổ hủy search; không tự gửi lại
nước cũ. Khi trở về trực tiếp, máy chỉ tìm nếu đến lượt. Khi đồng hồ đang chạy
cho máy, khóa xem lại và về trang chủ để không thể hủy lượt máy trong khi
đồng hồ của máy vẫn trôi. Xem lại và về trang chủ vẫn dùng được trong lượt
người (đồng hồ người vẫn chạy), ván không tính giờ, ván đã dừng hoặc kết thúc.
Ván thi đấu tính giờ không tự tạm dừng. Nút Đi lại chỉ áp dụng luật phổ thông và khi đã có nước
của mình; người không điều khiển được quân máy qua chuột, kéo, phím hay UIA.
Tín hiệu đi/ăn/chiếu của máy theo cùng đường vật liệu/âm thanh như người.

PR #24 mang luật và edition thật vào EngineJob; test A kiểm tra CXA cùng bàn/lượt
khác lịch sử, edition 1 hòa, edition 2 Đen thắng, không lịch sử không xử lặp;
đối chiếu search cold/warm. Kèm test Host/SQLite thật: máy Đỏ đi đầu, gợi ý
không sửa rev, hủy khi pause/review, đi lại, mở lại và tái đấu. Cờ úp vẫn chỉ
hai người, không tích hợp engine cờ úp. Đo Elo, native Windows và nghiệm thu
mỹ thuật còn riêng; ảnh render không phải ảnh chụp Windows.
