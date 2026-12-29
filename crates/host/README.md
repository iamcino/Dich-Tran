# dt-host

Phần Host của Dịch Trận, do đội D phụ trách: nhận lệnh, kiểm luật, tính giờ và lưu ván. Ván nằm trong một tệp SQLite, do crate `dt-storage` ghi.

## Dùng

```rust
let host = Host::open("games.sqlite")?;
host.create(&match_id, setup)?;             // đồng hồ bên đi trước chạy ngay
let receipt = host.submit(&who, command)?;  // Command của dt-protocol
let state = host.state(&match_id)?;         // ảnh trạng thái, cách bày ván, đồng hồ
let events = host.subscribe(&match_id, state.snapshot.rev)?;
let saved = host.list()?;                   // các ván đã lưu
```

- `who` lấy từ phiên đã xác thực. Hai người chung một máy thì đặt cùng danh tính cho cả hai ghế.
- Lệnh bị từ chối trả biên nhận có `error`, ván không đổi. Biên nhận này cũng được giữ, nên muốn thử lại phải dùng `request_id` mới. Riêng người không có quyền thì không ghi gì.
- `Err(HostError::Storage)` nghĩa là chưa có gì được ghi. Gửi lại đúng lệnh cũ là an toàn.
- Mọi lệnh đi qua một hàng đợi. Giờ được lấy lúc lệnh vào hàng, nên ghi đĩa chậm không làm mất giờ của người vừa đi.
- Hết giờ thì Host tự xử thua. Nước đến sau đó nhận `stale_rev`.
- Mỗi tệp chỉ một Host mở được. Tiến trình thứ hai nhận lỗi `InUse`.

Thử không cần giao diện, mỗi dòng một JSON:

```sh
cargo run -p dt-host --bin cino-host -- games.sqlite me
{"op":"create","match_id":"DT01","setup":{"red":"me","black":"me","ruleset":"casual-v1","control":{"base_s":300,"increment_s":3}}}
{"v":1,"op":"move","match_id":"DT01","expected_rev":0,"request_id":"1","move":"h2e2"}
{"op":"get_state","match_id":"DT01"}
```

`create` và `list` chưa có trong giao ước v1, hiện chỉ dùng tại máy. Lỗi ngoài giao ước trả `{"failed":"..."}`.

Bộ luật chọn ở `setup.ruleset` lúc tạo ván: `casual-v1`, `wxf-2018` hoặc `cxa-2020`. Không đổi được giữa ván.

## Cờ chấp và cờ thế

`Setup::starting_from` điền `initial_board` và `initial_turn`, nên ván lưu, mở lại và phát lại như mọi thế tự chọn, không cần đổi giao ước:

```rust
let start = Start::PieceOdds { giver: Side::Red, remove: vec!["b0".into()], first: None };
host.create(&match_id, setup.starting_from(&start)?)?;
```

Qua `cino-host`, thêm `start` vào lệnh `create`:

| Kiểu | `start` |
|---|---|
| Đỏ chấp Mã | `{"kind":"piece_odds","giver":"red","remove":["b0"]}` |
| Đỏ chấp hai Mã | `{"kind":"piece_odds","giver":"red","remove":["b0","h0"]}` |
| Đỏ chấp Xe, Đen đi trước | `{"kind":"piece_odds","giver":"red","remove":["a0"],"first":"black"}` |
| Đỏ chấp chín quân | `{"kind":"piece_odds","giver":"red","remove":["a3","c3","e3","g3","i3","c0","d0","f0","g0"]}` |
| Đen chấp hai nước | `{"kind":"move_odds","moves":["h2e2","h0g2"]}` |
| Cờ thế | `{"kind":"fen","fen":"4k4/R8/1R7/9/9/9/9/9/9/3K5 w"}` |

