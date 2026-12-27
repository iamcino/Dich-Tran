# DỊCH TRẬN · PLAN M3 / E4
## Giải thế kinh điển · Phân tích ván · Đánh giá người chơi

**Chủ sản phẩm / Author:** Cino · **Bản:** 0.1 · **Ngày:** 27/12/2026
**Baseline:** main `e25785b7d87abaebe722e802c55e1766497de189` (M2, PR #26).
**Trạng thái:** kế hoạch bàn giao hai đội; không phải công bố tính năng đã triển khai.

---

## 1. Mục tiêu và phạm vi

Dịch Trận không chỉ là ứng dụng chơi cờ. M3 biến engine thành đối thủ, người hướng dẫn và công cụ đánh giá tiến bộ của người chơi. Người dùng có thể tự giải thế cờ kinh điển, chủ động học lời giải, nhận phân tích sau ván và tìm bài luyện theo điểm yếu. E4 dùng kho thế và kết quả phân tích để cải thiện engine, nhưng không dùng đáp án làm đường tắt khi engine tự giải.

**Quyết định đã chốt với Cino**

- Mục hiển thị tiếng Việt: **Giải thế** (Challenges). Tái sử dụng bàn cờ 2.5D hiện có.
- Hai chế độ: **Tự giải** (không lộ đáp án) và **Học lời giải** (đáp án chỉ mở theo yêu cầu rõ ràng).
- Sau mỗi lần giải, đối chiếu kết quả với lời giải chuẩn; chấp nhận đường khác có chất lượng tương đương hoặc tốt hơn đã được kiểm chứng. Không bắt người chơi thuộc một chuỗi nước.
- Engine tự phân tích, tạo điểm, đánh giá trình độ, chỉ ra sai lầm và đề xuất luyện tập. Không để UI tự phán nước.
- Kho thế phục vụ cả người chơi và QA/tinh chỉnh engine. Tách dữ liệu tinh chỉnh khỏi dữ liệu đánh giá độc lập.
- Chạy offline mặc định; không tài khoản/đám mây bắt buộc.

**Không thuộc bản đầu M3:** đấu mạng, leaderboard công khai, engine cờ úp, Elo chính thức, tự nâng model không kiểm định, huấn luyện NNUE bắt buộc. Giữ nhánh Agent/MCP G của roadmap cũ độc lập, tùy chọn và mặc định tắt; không để G chặn Giải thế.

## 2. Nền tảng kỹ thuật phải giữ

| Thành phần | Hiện trạng và ràng buộc |
|---|---|
| M1/M2 | PR #16, #23, #24, #26 đã vào main; CI PR #26 xanh. Bản Windows x64 của đúng cây đã giao; QA native Evo-X1 và mỹ thuật Cino chưa nghiệm thu. |
| PR #27 (đội B) | Đang mở: cân lại Dễ/Vừa/Khó, benchmark Windows, luật biên, migration v3. B tự đồng bộ main và làm xanh CI mới trước khi chọn baseline E4. Không dùng kết quả PR chưa merge như tính năng đã phát hành. |
| Giao thức | Snapshot/Command v1; projection cờ úp v2 riêng. 90 ô, tọa độ chuẩn a0–i9, rev và ply tách biệt. Không phá hợp đồng cũ. |
| Luật/Host | `dt-rules` nguồn duy nhất sinh nước, kết thúc; Host sở hữu ván, ghế, rev, đồng hồ, lịch sử và SQLite. Lấy đúng ruleset, pace, rule_edition đã lưu; không suy từ binary hiện tại. |
| Engine | Rust offline, baseline CPU một luồng, bảng chuyển vị hữu hạn; score dương nghiêng Đỏ; phân biệt cp/mate/cận/độ sâu. EngineJob mang Terms, search và cancel có ID. |
| Cờ thế | PR13 đã có nhập FEN/thế gốc qua Host; `docs/puzzle-goals.md` đề xuất `puzzle_goal` nhưng chưa được Host lưu thật. FEN là vị trí mới ply 0, không phải lịch sử hay bộ đếm của một ván cũ. |
| UX | Rust/winit/wgpu, Cino UI draw-only 0.20.4 pinned cc66cef (xem design-language.md); bàn ở trung tâm, quân sứ/gỗ/sơn mài có chiều sâu, tác động vật lý, âm thanh và ánh sáng vật liệu, chữ Hán đúng hai bên. Không hiện chữ DUEL. |
| Dữ liệu | SQLite v3; nếu cần schema mới thì migration có giao dịch/rollback, test DB v1/v2/v3 và cảnh báo bản cũ trên bản sao. Không làm hỏng ván cũ. |

**Định danh kỹ thuật:** E4 trong tài liệu engine gốc là giao diện đánh giá NNUE tùy chọn và kiểm định mô hình. Plan này bổ sung luồng E4-T (chiến thuật/phân tích/chấm điểm) bên cạnh E4-N (NNUE tùy chọn), không bỏ điều kiện E4 gốc. M3 vẫn có kiểm định E+F và nhánh G độc lập theo roadmap cũ. E4-T chạy được trên baseline không cần NNUE.

## 3. Trải nghiệm M3

### 3.1 Luồng Giải thế

1. Trang chủ có lối vào riêng **Giải thế**. Không trộn với ván cờ thế tự do/FEN.
2. Thư viện lọc theo họ thế, sát cục/phòng thủ/tàn cuộc, thắng/hòa, độ khó và tiến độ. Thẻ có tên thế, mục tiêu, độ khó, nguồn rút gọn; không có nước giải hoặc kết quả trung gian bí mật.
3. Chọn thế → màn đấu với bàn ở giữa, người giải ở dưới; hiện lượt, mục tiêu, số nước nếu có giới hạn, nút gợi ý theo cấp, thử lại, và nút **Học lời giải**.
4. Tự giải: người đi nước hợp lệ, engine đối đáp thật như đối thủ tốt nhất trong ngân sách. Không chạy kịch bản cố định, không lấy nước có sẵn từ đáp án, không gọi phép đi sai luật.
5. Kết thúc hoặc nộp lời giải: engine phân tích độc lập, trả mức đạt mục tiêu, điểm, các lựa chọn tốt hơn nếu có. Khi chưa chứng minh được thì hiển thị “Đang phân tích”/“Chưa đủ căn cứ”, không tự đánh rớt.
6. Học lời giải: chuyển sang chế độ đọc riêng sau yêu cầu của người dùng. Có thể đi từng bước, đổi nhánh, quay lại thế gốc, đọc giải thích. Nếu rời học về tự giải, ghi rằng người chơi đã từng xem lời giải; không cộng điểm độc lập lần đầu.
7. Lưu tiến độ, mở lại đúng thế/lượt/attempt, lý do kết thúc và trạng thái phân tích.

**Chống lộ đáp án:** trình giải nhận dữ liệu của thế và mục tiêu, không nhận cây lời giải; không nhét đáp án vào Snapshot, UIA, nhật ký tìm kiếm hay gợi ý tự động. Chỉ dịch vụ chấm/đối chiếu và luồng học được đọc lời giải. Offline không phải cơ chế chống người có quyền đọc file hệ thống; mục tiêu là không vô tình tiết lộ trong trải nghiệm hay đầu vào engine.

### 3.2 Phân tích sau ván

Sau ván đấu máy hoặc ván hai người đã kết thúc, người chơi mở **Phân tích ván**: xem chất lượng nước đi, sai lầm, cơ hội sát cục bỏ lỡ, phòng thủ tốt, bước ngoặt, đường tiếp diễn đề xuất và mức độ chắc chắn. Bàn xem lại chỉ đọc, không sửa kết quả chính thức. Không mở phân tích/gợi ý trong ván thi đấu có hai danh tính thật đang chơi.

### 3.3 Hồ sơ luyện tập và đánh giá

- Hồ sơ cục bộ theo người chơi: xu hướng, số ván/thế đã phân tích, khai cuộc/trung cuộc/tàn cuộc, chiến thuật/phòng thủ, độ khó đã hoàn thành.
- Gợi ý bài luyện ở nhóm yếu. Ghi rõ “chưa đủ dữ liệu” nếu mẫu nhỏ hoặc người chơi chưa định danh. Ván chung máy không tự gán cả hai ghế cho cùng một hồ sơ năng lực.
- Ba thước đo riêng: **điểm Giải thế**, **chất lượng nước đi**, **ước lượng trình độ luyện tập**. Xếp hạng thi đấu là hệ thống khác, không trộn với điểm thưởng hay tự đấu engine. Không quảng bá Elo tuyệt đối chưa được hiệu chuẩn.

## 4. Kho thế và giao ước đề xuất (A chủ trì, B duyệt)

Kho chuẩn bất biến có phiên bản. B chỉ nhập thế có nguồn/quyền sử dụng đã kiểm chứng, phân biệt thế kinh điển được xác thực với bài luyện tự tạo. Không nhập hàng loạt từ sách/website chưa có quyền. Mỗi thế có bằng chứng kiểm luật và lời giải, người kiểm định, trạng thái verified/provisional. Thế cần điều kiện lịch sử phải có lịch sử replay và đúng edition/pace; nếu chỉ có FEN và không thể khôi phục điều kiện thì hoãn.

| Đối tượng đề xuất | Nội dung bắt buộc |
|---|---|
| `PuzzlePublic` | puzzle_id, catalog_version, tiêu đề, source_ref, quyền, category, difficulty, initial_board/FEN, initial_turn, solver_side, luật/pace/edition, goal, chính sách gợi ý. MVP dùng goal `red_win` hoặc `draw` theo docs/puzzle-goals; bên khác/mate-in-N chỉ mở sau khi B định nghĩa rõ. |
| `PuzzleSolution` (riêng) | solution_version, goal, cây nước + tất cả nhánh phòng thủ cần kiểm, outcome, metric nếu có, proof/verification, nguồn và checksum. Không dùng một PV làm bằng chứng mọi nhánh đều thua. |
| `PuzzleAttempt` | attempt_id, puzzle/version, profile_id, match_id/rev/ply, mode, lịch sử đã commit, hint_used/solution_seen, kết quả chính thức, thời điểm, assessment_id. Tái đấu = attempt mới, không tính lặp điểm độc lập. |
| `AnalysisJob` | analysis_id, immutable source snapshot/history, source rev/hash, side, ruleset/pace/edition, model_id/eval_version, node/depth/time/thread budget, scoring_version, cancel token. Không phải quyền đi quân. |
| `MoveAssessment` | move thực, phương án tốt nhất/phương án khác, score đúng góc nhìn, kind/bound, depth/nodes/time, PV, category, confidence/coverage, proof_status. |
| `AttemptAssessment` / `PlayerSummary` | goal_status, official outcome, điểm, cờ trợ giúp, so sánh lời giải, các metric versioned; hồ sơ chỉ tổng hợp các attempt/ván hợp lệ và ghi cỡ mẫu. |

Tên object/field trên **là đề xuất thiết kế**, chưa phải API đang tồn tại. A bổ sung tài liệu `contracts/puzzles-v1.md`, `contracts/analysis-v1.md`, fixture JSON và kiểu Rust sau khi B duyệt. Không chèn field bắt buộc vào Snapshot v1/Command v1. Đặt phiên bản riêng cho puzzle/analysis, tách capability cho client cũ; mã lạ phải báo không hỗ trợ. `puzzle_goal` là metadata bền của Host, không phải ruleset mới. Dữ liệu ván, attempt, grading tách nhau; Host là nguồn sự kiện hợp lệ, DB chỉ B sửa. Nếu dùng bảng/phép migration mới, B ghi cách rollback và chính sách phiên bản.

## 5. Luật chấm và tính điểm (đề xuất phiên bản scoring-v1)

### 5.1 Đạt mục tiêu

- Host xác định winner/reason cuối ván theo đúng Terms. Không ghi lại winner/reason từ phân tích engine. Chỉ dựa vào nước hợp lệ và diễn biến thật, không ghi nhận một ván dở.
- Mục tiêu thắng/hòa của puzzle khác với thắng do hết giờ, xin thua hoặc thỏa thuận tùy ý. Các lý do này không tự xác nhận đã giải. Hòa bắt buộc theo luật có thể đạt mục tiêu hòa nếu tiêu chí thế cho phép.
- Khi người chơi khác cây chuẩn, engine tìm nước đáp/refutation tốt nhất từ vị trí thật. Đường khác đã kiểm chứng đạt mục tiêu hoặc đạt tiêu chí tối ưu tốt hơn được chấp nhận.
- Với bài mate-in-N hoặc thắng bắt buộc, cần chứng minh đối với mọi phản kháng hợp lệ trong phạm vi bài toán hoặc đối chiếu nguồn kiểm định đáng tin. Ngân sách tìm kiếm hữu hạn thất bại không chứng minh không có lời giải.
- Trạng thái: `in_progress`, `solved_verified`, `not_solved`, `assisted`, `provisional`, `cancelled` (tên đề xuất). Kết quả provisional không bị tính sai; có thể phân tích sâu hơn khi người dùng yêu cầu. Kết quả chính thức và proof_status luôn tách riêng.

### 5.2 Điểm Giải thế

Công thức **khởi điểm cần B hiệu chỉnh**, minh bạch trong ứng dụng và lưu version; không chọn ngưỡng từ cảm tính rồi công bố như chuẩn.

- Độ khó Dễ/Vừa/Khó: điểm cơ sở B = 100/200/300.
- Chỉ cấp điểm hoàn thành khi mục tiêu đã xác minh (`solved_verified`). Ván dở/thất bại/hủy không có điểm hoàn thành, nhưng vẫn ghi lịch sử.
- Hệ số hiệu quả `e = min(1, L_opt / L_actual)` nếu mục tiêu có độ dài tối ưu **đã chứng minh**, đo bằng số nước của người giải theo cùng quy ước. Nếu không có metric độ dài có nghĩa (ví dụ mục tiêu hòa), đặt e = 1, không phạt vì đường khác.
- Hệ số hỗ trợ h = 1.00 không gợi ý; 0.85 nếu gợi ý chung; 0.60 nếu gợi ý nước cụ thể; xem lời giải → **Học lời giải**, không tính điểm tự giải độc lập, vẫn ghi tiến độ học. Dùng mức trợ giúp cao nhất đã dùng trong attempt.
- Điểm minh họa: `round(B × (0.7 + 0.3 × e) × h)`. Tối đa B; giải thế độc lập theo cách khác tốt hơn vẫn đạt trọn tiêu chí; ghi riêng “tìm được cách tốt hơn” khi có chứng cứ, không chấm chỉ theo trùng nước.
- Lưu điểm của từng attempt để xem lịch sử; tổng điểm thành tích theo điểm tốt nhất của từng puzzle/version, không farm bằng giải lặp. Nếu đã xem đáp án thì đánh dấu đã học; không coi lần thuộc đáp án là mẫu đánh giá tự giải độc lập.

### 5.3 Engine đánh giá chất lượng nước đi

Để đánh giá người chơi, dùng **engine phân tích độc lập** trên vị trí trước mỗi nước, cùng Terms/historical replay, model/eval_version và ngân sách định trước. So best legal move với move thực (root candidate search tại cùng vị trí, cùng quy ước độ sâu, không lấy raw score ở hai góc nhìn rồi trừ sai). Nếu score dương nghiêng Đỏ, chuyển về bên người chơi: Đỏ +, Đen −.

- Với điểm vị trí chính xác/so sánh được: `loss = max(0, V_best − V_played)` theo góc nhìn người chơi. Thử ánh xạ `Q_move = 100 × exp(−loss/τ)`; τ do B hiệu chuẩn theo score unit/version. Ví dụ τ=100, mất 50 điểm vị trí → Q≈61; chỉ minh họa công thức, không phải ngưỡng triển khai.
- Với mate/terminal: xử lý theo loại kết quả và khoảng cách chiếu hết, không trừ mate vào cp; đánh dấu tìm đúng/đổi mất thắng/có nguy cơ thua theo chứng cứ. Bound, depth 0, kết quả bất ổn, timeout/cancel hoặc ngân sách không tương đương → chưa chấm, hoặc provisional rõ ràng.
- Nước duy nhất hợp lệ là “bắt buộc”, không nâng điểm năng lực; sai lầm chiến thuật phân loại bằng delta và bằng chứng PV hợp lệ, có ngưỡng versioned được B hiệu chỉnh.
- Báo điểm tổng ván trên các nước có thể đánh giá, kèm số nước được chấm/tổng số, ngân sách, model, độ tự tin. Không chấm mặc định 0 cho nước chưa phân tích; không thiên vị Đỏ/Đen.
- Hồ sơ chỉ tổng hợp kết quả đã xác minh; ngưỡng mẫu khởi điểm đề xuất tối thiểu 5 ván và 30 nước có lựa chọn thật để hiển thị mức ước lượng, trước đó “đang thu thập dữ liệu”. Có thể tách kỹ năng theo nhóm bài, độ khó và giai đoạn ván. Thay scoring/model thì version mới; không âm thầm so sánh điểm qua version chưa hiệu chuẩn.
- Sau ván hiển thị biến tốt nhất và nhánh đáp hợp lệ, giải thích dễ hiểu. Engine không cần LLM, mạng hoặc tra lời giải để đánh giá. Bản phân tích ước lượng phải ghi rõ giới hạn; không tuyên bố “tốt nhất tuyệt đối” nếu chưa chứng minh.

### 5.4 Gợi ý và cải thiện engine (E4-T)

- Gợi ý theo cấp: mục tiêu/ý tưởng → vùng/quân → một nước đề xuất độc lập. Cây đáp án chuẩn không cấp cho search. Nút xem lời giải tách khỏi Gợi ý; người chơi chọn rõ ràng.
- Bộ chấm hậu ván và solver dùng chung Rules/engine, nhưng job phân tích không có quyền commit. Chạy nền, cache theo bối cảnh đầy đủ (history, quiet plies, ruleset/pace/edition, model/eval_version); hủy đúng ID, ưu tiên lượt máy thật. Không làm engine mất giờ khi vào phân tích hoặc đổi view.
- B làm kho tactical benchmark: sát cục, phòng thủ, tàn cuộc, thế lặp/đuổi dai/chiếu dai, WXF/CXA và casual. Báo tỷ lệ mục tiêu đúng, PV hợp lệ, node/time/depth, lỗi luật và độ tự tin (không chỉ accuracy trùng đáp án). Cùng nguồn/họ thế/biến thể, đối xứng, thế gần nhau phải ở cùng nhóm split; holdout bất biến và không lộ khi tinh chỉnh. Thế học từ dữ liệu người chơi chỉ nhập khi có quyền và người dùng chủ động bật, loại bỏ ván sai/dở/đã xem lời giải theo mục đích tập.
- E4-N theo spec gốc: NNUE tùy chọn, thử reference và incremental make/unmake, fallback baseline nếu lỗi, model manifest/checksum, không đổi model giữa ván. Gate sức mạnh ứng viên giữ nguyên kiểm định độc lập 200 cặp đổi màu đề xuất, bootstrap 95% theo cặp (10.000 lần, seed cố định, cận dưới >0,5), không lỗi luật/chiến thuật/budget; nếu chưa đạt thì giữ bản cũ. Không suy Elo tuyệt đối từ tự đấu. Tự nâng mô hình mặc định tắt, chỉ khi người dùng bật thì chuyển nguyên tử và giữ rollback; không tự thay binary.

## 6. Chia việc, thứ tự ghép và đầu ra

Hai đội như phân công thực tế hiện tại: **A = giao ước/workspace/renderer/desktop/CI/QA**, **B = Rules/Host/SQLite/Search/Trainer**. A giữ schema công khai và kho fixture hợp đồng; B triển khai logic thật. Không sửa chéo vùng sở hữu; nếu cần sửa Cargo.toml/Cargo.lock gốc, báo A xử lý.

| Gate | Đội A | Đội B | Điều kiện qua gate |
|---|---|---|---|
| **M2-G0** ổn định nền | QA M1/M2 package thật trên Evo-X1, log DPI/GPU/âm thanh/trợ năng, lỗi còn lại | PR27 đồng bộ base; đo Windows, cân mức, luật biên, migration; chuẩn bị bộ thế | CI exact main/PR xanh, không hồi quy; đánh dấu phần native/mỹ thuật còn chờ, không tự nghiệm thu |
| **M3-A1 / B1** format & nguồn (song song) | Giao ước puzzle/analysis v1, fixture public/solution bảo mật, design screen Giải thế + phân tích + hồ sơ | Chọn 20–30 thế đại diện đầu (mục tiêu thử nghiệm, không phải số đã sưu tầm), xác minh nguồn/quyền, bàn/lượt/rules/edition, lời giải; đề xuất mục tiêu | Hai đội thống nhất schema; 100% thế đầu kiểm luật; chưa mở chế độ từ UI nếu Host chưa lưu thật |
| **M3-B2** Host / replay | Adapter dựa trên hợp đồng, fixture test; UI prototype không dùng dữ liệu giả để chơi | Lưu catalog version/goal/attempt/hint/solution_seen, quản lý quyền đọc đáp án, tạo ván từ thế, engine đối đáp, chấm trạng thái, migration & replay | Round trip/pause/reopen/retry/idempotency; mục tiêu không giả, lộ đáp án = fail |
| **E4-T1 / E4-T2** Solver & grading | Kiểu job/result, UI trung tính khi provisional/cancel; tương tác gợi ý, học lời giải | Solver tự tìm, đối chiếu refutation/alternative, scoring-v1, postgame move assessment; quality gates, benchmark held-out | Tái hiện bằng model/budget/version; nước/PV hợp lệ; không tra đáp án; alternative đúng phải được nhận; chưa chứng minh thì không đánh sai |
| **M3-A2** Tự giải/Học | Gắn thật Host qua API đã bàn giao; 2.5D center, học nhánh, gợi ý theo cấp, công bố tiến độ & điểm | Hỗ trợ API/bug phía B, không sửa UI | Không placeholder; đi/kéo/phím/AccessKit theo legal, mode riêng, lưu/reopen; ảnh và test native thực tế |
| **M3-A3 / B3** Hồ sơ & phân tích | Báo cáo sau ván, các điểm mạnh/yếu, biểu đồ xu hướng, bài luyện đề xuất | Tính điểm/hồ sơ local versioned; phân tích từng nước, aggregate/confidence, lọc data, tách rating | Người dùng xem được lý do điểm và cấp độ, điểm không farm, không nhầm hồ sơ, không lộ lời giải hoặc dữ liệu riêng |
| **M3-QA / E4** nghiệm thu | Hợp đồng, CI, gói Windows đúng head, video/screenshot máy thật; review Cino UI | Tactical benchmark Windows, test migration/replay/performance; NNUE/reference & arena tùy chọn | Gate bắt buộc toàn bộ pass. E4-N/G có thể trì hoãn, không cản bản Giải thế chạy baseline đúng |

**Lộ trình ghép:** A1 contract trước → B2/E4-T1/2 cung cấp API/test thật → A2 UX tích hợp → B3/A3 hồ sơ → QA. Bước E4-T benchmark và kho thế có thể làm song song contract ngay; không đòi UI hoặc G. Trong lúc chờ B, A có thể làm design và fixture, tuyệt đối không xuất game mode nhận kết quả giả. Chia PR nhỏ theo gate, đánh giá CI đúng head, chỉ Cino làm squash-merge theo author guard. Cino có thể chọn mở M3 theo thứ tự trên mà không chờ NNUE.

## 7. Tiêu chí nghiệm thu (Definition of Done)

| ID | Bài kiểm tra bắt buộc | Bằng chứng |
|---|---|---|
| T01 | 100% thế trong catalog MVP có nguồn/quyền, hợp luật, bàn/lượt rõ; reject FEN sai hoặc thiếu history cần thiết | validator + manifest |
| T02 | Tự giải không lấy đáp án qua request/search/response/log/UIA; chỉ hiện khi chủ động học | fixture redaction + App/Host test |
| T03 | Cùng một goal: đường chuẩn, đường khác ngang/tốt hơn, đường sai, đường chưa chứng minh | independent verifier + assertions |
| T04 | Thắng/hòa hợp lệ, timeout/resign/agreement, luật biên WXF/CXA; không tự báo giải thế vì kết quả ngoài mục tiêu | host events & replay |
| T05 | Gợi ý theo cấp, xem lời giải chuyển cờ assisted; lặp attempt không farm; minh bạch điểm | scoring fixture có version |
| T06 | Move best/forced/worse/mate/loss/depth0/bound/cancel; đảo màu không lệch điểm; cùng budget model, PV replay chính xác | grading tests & bench log |
| T07 | Analysis job hủy khi đổi ván/model hoặc ưu tiên lượt thật; kết quả stale không ghi nước, không làm máy mất lượt tính giờ | test hồi quy #26 + job race |
| T08 | Pause/reopen/rematch, progress cùng puzzle/version; migration v1/v2/v3 → schema mới trên bản sao, lỗi rollback không mất ván | SQLite/Host tests |
| T09 | Hồ sơ đúng danh tính, thiếu mẫu hiển thị chưa đủ dữ liệu; tụt/tăng theo kết quả mới và version; dữ liệu private, opt-in trainer | profile fixtures |
| T10 | 90 ô, kéo thả và bàn phím/AccessKit, bàn ở giữa ở DPI/size khác nhau, chỉ rõ Tự giải/Học, audio/material/reduced motion | ảnh/video native và UIA |
| T11 | Engine tactical held-out: legal PV 100%, replay đúng; không lỗi luật; ghi tốc độ/cancel/RAM Windows và không hồi quy rõ so với baseline | log reproducible, engine/model/seed/hardware |
| T12 | PR CI Windows, Contracts và author guard; full workspace tests, fmt/clippy, package chuẩn hash và manifest đúng head | GitHub Actions artifacts, QA report |

**Quy tắc phát hành:** một bài chưa có nghiệm thu không được ghi đạt. Kết quả đo engine có thể báo theo Windows CI và riêng Evo-X1; không đồng nhất đo CPU submit với FPS hoặc độ trễ màn hình. Cino duyệt mỹ thuật riêng theo hình thiết kế và Cino UI. M3 chưa ship nếu kho thế/goal/scoring/ẩn đáp án còn giả hoặc có lỗi luật/lộ dữ liệu.

## 8. Handoff ngay

**Bắt đầu sau M2 ổn định:**
- A chủ trì A1: khóa schema/fixture cùng B, thiết kế luồng Giải thế & báo cáo, chuẩn bị QA/CI.
- B chủ trì B1/E4-T1: nguồn và quyền thế, validator + proof, solver/đánh giá độc lập. Hoàn thành PR27 trước khi chốt baseline benchmark.
- Đầu ra bàn giao đầu tiên từ B là 3 thế verified (một thắng/sát cục, một hòa/phòng thủ, một có đường giải khác tối ưu) cùng request/response mẫu, metadata luật và bằng chứng; A dùng để tích hợp thật thay fixture giả. Sau đó mở rộng bộ MVP 20–30 thế theo chất lượng/nguồn, không ép đủ số bằng thế thiếu kiểm chứng.

### Tài liệu đối chiếu

- [Điều phối hiện hành, docs/teams.md](https://github.com/iamcino/Dich-Tran/blob/e25785b7d87abaebe722e802c55e1766497de189/docs/teams.md)
- [Giao thức v1](https://github.com/iamcino/Dich-Tran/blob/e25785b7d87abaebe722e802c55e1766497de189/contracts/README.md)
- [Đề xuất puzzle-goal](https://github.com/iamcino/Dich-Tran/blob/e25785b7d87abaebe722e802c55e1766497de189/docs/puzzle-goals.md)
- [Engine spec E0–E4 + trainer](https://github.com/iamcino/Dich-Tran/blob/e25785b7d87abaebe722e802c55e1766497de189/docs/Dich-Tran-Engine.md)
- [Tích hợp M2](https://github.com/iamcino/Dich-Tran/blob/e25785b7d87abaebe722e802c55e1766497de189/docs/engine-integration-m2.md)
- [Thiết kế vật liệu M1](https://github.com/iamcino/Dich-Tran/blob/e25785b7d87abaebe722e802c55e1766497de189/docs/design-m1.md)
- [PR #27 của B — đang mở tại lúc lập plan](https://github.com/iamcino/Dich-Tran/pull/27)

Các mức điểm, số thế mẫu, ngưỡng thống kê và schema chi tiết trong tài liệu này là **đề xuất cần hai đội khóa ở A1/B1**, không phải thông số đã được triển khai. Các quyết định chức năng ở mục 1 là yêu cầu Cino đã chốt.
