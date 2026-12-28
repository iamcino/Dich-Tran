# Dịch Trận Web đầy đủ — kế hoạch A (khác Web QA tĩnh)
Cino yêu cầu đủ chức năng desktop; domain cotuong.cino.work do đội VPS quản lý. Đội A bàn giao phiên bản build/API; không SSH, không tự triển khai public. Không chuyển dữ liệu test vào engine nếu không có đồng ý và bộ nhập/kiểm lại của đội B.

## Kiến trúc
- UI và renderer Cino UI/WASM cùng mã chia sẻ với Web QA; **đừng dùng Position cục bộ để thay Host** trong chế độ đầy đủ. WASM nhận snapshot v1 hoặc Co-up v2 đã được kiểm tra bằng dt-protocol, dùng legal moves do Host cung cấp và trả intent; mọi lệnh/revision/receipt do Host thật xử lý. Chỉ góc nhìn public của cờ úp.
- Cầu HTTP same-origin thử nghiệm gọi binary cino-host nguyên bản từng dòng JSON. Mỗi cookie khách riêng (ngẫu nhiên 256 bit, HttpOnly/SameSite Strict/Secure dưới TLS), một cơ sở SQLite riêng, identity cố định phía server. Chặn subscribe trộn dòng, giới hạn worker/body/session, giữ idempotency và receipt. Loopback mặc định. Mở lại từ SQLite, không dùng localStorage giả lịch sử. Chưa là server production: phải triển khai quản trị vòng đời DB/retention, rate limiting IP, quota disk, HTTPS reverse proxy, capacity test, session revocation, chính sách quyền riêng tư trước public. Không ghi telemetry ngoài các game/hồ sơ cần thiết của phiên.
- Web QA tĩnh vẫn chạy riêng không server; web-full sẽ có UI riêng sử dụng cùng tài sản, không đưa thông báo đầy đủ khi còn thiếu.

## Các gate triển khai
1. **W1 — Transport và render thẩm quyền**: lệnh Host thật, 2 phiên cách ly, đồng hồ, revision, idempotency, máy thật, Cờ úp public, hình ảnh từ v1/v2, catalog 1273, profile và reopen. Test `gateway-test.mjs` với binary chính, không mock.
2. **W2 — Ván thường/úp**: đấu máy/hai người, ba luật, lựa chọn bên, đồng hồ nhanh/chớp, pause/resume, đi lại theo luật, hòa/thua, đảo bàn, hint, lưu/mở lại, review, captured trays, chấp quân/chấp nước/FEN, quick play. UI chỉ có hành động đúng theo state Host; không tự ghi nước. Auto dùng capability/level thật, không giả khó hơn Khó.
3. **W3 — Giải thế/hồ sơ**: catalog cuộn/lọc, start/reopen, self-solve, hint, study reveal có xác nhận, submit/retry/cancel, analysis/report thật, xếp hạng và tiến bộ; không gửi đáp án trước reveal, không điểm trước terminal, xem lại không tăng điểm.
4. **W4 — Tương tác & chất lượng**: chuyển động/âm vật liệu/voice, bản nhạc nguyên tác được Cino duyệt, UI accessibility + 320/390/landscape, user tests, an toàn session, production load/QA và tài liệu triển khai cập nhật gửi đội VPS. Engine tự học dùng B AutoUpgrade và dữ liệu opt-in *đã kiểm chứng*, không cho mỗi guest ghi đè model chung; phần này cần tích hợp/policy B.

## Kiểm thử W1 tại repo
```bash
cargo build --locked -p dt-host --bin cino-host
node web-full/build.mjs
node web-full/gateway-test.mjs target/debug/cino-host
node web-full/ui-test.mjs target/debug/cino-host
```
Chạy cầu HTTP thử nghiệm:
```bash
node web-full/gateway.mjs target/debug/cino-host /path/private-dt-dev-data web-full/dist
```
Cầu chỉ listen 127.0.0.1, port 4174. Dùng native Host thật. Web Full có bản UI W2 đang phát triển: ván thường/đấu máy/Cờ úp, đồng hồ/lưu/mở lại, FEN, hồ sơ thật; chưa đạt toàn bộ W2–W4. Web QA tĩnh không tự chuyển sang chế độ full. Không đưa các tệp DB vào thư mục dist.

### Gate W4 vòng đời dữ liệu
Kiểm thử hết hạn phiên phải giải phóng slot; không xóa Host đang bận hay ván còn được phép khôi phục. Chính sách retention/xóa tài khoản và quota disk phải được đội vận hành chốt trước public. Telemetry tự nguyện tách khỏi lưu ván; pilot engine đánh giá các kết quả giải/gợi ý/bỏ cuộc trên tập thế có pin phiên bản, không tự promote model.
