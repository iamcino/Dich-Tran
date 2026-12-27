# M3 · Giải thế · giao ước puzzle-v1 (đề xuất A1)

A cung cấp kiểu Rust `dt_protocol::puzzle` và fixture độc lập. B duyệt trước khi
tích hợp thực tế; B sở hữu Rules, Host, catalog, proof và SQLite, A sở hữu wire,
giao diện, workspace/CI. Đây **chưa phải feature playable**. Không đổi
Snapshot/Command v1 hay projection Cờ úp v2, không thêm luật giả hoặc dữ liệu
thế kinh điển giả. Mọi id/version là chuỗi không rỗng theo Id hiện hành.

## 1. Capability và danh mục

Host cung cấp capability qua API riêng, ví dụ:

```json
{"v":1,"puzzles_v1":"catalog-2026-01","analysis_v1":true,"profiles_v1":true}
```

`puzzles_v1=null` nghĩa là không có danh mục. Nếu API không có/không hiểu hoặc
version không khớp, A chưa hiển thị Giải thế; phân tích/hồ sơ chỉ hiện nếu B
advertise capability đã chạy thật. Các capability độc lập để E4-T không phụ
thuộc NNUE hay MCP. Không hiệu lực chỉ vì có fixture. B kiểm tra quyền danh
tính qua Host, không coi profile_id do client truyền là bằng chứng quyền.

`PuzzlePublic` là projection duy nhất cho thư viện/tự giải: v, key (puzzle_id,
catalog_version), title, provenance (source_ref, rights: public_domain /
licensed / project_original, rights_ref), category (tactic/defence/endgame/other),
difficulty (easy/medium/hard), start, solver_side, goal, terms, verification
(verified/provisional). Không chứa đáp án, checksum đáp án, PV chuẩn hoặc
proof tree. Từ tự do không được ẩn nước giải trong title/metadata; B kiểm duyệt.
B chịu trách nhiệm quyền sử dụng, tính hợp lệ của thế, nguồn và kiểm định
chứ không suy ra đã kiểm chứng từ chuỗi source_ref. ID và catalog_version cố định
theo attempt, không cập nhật âm thầm khi sửa catalog.

Start:
- `{"kind":"fresh","board":[90 mã v1],"turn":"red"}` (hoặc black). Thế bắt đầu
  mới với lịch sử rỗng; Host xác nhận từ Rules, không suy bộ đếm từ FEN.
- `{"kind":"replay","initial_board":[...],"initial_turn":"red","history":[...],"board":[...],"turn":"black"}`
  chỉ reserved/projection; kiểm cơ học board/turn ở wire, B phải replay luật
  thật. **MVP chưa cho bắt đầu thế lịch sử**; không reset history để lách.
- MVP goal `red_win`, `draw`, solver_side Red, verified + fresh; chưa mở
  mate-in-N, hướng solver khác hoặc ván historical. Thế có lượt Black trước
  vẫn nhận nếu B xác thực, engine đi đúng lượt. Không thêm mục tiêu vào ruleset.
- `RuleTerms`: ruleset (casual-v1/wxf-2018/cxa-2020), pace standard/rapid,
  rule_edition số dương. B kiểm đúng edition/pace được hỗ trợ và từ metadata thật.
  Wire không tự hạ edition/ruleset hoặc dùng bản hiện hành thay ván cũ.

Gói JSON `puzzle-v1.json` chứa **fixture tổng hợp của dự án** gồm thắng (đường
khác) và hòa bắt buộc, không phải danh mục thế cờ kinh điển dùng khi phát hành.
Không copy fixture vào tài nguyên ứng dụng. Rust test kiểm thật với dt-rules:
hai đường b7b9 (chiếu hết) và a8f8 (hết nước) đều thắng trong một nước; e0e1
bắt quân cuối dẫn no_winning_chance ở WXF theo Terms. Đây là bằng chứng test
contract/Rules tổng hợp, không chứng minh mọi thế kinh điển.

## 2. Ván và attempt

