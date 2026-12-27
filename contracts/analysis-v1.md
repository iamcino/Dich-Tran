# M3 / E4-T · Phân tích và đánh giá người chơi (analysis-v1, đề xuất A1)

Đọc `puzzles-v1.md`, `engine-integration-m2.md` và spec E4 gốc. Kiểu Rust
`dt_protocol::analysis` không gọi Rules/engine/Host; B implement bộ phân tích
và chấm điểm thật, A quản lý contract/test/desktop. Đây là kênh **chỉ đọc**, không
là EngineRequest::Search/EngineEvent::Best hay Command v1 và không có quyền đi.
Giữ E4-N NNUE tùy chọn, không yêu cầu NNUE để có solver/phân tích.

## 1. Phân tích source và binding

`AnalysisJob`: v=1, analysis_id, source, source_sha256, model (ID), eval_version,
scoring_version, limits (time_ms,nodes,threads dương). Với job puzzle,
eval_version phải nhận diện cả phiên bản thuật toán solver/evaluator thực sự
chạy (ví dụ puzzle-solver-1); không tái sử dụng khi solver đổi. Chưa tách trường
solver_version riêng để không phá job đã ghép thử. source tagged kind:
- game {state: Snapshot v1 finished, subject: red/black, profile_id nullable,
  terms: RuleTerms nguồn thật}; **không phân tích ván active** hoặc tự gán
  hồ sơ cho hai ghế cùng danh tính. profile_id null thì xem báo cáo, không
  cập nhật hồ sơ người chơi.
- puzzle {attempt: AttemptView self_solve đã submit/frozen hoặc finished};
  source chỉ có lịch sử đã xảy ra, goal/Terms và metadata attempt, không đáp
  án/reveal/solution. Chỉ Host cấp job sau điều kiện submit; chế độ học dùng
  StudyView, không giả làm chấm tự giải.

B cung cấp source_sha256 từ biểu diễn canonical của source (bao gồm Terms,
metadata attempt, không chỉ bàn/lượt). Fixture dùng JSON UTF-8 không khoảng
trắng với key sắp xếp, SHA256 lowercase hex; B chốt encoder cho dữ liệu thật
và lưu digest khi lưu job để audit. Consumer đối chiếu **cả job** equality và
current source immutable, không tin digest một mình. Không chỉ so rev vì có
cùng bàn/lượt nhưng history/quiet plies/edition khác. Job mới có analysis_id
mới; invalidate ngay khi cancel hoặc đổi source/model/scoring context, không
chờ worker ack. `AnalysisCancel {v,analysis_id}` có thể dùng nhiều lần.
`ReportState::Cancelled` không có điểm/moves/grade, không nhận làm dữ liệu
giao diện. B ưu tiên lượt máy thật và hủy/hoãn grading nếu máy cần search.
Không để review/Home/analysis gây hết giờ sai như lỗi #26.

## 2. Phản hồi, điểm và chất lượng

`AnalysisReport` {v, job (echo nguyên immutable job), status
complete/provisional/cancelled, moves, assessed_moves, eligible_moves,
game_quality?, attempt_assessment?}. MoveAssessment mỗi ply một dòng:
ply (1-based), side đúng subject, played đúng committed history, best và
played_eval nullable, class (best/good/inaccuracy/mistake/blunder/forced/unclear),
confidence (high/medium/low/unknown), tags[] (found_mate/missed_mate/
good_defence/turning_point), quality nullable [0,100].
Evaluation {move,score:{kind:cp/mate,value},bound:exact/lower/upper,depth,nodes,
elapsed_ms,pv}. Score dương nghiêng Đỏ như v1. Grade do B tính theo góc nhìn
người chơi tại **cùng root** và cùng model/edition/limit; PV phải bắt đầu
candidate khi có kết quả độ sâu hoàn tất, B replays PV bằng Rules.
Cận trên/dưới, depth=0, budget không tương đương hoặc mixed cp/mate không
được cấp numeric quality. Các mate/terminal đổi loại có thể mô tả/thể hiện
proof mà không trừ hai score bất tương thích. Forced/unclear và độ tin cậy
low/unknown không có quality. A hiển thị “chưa đủ căn cứ” thay cho 0.
Nguồn của tags/categorical grading là B, không suy từ UI.

