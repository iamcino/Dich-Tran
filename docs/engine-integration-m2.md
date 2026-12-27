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

## Bối cảnh luật cần chốt với B trước đấu máy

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

Đây là phần chuẩn bị M2; không tuyên bố engine E0–E3 hoặc đá máy đã có.