`StartAttempt {v,puzzle,profile_id,request_id}` bắt đầu **self_solve**; B cấp
attempt_id/match_id, khóa key/goal/Terms bền cùng setup và dùng ghế engine thật.
UI không tự gọi FEN rồi nhãn “đã giải”. `AttemptView` chứa attempt_rev riêng
cho metadata, profile_id, puzzle key, mode self_solve/study, phase active/
submitted/finished/cancelled, goal, solver_side, terms, Snapshot v1 hiện tại,
highest_hint none/idea/move và solution_seen. Thế gốc phải hiện trong
initial_board/initial_turn của Snapshot. History/ply/rev, winner/reason, legality
vẫn do Host. Match rev tăng khi đi/ván đổi, attempt_rev tăng khi metadata đổi
(hint/reveal/submit/phase); hai số không buộc đồng nhất.

`AttemptCommand` (tag op bên trong action, không thay Command cũ):

```json
{"v":1,"attempt_id":"A01","expected_attempt_rev":3,"expected_match_rev":7,
 "request_id":"reveal-01","action":{"op":"reveal_solution"}}
```

| action | Điều kiện/đầu ra B |
|---|---|
| hint {level:idea/move} | Chỉ self_solve được phép và người đến lượt; engine tìm độc lập đúng bối cảnh, giới hạn; cấp gợi ý đã dùng ghi bền, không đọc lời giải chuẩn. |
| submit {} | Chốt lịch sử/attempt rev và **pause/freeze hoặc finished** match trước khi phát job đánh giá. Chưa kết thúc theo luật thì provisional, kể cả có proof thế còn lại; không sửa winner. |
| reveal_solution {} | Chỉ khi người dùng kích hoạt Học lời giải; pause/freeze hoặc finished match, ghi mode study + solution_seen bền **trước** trả StudyView. |
| retry {} | Tạo attempt_id mới (old ID giữ lịch sử), reset thế đúng version; không xóa cờ đã xem đáp án của profile/puzzle/version. |
| cancel {} | Hủy search/analysis và attempt, không tự cấp điểm; không hạ rev. |

Host kiểm tra danh tính/quyền, request-id idempotency trước rev, cả
expected_attempt_rev và expected_match_rev; stale/forbidden không ghi và UI
không tự retry. Phép đi thật vẫn `Command::Move`, không thể đi bằng action
học/analysis. B đảm bảo transition theo tài liệu, phân tích không can thiệp
đồng hồ/engine đang đi. Consumer A sử dụng `AttemptView::updates`: cùng
attempt/key/profile/match/Terms, trạng thái không lùi, cả rev không giảm, cờ
đã xem và highest_hint không giảm; retry là phản hồi tạo attempt mới có chủ
đích. Host đảm bảo sticky xuyên retry và phục hồi mất điện. Ở equal attempt rev
metadata phải giữ nguyên; state chỉ được thay khi match rev tăng.

Điều kiện MVP: Match đã paused/recovered được xem lại nhưng không tư vấn khi
không có quyền; học và submit luôn freeze. Ván thi đấu hai người không sử dụng
các action này. Cấm UI tạo chế độ giả bằng dữ liệu sample.

## 3. StudyView · ranh giới đáp án

Kho lời giải riêng B: solution_version, checksum SHA256 viết thường, cây/nhánh
và proof đủ phòng thủ, nguồn/kiểm định. Cây chuẩn dùng để đối chiếu sau khi
engine tự giải, không đưa vào AnalysisJob/Search. `StudyView` là projection
chỉ đọc (v,puzzle key,attempt_id,attempt_rev,solution_version,solution_sha256,
lines [{moves,winner,explanation}]); các line là nội dung học, không đồng nghĩa
chứng minh mọi phòng thủ. Chỉ trả sau reveal được cho phép, same exact attempt
mode study và solution_seen=true; `validate_for` từ chối self-solve/stale/wrong
puzzle. Không trộn StudyView vào PuzzlePublic, AttemptView, UIA của menu, engine
job hay log tự giải. Serde deny_unknown_fields đóng cấu trúc projection.
Host giữ quyền đọc thật, không dựa vào validate phía UI để làm bảo mật. Offline
không ngăn người truy cập trực tiếp filesystem; tránh vô tình lộ đáp án trong
app. Quá trình học không phải attempt độc lập.