- Bỏ trống `first` thì bên chấp đi trước.
- Ván chấp nước bắt đầu ở lượt Đen với `ply` là 0. Các nước chấp nằm sẵn trong thế bắt đầu, không có trong `history`, và không tính giờ của Đỏ.
- Cờ thế kết thúc theo bộ luật của ván và không có mục tiêu. Thế có mục tiêu thì xem mục "Giải thế".
- Thế sai luật hoặc đã hết ván thì không tạo được.

## Đấu với máy

```rust
let engine = Engine::start(64 << 20)?;                  // dt-engine, một luồng, giữ suốt đời ứng dụng
let seat = EngineSeat { side: Side::Black, level: Level::Medium };
host.create_vs_engine(&match_id, setup, seat)?;         // Host tự đặt danh tính máy vào ghế Đen
let rating = host.rating(&who)?;                        // điểm luyện tập với máy, không phải Elo

let job = host.engine_turn(&who, &match_id)?;           // khi đến lượt máy
engine.search(job, move |event| { /* chuyển event về luồng giao diện */ })?;
let receipt = host.submit_best(event)?;                 // ghi nước, hoặc None nếu kết quả đã cũ

let job = host.hint(&who, &match_id, Level::Medium)?;   // gợi ý, không bao giờ ghi vào ván
```

- `AutoUpgrade::start(&host, &dir, on_event)` cho máy dùng bản engine đã học và học tiếp ở nền từ mọi ván đã xong. `host` là `Arc<Host>`, và mỗi `dir` chỉ một tiến trình dùng. Xem mục "Tự nâng cấp" trong [README của engine](../engine/README.md). Không gọi thì là engine gốc.
- Ghế máy lưu cùng ván ở `MatchState.engine` và `Summary.engine`, không đổi `Setup` hay giao ước v1. Danh tính của máy là `ENGINE_ID`. Lệnh gửi bằng danh tính này qua `submit` nhận `forbidden`.
- `EngineJob` mang snapshot, giới hạn và `terms`: luật, nhịp, bản cài luật thật của ván. Hai giá trị sau cũng có ở `MatchState.rules` (`pace`, `rule_edition`).
- Mỗi ván có một lần tìm cho lượt máy và một lần tìm gợi ý. `rev` đổi vì bất cứ lý do gì thì Host hủy cả hai. Ván vẫn đang ở lượt máy thì gọi `engine_turn` lại. Các việc làm đổi `rev`: đi, tạm dừng, chạy tiếp, hoãn, đề nghị hòa, hết giờ.
- `submit_best` nhận mọi sự kiện của engine. Sự kiện không khớp ván, `rev`, mã tìm, model hoặc snapshot thì trả `None`. Khớp thì kiểm lại ghế, `rev` và luật rồi ghi như lệnh của người, với `request_id` là mã tìm. Mỗi lần tìm chỉ ghi được một nước.
- `engine_turn` và `hint` trả `HostError::Refused` kèm `wrong_turn`, `paused`, `finished` hoặc `forbidden`. Không gợi ý được khi đối diện là một người khác.
- Ván tính giờ: máy dùng tối đa giờ còn lại chia 30, cộng ba phần tư số giây cộng, và không quá giới hạn của mức chơi.
- Máy không trả lời đề nghị hòa: nó đi tiếp, tức là từ chối. Máy không tự nhận thua.
- Ván `wxf-2018` và `cxa-2020` có tính giờ vẫn theo giao ước: người chơi không tự tạm dừng được, kể cả khi đấu với máy.

Qua `cino-host`:

```sh
{"op":"create","match_id":"M1","setup":{"red":"me","black":"me","ruleset":"casual-v1"},"engine":{"side":"black","level":"easy"}}
{"v":1,"op":"move","match_id":"M1","expected_rev":0,"request_id":"1","move":"h2e2"}
{"op":"engine_move","match_id":"M1"}
{"op":"hint","match_id":"M1","level":"medium"}
```

## Giải thế