Coverage: assessed_moves = số ply có quality; eligible_moves = tất cả nước của
subject trừ những nước B xác nhận forced. Nước chưa xét vẫn ở denominator.
Complete report phân loại tất cả ply của subject, không bỏ những nước xấu.
Provisional có thể thiếu dòng nhưng không giấu coverage; game_quality
nullable chỉ khi đã có scored moves, nếu hiện phải ghi độ bao phủ và trạng
thái. Nếu puzzle, báo AttemptAssessment riêng (complete yêu cầu có).
Trạng thái phân tích provisional không ngăn một mục tiêu riêng đã chứng minh
được xác nhận; UI tách proof và chất lượng nước đi. Job Game không được
có puzzle award. `matches_active(current, active)` kiểm equality nguồn/job,
validate và loại cancelled; A clear active trước khi đổi trạng thái. Không
có method chuyển report thành lệnh đi.

Scoring-v1 theo plan cần B hiệu chuẩn τ và ngưỡng đánh giá: delta theo
perspective người giải, cùng root/budget, chỉ tính điểm so sánh được; proof
trận/thế tách khỏi score. Không tự tạo Elo hay điểm chính thức dựa vào số
ván tự đấu. Engine độc lập trong solve + grading; tầng đối chiếu riêng mới
mở reference sau khi có kết quả. Không để reference lọt vào search request.
Fixture assessment “equivalent” là bài tổng hợp đã kiểm luật, số đánh giá
chỉ làm dữ liệu minh họa, **không phải kết quả benchmark engine**.

## 3. Hồ sơ local

`ProfileSummary` (v,profile_id,scoring_version,model,eval_version,
challenge_points, games_assessed, independent_puzzles, scored_moves,
quality nullable, estimate nullable {band,confidence}, facets[],
trend[], recommendations[] PuzzleKey). facets gồm opening, middlegame,
endgame, tactics, defence, samples, quality?, confidence. Không đủ dữ liệu
→ quality/estimate null khi không có cơ sở, cỡ mẫu hiện rõ; band là năng lực
luyện tập local, không phải Elo. Ngưỡng mẫu đề xuất plan cần B/Cino chốt
trước công bố. TrendSample ghi cumulative totals từng UTC day (ngày từ
Unix epoch) theo cùng model/eval/scoring version, thứ tự tăng và totals
không giảm; tách chuỗi khi đổi version. Nếu người dùng reset/xóa theo yêu cầu,
bắt đầu snapshot chuỗi mới, không trộn version. Recommendations là key thật
của catalog, không chứa đáp án.

B lưu và tính tổng từ attempt/match đã xác nhận, idempotent, dedup theo
profile/key/version, không dùng lịch sử học đáp án hoặc vị trí forced như
điểm trình độ tự giải. Không nhập ván không định danh; dữ liệu local mặc
định, không chia sẻ/training khi chưa có opt-in riêng. Phiên bản scoring và
model immutable; thay model tạo report khác, không âm thầm sửa điểm cũ.

## 4. Phạm vi A1 và điều kiện ghép

`analysis-v1.json` synthetic fixture có puzzle verified alternative, post-game
provisional thiếu điểm, cancel, profile nhỏ chưa ước lượng. Rust/Node kiểm cấu
trúc, stale binding, PV root, coverage, lịch sử, anti-answer, điểm ngoài biên;
không kiểm engine accuracy hay database thật. B triển khai job queue, đánh giá
theo cùng root, Rules/Host replay, scoring/versioning, đóng gói hồ sơ và bench
held-out E4-T. A dùng report/model UI thật khi capability và API bàn giao có
test round-trip/restart. Phần B cũng cần proof/versioned reference và không
đọc đáp án trong thời gian solve. Cino duyệt rules/scoring thresholds.
