# Giao thức v1 · M0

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

Điểm dương nghiêng Đỏ. kind mate dùng số lượt có dấu. Hết ván trả move null và reason. Các sự kiện info không được làm đổi ván. cancel(search_id) có thể gọi nhiều lần. Host từ chối kết quả sai bộ (match_id, rev, search_id, model), kiểm tra lại nước với Rules trước khi commit. Khi mất kết nối hoặc dừng ván phải hủy tìm kiếm. Bản đầu không yêu cầu UCI.

## Dùng dt-protocol 0.1.0

Các crate ngang hàng khai báo `dt-protocol = { path = "../protocol" }`. Giao thức JSON chỉ dùng ở biên. Không thêm Serde vào vòng tìm kiếm. Ví dụ tại tests/v1.rs trong crate.

- Dùng Snapshot::decode(bytes) để đọc một ván. Nếu đọc danh sách bằng from_slice, gọi validate() trên từng bản ghi trước khi dùng. to_vec ghi JSON UTF-8. So giá trị JSON sau khi đọc lại, không phụ thuộc khoảng trắng hay thứ tự khóa.
- Snapshot và Command bắt buộc có v = 1. Các kiểu con và thông điệp engine dùng ngữ cảnh v1 của kênh nội bộ, giữ định dạng ví dụ cũ. API từ bên ngoài phải chọn phiên bản trước khi chuyển tới kênh này. ID không được trống hoặc chứa ký tự điều khiển.
- EngineRequest::Search thật dùng trường state chứa Snapshot thay cho state_ref. Ba giới hạn đều dương. Sau khi giải mã, gọi validate() cho EngineRequest và Receipt. Receipt lỗi có ok=false, request_id và error. Trường hợp hủy trả {"op":"cancelled","search_id":"s1"}.
- D giữ Search request bất biến và dùng `matches_active_search` cho info, `candidate_for` cho best. Truyền `None` ngay khi hủy (không chờ cancelled). Phải giống cả snapshot, search_id, match_id, rev và model; PV nếu có phải bắt đầu bằng move. Khi dùng fallback độ sâu 0, PV có thể rỗng. Tiêu thụ request trước khi gửi nước, không dùng lại best. `candidate` cũ còn tương thích nhưng không đủ kiểm tra model. Sau khi lọc, D gọi B kiểm luật và ghi với điều kiện rev chưa đổi. Chỉ D cấp rev mới. Crate giao thức không cấp quyền, không giữ trạng thái phiên, không sinh nước đi và không chống gửi trùng thay cho Host.
- B thay luật phải đổi mã ruleset. D, E, G và H không đổi hướng tọa độ trên dây. Bất kỳ thay đổi phá tương thích nào cần fixture mới, kế hoạch đọc dữ liệu cũ và duyệt từ A.

## M1 · mã luật và lý do kết thúc (v1)

Mã `ruleset` cố định cho cả ván, được Host chọn khi tạo và giữ trong mọi
Snapshot/Saved game; không đổi luật giữa ván. Nếu người chơi không chọn,
mặc định vẫn là `casual-v1`. Từ v1, đội A chấp nhận thêm hai mã:

| Mã | Bộ luật |
|---|---|
| `casual-v1` | Luật phổ thông, mặc định M1, không đổi thuật toán |
| `wxf-2018` | World Xiangqi Rules 2018 |
| `cxa-2020` | Luật Trung Quốc 2020; tính cờ nhanh theo đồng hồ |

Sau khi PR #11 được nhập, Host gọi `dt_rules::Position::outcome_at` theo mã
đã lưu và nhịp ván. Với CXA, thời gian cơ bản mỗi bên ≤ 15 phút dùng
nhịp cờ nhanh (gồm Nhanh 10+5 và Chớp 5+3); lớn hơn dùng nhịp tiêu
chuẩn. WXF không dùng ngưỡng riêng CXA. Không tự hạ mã lạ xuống
casual-v1. Ván WXF/CXA luôn `allow_undo=false`; ván thi đấu có đồng
hồ với hai danh tính khác nhau không tự pause (forbidden, chỉ trọng tài),
ván cục bộ một danh tính giữ hai ghế vẫn được pause.

Mã lý do chuẩn khi `status=finished`:

| reason | winner |
|---|---|
| `checkmate`, `no_moves` | Bên thắng |
| `repetition`, `no_capture` | `draw` |
| `perpetual_check`, `perpetual_chase` | Bên không phạm luật, chỉ WXF/CXA |
| `timeout`, `resign` | Bên còn lại |
| `early_repetition` | `black`, chỉ CXA 4.3: trong 25 hiệp đầu, lặp không ai phạm, Đỏ không đổi nước sau yêu cầu |
| `no_winning_chance` | `draw`, hai bên hết khả năng thắng |
| `agreement` | `draw`, lời đề nghị hòa được đối phương chấp thuận |