Theo giao ước ở [puzzles-v1.md](../../contracts/puzzles-v1.md). Kho thế gắn vào Host lúc mở ứng dụng, chưa gắn thì `capabilities().puzzles_v1` là `None`:

```rust
host.attach_puzzles(Library::bundled()?)?;              // dt_engine::puzzle, kiểm lại mọi bằng chứng
let puzzles = host.puzzles()?;                          // PuzzlePublic, không có gì của lời giải
let attempt = host.start_attempt(&who, start)?;         // StartAttempt, profile_id phải trùng who

// Đi quân và lượt máy vẫn như mục "Đấu với máy", với attempt.state.match_id.
let attempt = host.attempt(&who, &attempt_id)?;         // AttemptView sau mỗi thay đổi của ván
let reply = host.command_attempt(&who, command)?;       // AttemptCommand: receipt và AttemptView mới

let job = host.attempt_hint(&who, &attempt_id)?;        // sau khi lệnh hint được nhận
let study = host.study(&who, &attempt_id)?;             // sau khi lệnh reveal_solution được nhận

let waiting = host.assess(&who, &attempt_id)?;          // lượt đã nộp hoặc đã xong
let findings = assess(&waiting.job, &waiting.cancel)?;  // chạy trên luồng khác
let report = host.finish_assessment(&waiting.job.analysis_id, findings)?;
let saved = host.attempt_report(&who, &attempt_id)?;
```

- Mỗi lượt giải là một ván đấu máy riêng: người cầm Đỏ, máy cầm Đen ở mức Khó, không tính giờ, không đi lại. `list()` không kể các ván này, dùng `attempts(&who)`.
- Ván hết thì lượt giải thành `finished` trong cùng lần ghi, và `attempt_rev` tăng một. Đi quân không tăng `attempt_rev`.
- Lượt đã nộp, đã hủy hoặc đang học thì ván đứng yên: đi, chạy tiếp, nhận thua đều trả `forbidden`. Biên nhận của lệnh cũ vẫn trả lại được.
- `hint` ghi mức trợ giúp trước, rồi mới xin được việc tìm. `Host::hint` từ chối ván của lượt giải, nên không có gợi ý nào không bị ghi. Mức `idea` chỉ được hiện quân nên đi, tức ô đi của nước tìm được.
- `reveal_solution` ghi `solution_seen` trước khi `study` trả lời giải. Dấu này theo người và thế: các lượt đang giải dở khác của cùng thế bị đánh dấu ngay, và mọi lượt sau này cũng vậy. Lượt đã nộp hoặc đã xong trước đó giữ nguyên. Khi đang chơi mà xem lời giải thì `phase` vẫn là `active`, `mode` là `study`.
- `study` trả `Study`: `view` là `StudyView`, và `book_lines` dòng đầu của `view.lines` là biến in trong sách, còn lại là phương án đã chứng minh. Sách có thể chỉ in vài nước đầu, như thế Thu binh bãi chiến, khi đó `explanation` ghi rõ là chưa phải cả lời giải.
- `retry` tạo lượt mới từ thế gốc. Lượt cũ còn dở thì thành `cancelled`. `reply.attempt` là lượt mới.
- Lượt giải đổi hoặc xin việc đánh giá mới thì việc đánh giá cũ bị hủy, và `finish_assessment` trả `None` cho việc cũ. Mỗi bộ phiên bản giữ một báo cáo, chấm lại thì thay chỗ.
- Kho đổi phiên bản thì lượt giải cũ vẫn mở và đi tiếp được. Học, đánh giá và giải lại cần đúng phiên bản cũ, nếu không thì trả `UnknownPuzzle`.
- Dấu đã xem lời giải và điểm đều tính theo mã thế, không theo phiên bản kho. Kho mới không làm quên lời giải và không cho lấy điểm lần nữa.

Qua `cino-host`: `capabilities`, `puzzles`, `attempts`, `start_attempt`, `attempt`, `command_attempt`, `attempt_hint`, `study`, `assess` và `attempt_report`.

