# Dịch Trận Web đầy đủ — kế hoạch A (khác Web QA tĩnh)
Cino yêu cầu đủ chức năng desktop; domain cotuong.cino.work do đội VPS quản lý. Đội A bàn giao phiên bản build/API; không SSH, không tự triển khai public. Không chuyển dữ liệu test vào engine nếu không có đồng ý và bộ nhập/kiểm lại của đội B.

## Kiến trúc
- UI và renderer Cino UI/WASM cùng mã chia sẻ với Web QA; **không dùng Position cục bộ thay Host trong ván Host**. Ván riêng trên thiết bị có route/trust khác, xem mục Local-first. WASM nhận snapshot v1 hoặc Co-up v2 đã được kiểm tra bằng dt-protocol, dùng legal moves do Host cung cấp và trả intent; mọi lệnh/revision/receipt do Host thật xử lý. Cờ úp tại chỗ dùng public; đấu máy dùng view ghế người chơi do Host xác thực, không nhận view ghế máy.
- Cầu HTTP same-origin thử nghiệm gọi binary cino-host nguyên bản từng dòng JSON. Mỗi cookie khách riêng (ngẫu nhiên 256 bit, HttpOnly/SameSite Strict/Secure dưới TLS), một cơ sở SQLite riêng, identity cố định phía server. Chặn subscribe trộn dòng, giới hạn worker/body/session, giữ idempotency và receipt. Loopback mặc định. Mở lại từ SQLite, không dùng localStorage giả lịch sử. Chưa là server production: phải triển khai quản trị vòng đời DB/retention, rate limiting IP, quota disk, HTTPS reverse proxy, capacity test, session revocation, chính sách quyền riêng tư trước public. Không ghi telemetry ngoài các game/hồ sơ cần thiết của phiên.
- Web QA tĩnh vẫn chạy riêng không server với `local-search` (có mạng học); Web Full dựng `host-projection` riêng, chỉ giữ renderer/luật đọc snapshot/âm thanh, không chứa engine tìm nước hoặc mạng học. Hai `build.json` có cùng head/SIMD nhưng khác kind và SHA-256; khi đóng góp Full vẫn dùng SHA Full. Bản QA được giữ độc lập, thuận lợi cho chế độ local Worker tải theo nhu cầu về sau; không giả định kết quả local đủ thẩm quyền cho ván Host.

## Các gate triển khai
1. **W1 — Transport và render thẩm quyền**: lệnh Host thật, 2 phiên cách ly, đồng hồ, revision, idempotency, máy thật, Cờ úp public, hình ảnh từ v1/v2, catalog 1304, profile và reopen. Test `gateway-test.mjs` với binary chính, không mock.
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
Cầu chỉ listen 127.0.0.1, port 4174. Dùng native Host thật. Web Full có bản UI W2 đang phát triển: ván thường/đấu máy/Cờ úp, đồng hồ/lưu/mở lại, FEN, hồ sơ thật; chưa đạt toàn bộ W2–W4. Web Full có Cờ úp với máy thật, chọn màu và năm mức; chưa có gợi ý Cờ úp. Web QA tĩnh không tự chuyển sang chế độ full. Không đưa các tệp DB vào thư mục dist.

### Gate W4 vòng đời dữ liệu
Kiểm thử hết hạn phiên phải giải phóng slot; không xóa Host đang bận hay ván còn được phép khôi phục. Chính sách retention/xóa tài khoản và quota disk phải được đội vận hành chốt trước public. Telemetry tự nguyện tách khỏi lưu ván; pilot engine đánh giá các kết quả giải/gợi ý/bỏ cuộc trên tập thế có pin phiên bản, không tự promote model.

### W4 guest retention and capacity (proposed pre-deployment policy)

- Each guest has a server-side lease, renewed on successful authenticated activity and after work finishes. Idle cookie lifetime is 30 days by default; expired credentials return 401 and cannot reuse their former database. A busy request or a Host still closing must never be purged.
- Active sessions, stored sessions, concurrent Hosts and requests/new sessions per minute are bounded. A database without a valid lease is retained rather than silently deleted. Current default is **retain expired data**, with a separate stored-directory cap. For a public deployment, the owner must approve a retention period, user notice and storage plan; only then may operations enable `DT_WEB_PURGE_EXPIRED=1`. That opt-in removes only known expired, idle guest directories. Do not enable it against an existing data directory without reviewing retention and backup policy.
- All data stays separate from Web QA's explicit #39 opt-in training upload. No session database is automatically exported to the engine training corpus.
- This gateway is a single process over a private data root; do not run multiple replicas over the same root. Production reverse proxy must add per-client burst and body limits, TLS, disk quota, process memory/CPU limits and monitoring; this local gateway alone is not a production load certification.