`rulesets.json` là fixture mã; `dt_protocol::Ruleset` và `EndReason`
đối chiếu nó. Trường wire `reason` vẫn là chuỗi để đọc lại ván cũ hoặc
mã mới chưa biết; render lý do lạ bằng thông báo trung tính. Lý do dừng
(ví dụ `agent_offline` trong DT01) không phải lý do kết thúc. Dữ liệu
DT01 casual-v1 và lệnh JSON v1 cũ không thay đổi. Client cũ không nhận
được mã luật mới phải báo không hỗ trợ, không tự suy diễn. Khi chưa hỗ
trợ chọn hai bộ luật, chỉ khởi tạo casual-v1.


## Mở rộng giao ước: đề nghị hòa (đội B triển khai Host)

Ba lý do mới có mã Rust `EndReason`. `Snapshot::validate` kiểm
`early_repetition` chỉ CXA và thắng Đen, hai lý do hòa phải winner draw.
Không đổi kết quả ván cũ, không tự diễn giải code chưa biết.

Hai lệnh dùng vỏ v1 hiện có, danh tính lấy từ phiên, không tự khai bên:

```json
{"v":1,"op":"offer_draw","match_id":"DT01","expected_rev":4,"request_id":"draw-offer-01"}
{"v":1,"op":"answer_draw","match_id":"DT01","expected_rev":5,"request_id":"draw-answer-01","accept":true}
```

- Kiểu `DrawAction` / `DrawCommand`, `WireCommand` giải mã cả lệnh cũ
  và hai lệnh mới, fixture `draw-negotiation.json`. `accept` bắt buộc
  boolean. Host tích hợp `Host::submit_wire(WireCommand::Draw(...))`;
  `Host::submit(Command)` vẫn dành cho lệnh cũ.
- Chỉ người ngồi ghế trong ván active được đề nghị; không có lời đề nghị
  đang chờ mới tạo. Chỉ đối phương được trả lời, không có lời chờ thì
  forbidden. Một danh tính giữ hai ghế: người đề nghị là bên đến lượt,
  câu trả lời là một xác nhận riêng cho ghế đối phương.
- Lời đề nghị đang chờ: `DrawOffer { offered_by, offer_rev }` do Host
  lưu bền và cung cấp trong `MatchState.draw_offer`; không
  chèn trường mới vào Snapshot v1. Lời đề nghị/reject tăng
  rev nhưng không đổi ply/board/turn hay cộng giờ. Nước hợp lệ của
  bên nhận lời đề nghị tự từ chối, lời của bên đề nghị không tự đổi lượt.
  Hoãn nước xóa lời chờ gắn với thế vừa bị gỡ.
- Paused/recovery giữ lời chờ; `answer_draw` mới trả `paused` cho tới khi
  ván được tiếp tục rõ ràng. Dùng rev hiện tại sau resume. Replay request ID
  đã nhận vẫn trả biên nhận cũ theo quy định chung.
- CXA: không được đề nghị trong 25 hiệp đầu của khai cuộc, kể cả chấp
  quân được coi là khai cuộc; chỉ đề nghị trong giờ của mình; bị chặn
  khi đã đề nghị nhiều hơn đối phương. Cờ thế không biết số hiệp trước
  khai cuộc nên không áp giới hạn 25 hiệp nếu không phải thế khai cuộc.
- WXF: hai danh tính riêng chỉ đề nghị sau nước của mình (khi tới lượt
  đối phương); một danh tính giữ cả hai ghế đề nghị thay bên tới lượt.
  Không đề nghị hai lần liên tiếp khi đối phương chưa đề nghị ở giữa.
  Xác nhận hòa theo Host, trọng tài ngoài ứng dụng không được giả lập.
- Accept kết thúc atomically với `status=finished,winner=draw,reason=agreement`,
  legal rỗng, dừng đồng hồ và xóa lời chờ. Decline xóa lời chờ, ván
  tiếp tục. Kết thúc do luật/hết giờ cũng xóa lời chờ. Quyền, stale_rev,
  idempotency, request_id và journal theo quy định chung.
- Đội B triển khai CXA 4.3, hòa khi cả hai chỉ còn Tướng/Sĩ/Tượng trong
  WXF/CXA, state machine hòa và SQLite/replay (PR 14). Bản lưu cũ giữ
  edition luật ban đầu; bản mới nâng schema và không mở lại bằng bản cũ.
  Không dùng chung DB kiểm thử giữa bản cũ và bản nâng schema.


## Cờ úp · v2 riêng

Xem [giao ước cờ úp v2](co-up-v2.md) và fixture [co-up-views.json](co-up-views.json).
Không đổi Snapshot/Board/Ruleset v1. Lệnh Move/Receipt giữ v1; Host
xác thực người xem rồi mới chiếu trạng thái. Dùng module dt_protocol::co_up.

## M3/E4-T · Giao ước đề xuất A1 (chưa có Host triển khai)

- [Giải thế / puzzle-v1](puzzles-v1.md): capability, catalog public, attempt
  metadata, reveal có chủ đích, đối chiếu mục tiêu và điểm có chứng cứ.
- [Phân tích / analysis-v1](analysis-v1.md): job chỉ đọc gắn immutable source,
  chấm từng nước có độ bao phủ/độ tin cậy, hồ sơ local. Không đổi Snapshot,
  Command v1 hoặc co-up v2; không bật chế độ bằng fixture.