```sh
{"op":"start_attempt","start":{"v":1,"puzzle":{"puzzle_id":"song-lo-khuy-ngu","catalog_version":"catalog-1"},"profile_id":"me","request_id":"1"}}
{"op":"command_attempt","command":{"v":1,"attempt_id":"...","expected_attempt_rev":0,"expected_match_rev":0,"request_id":"2","action":{"op":"submit"}}}
{"op":"assess","attempt_id":"..."}
```

## Phân tích ván và hồ sơ

Theo giao ước ở [analysis-v1.md](../../contracts/analysis-v1.md). Công thức và ngưỡng ở [README của engine](../engine/README.md#chấm-điểm).

```rust
let waiting = host.review_game(&who, &match_id, Side::Red)?;            // ván thường đã xong
let done = dt_engine::review(&waiting.job, &waiting.cancel, |n, all| { /* tiến độ */ })?;
let report = host.finish_review(done)?;                                 // luồng khác, rồi mới lưu
let saved = host.game_report(&who, &match_id, Side::Red)?;
let profile = host.profile(&who)?;                                      // ProfileSummary
```

- Người giữ một ghế xem được phân tích của cả hai bên. Ván của lượt giải thế và người ngoài nhận `forbidden`.
- `review` mất cỡ một phần mười giây mỗi nước và dùng trọn một nhân. Đến lượt máy ở ván khác thì nên gọi `waiting.cancel.cancel()` trước. Báo cáo `cancelled` không được lưu.
- Ván chỉ vào hồ sơ của người giữ đúng một ghế. Một danh tính giữ cả hai ghế thì `profile_id` trống, vì không biết nước nào của ai.
- Hồ sơ cộng lại từ báo cáo đã lưu mỗi lần hỏi, chỉ gồm phiên bản chấm hiện tại. Mỗi ván tính một lần. Mỗi thế tính lượt cao điểm nhất. Lượt chưa đánh giá thì chưa có điểm, nên giao diện nên gọi `assess` ngay khi lượt giải xong.
- `independent_puzzles` chỉ đếm thế tự giải được, không gợi ý và chưa xem lời giải.
- Nước ở thế đã ngã ngũ, dính chiếu hết hoặc bắt buộc chỉ được xếp loại. Vì vậy báo cáo `complete` vẫn thường có `assessed_moves` nhỏ hơn `eligible_moves`; muốn biết đã xét hết chưa thì xem `status`. `game_quality` trống khi cả ván không có nước nào được chấm.
- `estimate` cần ít nhất 5 ván và 30 nước được chấm. `band` là `beginner` (còn dưới mức Dễ), `easy`, `medium` hoặc `hard`: mức máy có chất lượng nước đi gần nhất, không phải Elo. `hard` chỉ có khi đủ 20 ván. Tin cậy là `low` khi chưa đủ 20 ván.
- `facets`: khai cuộc là 20 lượt đầu, tàn cuộc là khi hai bên còn nhiều nhất bốn quân Xe, Mã, Pháo. Chiến thuật lấy từ thế thắng, phòng thủ lấy từ thế hòa.
- Giới hạn: Host không ghi lại việc xin gợi ý và số lần hoãn trong ván thường, nên các ván đó vẫn được tính như tự chơi.

Qua `cino-host`: `review_game`, `game_report` và `profile`.

```sh
{"op":"review_game","match_id":"M1","subject":"red"}
{"op":"profile"}
```

## Cờ úp

Theo giao ước ở [co-up-v2.md](../../contracts/co-up-v2.md). Ván cờ úp dùng API đọc riêng, vì mỗi người chỉ được nhận phần mình được biết:

```rust
let setup = CoUpSetup { red, black, ruleset: CoUpRuleset::CoUpV1, control: None, allow_undo: false };
host.create_co_up(&match_id, setup)?;
let receipt = host.submit(&who, command)?;              // lệnh v1 như ván thường
let state = host.view(&who, &match_id, None)?;          // CoUpState: snapshot v2, cách bày ván, đồng hồ
let plies = host.view_history(&who, &match_id, None)?;
let updates = host.view_subscribe(&who, &match_id, state.snapshot.rev, None)?;
let saved = host.list_co_up()?;                         // list() chỉ có ván thường
```

- Đấu với máy: `host.create_co_up_vs_engine(&match_id, setup, seat)`, trong đó `setup` ghi người chơi ở cả hai ghế và Host giao ghế `seat.side` cho máy. Tới lượt máy thì `host.co_up_engine_turn(&who, &match_id)` trả một việc cho `Engine::search_co_up`, rồi đưa kết quả về `host.submit_best`. Việc đó chỉ chứa góc nhìn của ghế máy.
- Sức của máy chốt lúc tạo ván theo mức chơi và điểm cờ úp của người chơi, như ván thường. `host.co_up_rating(&who)` trả điểm đó, `host.rating(&who)` là điểm cờ thường.
- Góc nhìn do ghế quyết định. Tham số cuối chỉ là yêu cầu: xin góc nhìn của ghế mình không giữ thì nhận bản `public`. Người giữ cả hai ghế mặc định nhận `public`. Xem `snapshot.viewer` để biết đang có bản nào.
- `view_subscribe` gửi `CoUpState` sau mỗi thay đổi. Nếu ván đã qua `after_rev` thì gửi ngay ảnh hiện tại, không gửi bù từng rev, vì ảnh nào cũng có đủ `plies`.
- `state`, `history` và `subscribe` trả `WrongView` với ván cờ úp. `view*` cũng vậy với ván thường.
- Quân được bốc lúc lật hoặc lúc bị ăn, bằng số ngẫu nhiên của hệ điều hành, đều trên các quân chưa lộ của bên đó. Kết quả ghi cùng nước đi trong một giao dịch. Mở lại ván dùng đúng quân đã ghi.
- Danh tính quân úp bị ăn chỉ nằm trong bảng `events`. Người đọc được tệp ván thì đọc được các quân này. Quân chưa lật không có danh tính ở đâu cả.
- Hoãn nước trả `forbidden` nếu đoạn hoãn có lật quân hoặc ăn quân úp.
- Đề nghị hòa trả `forbidden`, vì giao ước chưa mở. Chưa có cờ chấp, cờ thế.

Qua `cino-host`: `create_co_up` (tùy chọn `engine`), `co_up_engine_move`, `list_co_up`, `view`, `view_history` và `view_subscribe`. `co_up_engine_move` nhận `expected_rev`, chỉ Host cấp việc và nhận nước cho ghế máy, trả đúng biên nhận (không trả job, PV hay góc nhìn máy).

```sh
{"op":"create_co_up","match_id":"CU01","setup":{"red":"me","black":"me","ruleset":"co-up-v1"}}
{"v":1,"op":"move","match_id":"CU01","expected_rev":0,"request_id":"1","move":"b2e2"}
{"op":"view","match_id":"CU01","viewer":"red"}
{"op":"create_co_up","match_id":"CU02","setup":{"red":"me","black":"me","ruleset":"co-up-v1"},"engine":{"side":"red","level":"easy"}}
{"op":"co_up_engine_move","match_id":"CU02","expected_rev":0}
{"op":"view","match_id":"CU02"}
```

Ván CU02: `view` không yêu cầu viewer để Host tự chọn góc nhìn ghế người chơi (Xanh). Không gửi góc nhìn ghế máy ra web.

## Lưu và mở lại

- Sự kiện, ảnh trạng thái và biên nhận ghi trong một giao dịch, xuống đĩa rồi mới trả lời. Đồng hồ nằm trong sự kiện.
- Mở ván là chạy lại nhật ký bằng luật, kiểm số giờ từng bước, rồi đối chiếu ảnh trạng thái. Ảnh hỏng được dựng lại. Nhật ký hỏng thì chỉ ván đó báo `Corrupt`.
- Ván đang chạy được tạm dừng khi đóng Host, hoặc ở lần mở sau nếu Host tắt đột ngột. Khi tắt đột ngột, giờ nghĩ từ nước cuối không bị trừ.
- Mỗi ván giữ số bản cài luật lúc tạo (`edition`). Khi cách xử thay đổi, ván cũ vẫn phát lại theo cách cũ. Bản 2 thêm `early_repetition` và `no_winning_chance`.
- Cấu trúc tệp nằm ở `migrations/`, chỉ thêm tệp mới. Bản cũ không mở tệp của bản mới hơn, nên muốn quay về ứng dụng cũ thì phải giữ bản sao của tệp trước khi nâng cấp. Bản 4 thêm bốn bảng cho lượt giải thế, không sửa bảng cũ. `tests/upgrade.rs` nâng tệp thật do bản 1, 2 và 3 ghi, nên khi thêm bước mới thì chép thêm một tệp mẫu của bản trước.

## Quy ước lệnh

1. Người giữ ghế nào cũng được tạm dừng và chạy tiếp. Riêng ván `wxf-2018` hoặc `cxa-2020` có tính giờ giữa hai người khác nhau thì người chơi không tự tạm dừng được, vì sách chỉ cho trọng tài dừng đồng hồ (WXF 6.4, CXA 22.2). Một người giữ cả hai ghế thì vẫn tạm dừng được. Host vẫn tự dừng khi đóng.
2. Hoãn nước lùi về lượt gần nhất của người xin, nên có thể gỡ cả nước đối phương vừa đáp. Người giữ cả hai ghế lùi một lượt. Chỉ dùng được khi ván bật `allow_undo` và chưa kết thúc. Ván `wxf-2018` và `cxa-2020` luôn tắt `allow_undo` (WXF 4.3, CXA 5.7).
3. Nhận thua được cả khi không đến lượt hoặc đang tạm dừng. Người giữ cả hai ghế thì bên đang đến lượt thua.
4. Đề nghị hòa: gửi `offer_draw` rồi `answer_draw` qua `host.submit_wire`. Lời đang chờ nằm ở `MatchState.draw_offer`.
   - Chỉ có một lời chờ tại một lúc, và chỉ đối phương được trả lời. Người giữ cả hai ghế thì đề nghị thay bên đang đến lượt, rồi tự trả lời cho ghế kia.
   - Đồng hồ vẫn chạy trong lúc chờ. Bên nhận đi một nước hợp lệ là từ chối. Bên đề nghị đi tiếp thì lời vẫn chờ.
   - Tạm dừng hoặc tắt máy không làm mất lời đề nghị, nhưng phải `resume` rồi mới trả lời được. Hoãn nước hoặc hết ván thì xóa lời đó.
   - Ván `cxa-2020` theo sách: không được đề nghị trong 25 hiệp đầu (CXA 4.3, `forbidden`), chỉ đề nghị khi đến lượt mình (CXA 22.1, `wrong_turn`), và đã đề nghị nhiều hơn đối phương một lần thì phải chờ đối phương đề nghị (CXA 8.1.3, 22.1, `forbidden`). Cờ thế không tính 25 hiệp đầu.
   - Ván `wxf-2018` theo sách: chỉ đề nghị sau khi vừa đi xong nước của mình, tức là lúc đến lượt đối phương (WXF 17.3.H, `wrong_turn`), và không được đề nghị hai lần liền khi đối phương chưa đề nghị lần nào ở giữa (WXF 13.5, `forbidden`). Người giữ cả hai ghế không bị xét điều đầu, vì giao ước coi họ là bên đang đến lượt. WXF 12.11 cho trọng tài yêu cầu chơi tiếp khi hòa trước 40 hiệp; máy không có trọng tài nên nhận hòa luôn.
   - `casual-v1` chỉ theo giao ước, không giới hạn thêm.
5. `resume` khi ván đang chạy, hoặc hoãn khi chưa có nước của mình, trả `forbidden`.

## Kiểm thử ngẫu nhiên

`tests/soak.rs` chơi ngẫu nhiên nhiều ván xen kẽ, tắt đột ngột, cắt cụt WAL rồi mở lại, và so từng bước với một mô hình riêng. `dt-rules` có `tests/selfplay.rs`, so từng thế với bản luật thứ hai. Mặc định cả hai chạy ít. Trước khi phát hành hoặc sau khi sửa Host và luật thì chạy lâu hơn:

```sh
DT_SOAK=50 cargo test --release -p dt-host --test soak -- --nocapture
DT_SOAK=1000 cargo test --release -p dt-rules --test selfplay -- --nocapture
```

Khi sai, thông báo có số hạt để chạy lại đúng ván đó.

## Chưa có

- Kết nối cho agent.

## Loại thời gian

| Loại | Hằng số | Mỗi bên | Cộng mỗi nước |
|---|---|---:|---:|
| Tiêu chuẩn | `TimeControl::STANDARD` | 60 phút | 30 giây |
| Cờ nhanh | `TimeControl::RAPID` | 10 phút | 5 giây |
| Cờ chớp | `TimeControl::BLITZ` | 5 phút | 3 giây |

Ba mốc lấy từ tài liệu của WXF: [giải vô địch thế giới lần 19](https://www.wxf-xiangqi.org/images/2025wxf_shanghai/19th_WXF__World_Xiangqi_Championship_Regulations.pdf), [giải cờ nhanh lần 3](https://www.wxf-xiangqi.org/images/2025wxf_shanghai/19th_WXF__3rd_World_Open_Rapid_Tournament_Regulation.pdf) và [ván phụ cờ chớp](https://www.wxf-xiangqi.org/images/2025wxf_shanghai/19th_supplementary__rules19_.pdf). Giải trong nước có thể dùng mốc khác, khi đó tạo `TimeControl` riêng. Ván không tính giờ thì không tạo `Clock`.

Mã `ruleset` không đổi theo loại thời gian. Với `cxa-2020`, ván mỗi bên không quá 15 phút được xử theo điều riêng của cờ nhanh: hòa sau 50 hiệp không bắt quân, chỉ tính 8 nước chiếu.

## Dùng riêng đồng hồ

```rust
let mut clock = Clock::new(TimeControl::BLITZ, Side::Red);
clock.start(now)?;                  // bắt đầu ván, hoặc tiếp tục
clock.press(now)?;                  // vừa đi xong: trừ giờ, cộng giây, chuyển lượt
clock.stop(now)?;                   // tạm dừng hoặc hết ván
clock.set_turn(Side::Red, now)?;    // sau khi hoãn nước
let saved = clock.save(now);        // ghi cùng giao dịch của ván
let clock = Clock::from(saved);     // đọc lên, luôn đang dừng
```

- Lấy `now` một lần khi lệnh đến Host, trước khi kiểm luật và ghi đĩa, rồi dùng cho mọi bước của lệnh đó.
- Hẹn giờ theo `deadline()`. Khi hẹn đến hoặc khi có lệnh, gọi `timed_out(now)` trước rồi mới xét nước đi.
- `Clock` là `Copy`: sửa trên bản sao, ghi giao dịch xong mới thay bản đang dùng.

## Quy ước đồng hồ

1. Hết giờ là thua, kể cả khi đối phương không còn quân tấn công, đúng như WXF 6.1 và CXA 21.1. `reason` là `timeout`.
2. Nước đến đúng lúc hết giờ bị tính là trễ và không được cộng giây.
3. Tạm dừng thì cả hai đồng hồ dừng.
4. Hoãn nước không trả lại giờ đã dùng.
