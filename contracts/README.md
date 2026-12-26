# Giao ước v1 đề xuất

Điểm bắt đầu cho các đội. JSON là biểu diễn dùng cho kiểm thử và trao đổi giữa tiến trình. Trong vòng tìm kiếm dùng kiểu Rust riêng, không giải mã JSON tại từng nút. Đội A quản lý phiên bản, mọi thay đổi phá tương thích cần bản v2 và ví dụ chuyển đổi.

## Bàn cờ

- states.json chứa bảy ảnh trạng thái nối tiếp của một ván mẫu. Giá trị board là 90 số nguyên theo hàng từ trái sang phải, trên xuống dưới khi Đỏ ở dưới. 0 trống, dương Đỏ, âm Đen. Trị tuyệt đối 1 Tướng, 2 Sĩ, 3 Tượng, 4 Mã, 5 Xe, 6 Pháo, 7 Tốt.
- a0 ở góc trái dưới của Đỏ. Chỉ số bằng (9 − hàng) × 9 + cột, cột a = 0. h2e2 là 70 → 67. Đổi hướng nhìn không đổi giao thức.
- rev tăng mỗi lần ghi thay đổi trạng thái ván, ply chỉ đếm lượt đã đi trên nhánh này. Tạm dừng không đổi ply. history đi từ khai cuộc, cần thêm initial_board và initial_turn cho thế tự chọn. legal là danh sách lệnh được đi lúc đó, rỗng khi paused hoặc finished. check xét bên đến lượt. Kết thúc có winner (red, black hoặc draw) và reason. Host quản lý riêng ghế, đồng hồ, người xem và log sự kiện.
- Bộ mẫu lấy từ RulesFactory của HTML do chủ dự án cung cấp. Chỉ là mẫu so sánh, không dùng làm trọng tài duy nhất. rev 0–4 có bốn lượt bình Pháo, lên Mã. rev 5 tạm dừng, rev 6 tiếp tục. Dùng board của rev 2 và con trỏ live 4 để kiểm tra xem lại.

## Lệnh và sự kiện

```json
{"v":1,"op":"move","match_id":"DT01","expected_rev":0,"request_id":"sample-01","move":"h2e2"}
```

Danh tính và ghế lấy từ phiên đã xác thực. Host kiểm tra quyền trước, tra yêu cầu trùng theo ván + danh tính + request_id trước khi so rev. Gửi lại cùng nội dung nhận lại biên nhận cũ. Đổi nội dung cùng mã trả id_conflict. Một request thành công trả {"ok":true,"applied_rev":1,"request_id":"sample-01"}. Ghi sự kiện, ảnh trạng thái, đồng hồ và biên nhận trong một giao dịch rồi mới phát thông báo. Khi nhận rev bị nhảy, tải lại trạng thái. Lỗi stale_rev, wrong_turn, illegal_move, paused, finished, forbidden không thay đổi bàn. Không tự gửi lại lệnh cũ với rev mới.

Các lệnh pause, resume, resign, undo dùng cùng vỏ lệnh. Undo chỉ dành cho ván được phép, ghi sự kiện mới, không giảm rev. Người xem dùng get_state, history và subscribe(after_rev), không được đi quân. Khi xem lại, con trỏ UI tách khỏi rev mới nhất.

## Engine

```json
{"op":"search","search_id":"s1","match_id":"DT01","rev":0,"state_ref":"states.json#0","limits":{"time_ms":500,"nodes":100000,"threads":1},"model":"baseline"}
```

state_ref chỉ dùng ở test, khi chạy truyền snapshot bất biến kèm lịch sử. Ví dụ phản hồi minh họa, không phải kết quả đã đo.

```json
{"op":"best","search_id":"s1","match_id":"DT01","rev":0,"move":"h2e2","score":{"kind":"cp","value":12},"pv":["h2e2"],"depth":3,"nodes":9800,"elapsed_ms":70,"model":"baseline"}
```

Điểm dương nghiêng Đỏ. kind mate dùng số lượt có dấu. Hết ván trả move null và reason. Các sự kiện info không được làm đổi ván. cancel(search_id) có thể gọi nhiều lần. Host từ chối kết quả sai bộ (match_id, rev, search_id), kiểm tra lại nước với Rules trước khi commit. Khi mất kết nối hoặc dừng ván phải hủy tìm kiếm. Bản đầu không yêu cầu UCI.