Local load gate: `node web-full/load-test.mjs target/debug/cino-host`.
Eight guest sessions with a four-Host limit, four concurrent real opening
moves, 48 polls, idle worker recycling and preserved independent databases
with the same match id. The local run on Linux returned 4 accepted/4
capacity refusals, engine calls 85–303 ms, poll p50 16.5 ms/p95 59.9 ms.
This is a capacity/functional gate, not production VPS sizing or SLA.

### Cờ úp đấu máy (Host thật)

- Menu chính → Cờ úp → Đối thủ: Đấu với máy. Chọn Đỏ/Xanh và Dễ, Vừa, Khó, Thích nghi hoặc Kỳ Tiên (điểm cờ úp tính riêng), Đỏ đi trước. Khi chơi Xanh máy tự đi khai cuộc. Ván được lưu độc lập và mở lại với ghế máy.
- HTTP `create_co_up` nhận `engine: {side,level}` như đấu thường. Khi tới lượt máy dùng `co_up_engine_move` kèm `expected_rev`; chỉ nhận biên nhận, không bao giờ gửi job hoặc PV của ghế máy. Đọc `view` (không truyền `viewer`) để nhận đúng snapshot v2 do Host định quyền.
- Khi hai người tại chỗ, Host trả public. Khi một người đấu máy, Host trả đúng ghế người chơi. Mọi yêu cầu `viewer` tường minh qua HTTP đều bị hạ về public, kể cả yêu cầu ghế máy. `view_history` cùng quy tắc. Gateway không nhận raw journal, subscribe, dữ liệu engine job, hay danh tính do client tự chọn.
- WASM entrypoint public vẫn từ chối private view. Full client kiểm tra ghế đã được Host phân công, rồi commit đúng projection v2; khay quân úp vẫn niêm mặt. Chỉ hiện danh tính quân úp **người chơi đã tự bắt** ở nhãn riêng; review lùi trước capture sẽ ẩn. Máy không đọc board bí mật, Web không mô phỏng nước đi.
- Cờ úp không có hint, chấp quân/nước, đóng góp kỳ phổ hoặc chấm điểm ván thường; không thay lựa chọn Chơi nhanh của cờ thường.

Kiểm qua `gateway-test.mjs`: hai màu × ba mức, giao việc và nước máy thật, rev cũ và lượt sai bị từ chối, receipt không mang dữ kiện bí mật, view công khai/ghế hợp lệ, khôi phục SQLite. `ui-test.mjs`: chọn chế độ, hai màu, mất biên nhận máy sau commit, khôi phục không gửi lại, xem lại và mở ván lưu. Chạy với binary Host và WASM đã build.

### Hướng dẫn luật
Nút i cạnh mục Luật mở `rules.html` ở thẻ riêng, đúng mục Phổ thông/WXF/CXA/Cờ úp. Footer cũng có đường dẫn. Trang dùng CSS và tài sản nội bộ, không gọi dịch vụ ngoài; không đổi ván, lượt, đồng hồ, ruleset hoặc lựa chọn. Kỳ phổ giữ số nước và dấu mở/đóng cùng hàng trên màn hình hẹp. Nhãn khay quân dùng “Đỏ ăn: N” / “Xanh ăn: N”.

Chạy kiểm tra bố cục bằng Chromium thật sau khi build:

    node web-full/browser-test.mjs <cino-host> <Chrome hoặc Edge>

Test tạo đúng hai nước qua bàn cờ và Host thật, kiểm tiêu đề kỳ phổ ở 320/390/844/1280 CSS px, link luật mở thẻ đúng mục, quay về menu qua logo và không còn Chơi nhanh trong ván. Chỉ lưu ảnh khi đặt `DT_QA_SCREENSHOTS`.

Kết ván: ấn chương thắng/thua/hòa theo snapshot Host, có lý do tiếng Việt, chỉ đóng dấu sau khi nước cuối được xác nhận và animation đi quân xong; có thể đóng để xem bàn cờ. Không lặp lại hiệu ứng khi xem lại, poll hoặc mở ván cũ, hỗ trợ prefers-reduced-motion. Bỏ nhắc chạm quân khi chơi bình thường; vẫn giữ gợi ý theo yêu cầu, lỗi, lượt máy, chiếu và thông báo kết nối.