## 4. AttemptAssessment · đối chiếu và điểm

Kết quả gắn attempt_id + attempt_rev + puzzle key. Vì MVP fresh, số nước người
giải tính từ committed history/initial_turn, không lấy tổng ply. B chấm ở source
đã submit/frozen hoặc finished; `status`: solved_verified, not_solved,
provisional, cancelled; `evidence`: proven, observed_terminal, estimated,
unknown; `comparison`: matched, equivalent, better, different, unproven.
Provisional/không đạt/hủy không được có điểm hoàn thành hay independent_eligible.
Observed_terminal chỉ khi Host kết thúc đúng mục tiêu/lý do hợp lệ; thắng do
timeout/resign/agreement hoặc đối phương phạm luật lặp không phải lời giải.
Đỏ thắng chỉ nhận checkmate/no_moves; mục tiêu draw nhận cả Đỏ thắng theo
hai reason này hoặc hòa bắt buộc (repetition/no_capture/no_winning_chance).
Điểm hoàn thành và independent_eligible chỉ khi ván đã finished theo luật và
có ít nhất một nước người giải đã đi. Nộp khi chưa kết thúc luôn provisional
(kể cả proof thắng thế gốc/còn lại); không đánh đồng chứng minh thế với người
chơi hoàn thành. Wire chặn mâu thuẫn rõ ràng, B kiểm chứng goal/rules/nguồn
và không dùng một PV làm proof. Không sửa winner/reason chính thức.

Matched nghĩa là các nước thực tế của người giải nằm trong tập phương án
tham chiếu đã kiểm chứng tương ứng với các phòng thủ thực tế (không bắt buộc
một biến in trong sách). Khớp đường tham chiếu không tự chứng minh đã giải.
Equivalent/Better bắt buộc status verified + evidence proven: kiểm chứng
đường khác đạt mục tiêu với phòng thủ cần xét, nếu metric “tốt hơn” dùng cùng
quy ước với reference và B ghi bằng chứng. Đỏ thắng ở thế hòa là đạt mục tiêu,
nhưng chỉ gọi phương án tốt hơn khi B chứng minh theo đối kháng đúng luật;
thắng quan sát do máy đi yếu không tự thành proof. Không tuyên bố tối ưu từ search
hữu hạn. Trả solution_version để audit, không trả cây lời giải nếu chưa học.
optimal_solver_moves nullable: chỉ khi thước đo độ dài tối ưu có ý nghĩa đã
xác minh. points nullable, max_points dương và score không vượt trần; scoring
version ở AnalysisJob. Independent_eligible chỉ self-solve không gợi ý, chưa
từng xem lời giải. Gợi ý có thể cho điểm trợ giúp nhưng không là mẫu độc lập.
Đã xem đáp án chỉ học/ghi tiến độ, không nhận điểm tự giải. Dedup best score
profile+puzzle+version và cố định scoring_version, đừng farm nhờ retry.

Công thức thử trong plan (100/200/300, hiệu quả 70/30, hint multiplier
1/.85/.60) là đề xuất cần B hiệu chuẩn cùng Cino; transport chưa tự tính điểm.
A hiển thị điểm do B trả thật, không tự suy diễn proof/điểm/rating từ fixture.

## 5. Bàn giao cần B triển khai

Catalog có quyền + 3 thế đầu verified (thắng, hòa, đường khác); Host API
capabilities/catalog/start/state/attempt command/study riêng, dữ liệu lưỡng hướng
qua fixtures, migration/replay/pause/close/reopen, sticky solution_seen,
điểm retry idempotent, phân quyền và cancel/analysis. B chọn tên phương thức
Rust/CLI chính thức rồi thống nhất với A. Chỉ advertise capability sau khi
tất cả điều kiện chạy thật. A nối desktop sau đó; trước đấy không hiện chế độ.