### Mạng đánh giá và đóng góp Web

- `cino-host` nạp model kèm bản phát hành trước khi mở/tạo ván. Dễ, Vừa, Khó, Thích nghi và Kỳ Tiên của ván thường mới đều dùng model này; chính Host giữ chính sách mức chơi. Test gateway kiểm `best.model` với ID trong `crates/engine/models/bundled.json`, không suy từ tên mức chơi. Không chạy AutoUpgrade cho từng guest, không thay model bằng dữ liệu khách.
- Intake v2 hiện nhận kỳ phổ đấu máy ở Dễ, Vừa, Khó. Thích nghi / Kỳ Tiên vẫn chơi bình thường, nhưng không hiện đề nghị đóng góp cho đến khi hợp đồng intake hỗ trợ đúng giá trị `auto` / `master`. Không đổi nhãn mức chơi thành mức khác để gửi. Giữ intake OFF theo gate VPS.

## Local-first (ván Phổ thông đấu máy không giờ)

- Trang và menu mở khi renderer sẵn, không tạo session Host trước lựa chọn của người chơi. Chơi nhanh mặc định máy trên thiết bị, nhớ thiết lập thành công gần nhất; Phổ thông, khai cuộc chuẩn, không giờ, cấp cố định Dễ/Vừa/Khó/Kỳ Tiên có tùy chọn **Thiết bị này** mặc định. Có thể chọn Host rõ ràng nếu muốn; WXF/CXA, có giờ, Auto, chấp/FEN, Cờ úp, hai người tại chỗ (round này), Cờ thế/chấm điểm chính thức và agent Host/API vẫn đi đường Host hiện hành. Không biến ván đang chơi sang nguồn khác. Worker lỗi báo lỗi, người dùng thử lại hoặc chọn **ván Host mới**.
- Device route: `web-local-engine` riêng, WebAssembly SIMD/scalar theo feature detection, xác thực SHA-256 + model bundled; chỉ tải khi chọn local; chỉ một Worker một game, hủy bằng terminate, local model cache trong Worker. Các mức fixed dùng model mới nhưng ngân sách local và không đồng nhất profile/style/full-strength Host. Không cần đăng nhập hoặc slot native server. Renderer 2.5D vẫn dùng projection chung. `local-game.mjs`: Worker verify đầy đủ UCI history bằng dt-rules, kiểm expected ply/FEN, trả board/turn/legal/outcome; chỉ tạo projection hiển thị, **không tạo receipt Host**. Journal IndexedDB schema 1, id `local-*`, CAS revision, giới hạn 64 ván/2048 ply, xóa riêng ván xác nhận và CAS, không tự loại ván khi đầy; không giả chống sửa dữ liệu client. Pause/resume, đi lại, xem lại, xin thua, kết quả tự nhiên, một nút xuất TXT chỉ sau kết thúc; model cũ sau update chỉ xem/xuất bằng replay, không tự chuyển net. Không giờ; không cam kết persistence nếu người dùng xóa site data/private browsing. Không chạy chế độ local đối với ván đã có Host.
- Ván local có nhãn không xếp hạng; không gửi API, không donation, không chấm điểm chính thức; `eligibleContribution` từ chối nguồn local kể cả khi mở intake. Không đưa local ID vào HTTP Host. Mọi kết quả local `verified_by_host=false`; không nhập canonical training hoặc điểm. Ván đã lưu local mặc định đọc IndexedDB, nút riêng tải ván Host. Giữ intake OFF theo gate VPS.
- Test thật Chromium bằng Playwright dev-only (npm lock riêng): `cd web-full; npm ci --ignore-scripts; CHROME=/path/to/chrome node local-first-browser-test.mjs; CHROME=/path/to/chrome node local-first-capacity-test.mjs ../target/debug/cino-host`. Các cổng: API bị chặn mà vẫn start/red/black/capture/review/export/reload/resume/undo/cancel/stale; 4 native Host slot bận + browser thứ 5 local không tạo session hoặc request Host, vẫn có cảnh báo khi chọn Host. CI chạy cả test Host cũ và hai gate mới. Chưa phải benchmark điện thoại thật: CPU/RAM và pin cần lấy số trên Android/iPhone, render GPU riêng. Không tự deploy VPS.
