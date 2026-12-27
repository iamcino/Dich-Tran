# dt-rules

Luật Cờ tướng của Dịch Trận, do đội B phụ trách. Không phụ thuộc thư viện ngoài khi chạy.

## Dùng

```rust
use dt_rules::{Position, Ruleset};

let mut pos = Position::initial();
pos.try_make("h2e2".parse()?)?;               // Host: kiểm tra rồi mới đi
for mv in pos.legal_moves() {                 // Engine: nước đã hợp lệ
    pos.make(mv);
    pos.unmake();
}
let result = pos.outcome(Ruleset::CasualV1);  // None khi còn đi tiếp
```

| Cần | Gọi |
|---|---|
| Dựng thế tự chọn, từ chối thế sai | `Position::from_board(board, turn)` |
| Đọc, ghi thế cờ dạng FEN | `Position::from_fen(fen)`, `pos.fen()` |
| Thế bắt đầu của cờ chấp | `Position::with_piece_odds`, `Position::with_move_odds` |
| Dựng lại ván từ `history` | `Position::replay(board, turn, &moves)` |
| Đi nước từ ngoài vào | `try_make`, lỗi thì thế cờ giữ nguyên |
| Đi nước lấy từ `legal_moves` | `make`, bản release không kiểm tra lại |
| Tránh cấp phát mỗi nút | `legal_moves_into(&mut moves)`, `captures_into(&mut moves)` |
| Còn nước đi không, dừng ở nước đầu tiên | `has_legal_move` |
| Xử theo đúng luật, nhịp và bản cài luật của ván đã lưu | `outcome_under(Terms { ruleset, pace, edition })` |
| Khóa bàn và lượt | `key`, cố định giữa các máy, không gồm lịch sử |

`legal_moves` chỉ xét cách đi của quân. Host tự trả danh sách rỗng khi ván tạm dừng, và phải xem `outcome` để dừng ván hòa. Bảng chuyển vị của Engine cần tính thêm `repetitions` và `quiet_plies`, vì `key` không chứa hai giá trị này.

## casual-v1

1. Hết nước đi là thua: `checkmate` khi bị chiếu, `no_moves` khi không.
2. Cùng bàn và lượt lần thứ ba, kể cả thế gốc: hòa, `repetition`.
3. 120 lượt liên tiếp không bắt quân: hòa, `no_capture`. Một lượt là một lần đi của một bên.

Xét theo đúng thứ tự trên. Không phân xử chiếu dai và đuổi dai.

## wxf-2018 và cxa-2020

Hai bộ luật thi đấu, viết theo nguyên văn World Xiangqi Rules 2018 (WXF) và Luật thi đấu cờ tướng 2020 của Hiệp hội Trung Quốc (CXA). Hết nước đi vẫn thua như `casual-v1`.

| | `wxf-2018` | `cxa-2020` |
|---|---|---|
| Chiếu dai một phía | thua ở lần thứ 4 | thua ở lần thứ 3 |
| Đuổi dai một phía | thua ở lần thứ 4 | thua ở lần thứ 4 |
| Dọa chiếu hết dai | được phép | cấm như đuổi dai |
| Hai bên phạm ngang nhau, hoặc không ai phạm | hòa ở lần thứ 4 | hòa ở lần thứ 4 |
| Lặp mà không ai phạm trong 25 hiệp đầu | hòa ở lần thứ 4 | Đỏ thua ở lần thứ 4 |
| Hai bên hết quân tấn công | hòa | hòa |
| Tấn công vòng quanh từ ba ô trở lên, thế chưa lặp đủ | thua sau 9 hiệp, cộng 2 hiệp để đổi nước | như WXF |
| Không bắt quân | hòa sau 50 hiệp | hòa sau 60 hiệp, cờ nhanh 50 |

- "Lần thứ" đếm số lần cùng bàn và lượt xuất hiện, kể cả lần đầu. Luật cho trọng tài nhắc ở lần thứ ba rồi mới xử; máy bỏ bước nhắc và xử ở lần thứ tư.
- Phải phạm luật suốt các vòng nối ba lần lặp gần nhất. Vòng cuối có phạm mà chưa đủ ba vòng thì chơi tiếp.
- Tấn công vòng quanh (CXA 23.4, WXF 17.3.G.IV): trong chín hiệp đầu, ô đích nào của bên phạm cũng phải quay lại ít nhất một lần, và cả 11 hiệp không có nước nhàn. Đợt tấn công đang tiến triển không bị tính. Sách không định nghĩa rõ "lặp lại", đây là cách hiểu chặt. Hai hiệp để đổi nước lấy từ CXA 23.5.2.3, sách WXF không ghi số hiệp. Khi không ai phạm hoặc hai bên phạm ngang nhau thì chơi tiếp, vì sách chỉ xét khi có người yêu cầu.
- Cờ nhanh là ván mỗi bên không quá 15 phút (CXA 27.2). Gọi `outcome_at(ruleset, Pace::Rapid)`. Sách WXF 2018 không có điều riêng cho cờ nhanh ngoài thời gian.
- Đếm hiệp không bắt quân: nước chiếu của bên xin hòa chỉ tính tối đa 10, cờ nhanh CXA là 8. Máy xử hòa ngay khi có một bên đủ điều kiện, không đợi xin.
- Lặp sớm (CXA 4.3): trong 25 hiệp đầu mà lặp không ai phạm, hoặc hai bên phạm ngang nhau, thì Đỏ phải đổi nước. Không đổi thì Đỏ thua, `early_repetition`. Máy coi lần lặp thứ ba là lời nhắc như trên. Điều này áp dụng cho khai cuộc chuẩn và cờ chấp, không áp dụng cho cờ thế vì thế bắt đầu là giữa ván (`Position::from_opening`).
- Hết khả năng thắng (CXA 4.2.2, WXF 3.2.A): hai bên chỉ còn Tướng, Sĩ, Tượng thì hòa, `no_winning_chance`. Test vét mọi cách đứng cho thấy khi đó không ai có thể thua. `casual-v1` không có điều này.
- `reason` là `perpetual_check` hoặc `perpetual_chase` khi có bên phạm luật. Bên thua là bên phạm.

Giới hạn đã biết:

- Kết luận khớp mọi hình có vòng lặp trong hai cuốn luật: WXF 110/110, CXA 79/79. Tính chất từng nước của CXA khớp 317/336; 19 nước lệch không làm đổi kết luận.
- Luật CXA không có thuật toán, một số tiêu chí được rút từ chính các hình này. Chưa có bộ thế độc lập để kiểm chứng, nên thế lạ vẫn có thể bị xử khác trọng tài.
- Hết khả năng thắng chỉ được máy nhận ra khi hai bên chỉ còn Tướng, Sĩ, Tượng. Các thế hòa cần nhận định, như một Pháo không ngòi, thì người chơi đề nghị hòa.
- Phân xử CXA trung bình khoảng 1,5 ms một nước, có thế tới 0,13 giây. Chỉ chạy khi thế đã lặp đủ số lần hoặc khi có bên đi vòng quanh như trên. Engine không nên gọi `outcome` với `cxa-2020` ở mọi nút lặp.

## co-up-v1

Cờ úp dùng kiểu riêng `CoUpPosition`, theo giao ước [co-up-v2.md](../../contracts/co-up-v2.md). Bàn như `Board`, thêm `8` và `-8` là quân úp.

```rust
let mut pos = CoUpPosition::initial();
let (reveals, captures_dark) = pos.uncovers(mv);   // nước này làm lộ quân nào
pos.try_make(mv, Drawn { revealed, captured })?;   // Host bốc rồi đưa vào
let result = pos.outcome();
```

- Quân úp đi như quân gốc của ô nó đứng. Quân đã lật đi theo quân thật, riêng Sĩ ra khỏi cung và Tượng qua sông được, nên cả hai cũng chiếu được Tướng.
- Crate này không bốc thăm và không giữ danh tính quân còn úp. `pool` là số quân chưa lộ thật, chỉ Host được biết.
- `legal_moves`, `in_check` và `outcome` chỉ phụ thuộc bàn cờ công khai.
- Xét kết thúc theo thứ tự: hết nước đi là thua; chỉ còn hai Tướng là hòa, `no_winning_chance`; thế lặp lần thứ ba; 120 lượt không ăn quân là hòa, `no_capture`. Lật quân không đếm lại.
- Khi lặp lần thứ ba, bên chiếu ở mọi nước của vòng lặp thua, `perpetual_check`, nếu bên kia không chiếu suốt. Còn lại hòa, kể cả đuổi dai.

## Cờ chấp và FEN

Cờ chấp chỉ đổi thế bắt đầu. Sau đó ván theo đúng bộ luật đã chọn.

- Chấp quân: bên chấp bỏ quân của mình, và theo lệ thường được đi trước ([象棋屋](https://www.xiangqiwu.com/c-xiangqicanju/p-230915110415257)).
- Chấp hai hoặc ba nước: bên được chấp cầm Đỏ, đi liền các nước đó bằng những quân khác nhau, không bắt quân và không qua sông (cùng nguồn). Chấp một nước là khai cuộc chuẩn.
- Không làm các lệ bảo vệ quân của từng nơi, như Tốt giữa không được bắt khi chấp hai Mã (铁兵) hay không được bắt Xe ở cột 2, 8 (出林车). Các lệ này đổi luật đi quân nên cần mã `ruleset` riêng.
- FEN đọc được cả chữ `N`, `B` lẫn `H`, `E` của [WXF](https://www.wxf-xiangqi.org/images/computer-xiangqi/fen-for-xiangqi-chinese-chess.pdf), lượt Đỏ là `w` hoặc `r`. Khi ghi thì dùng `N`, `B`, `w`. Số lượt không bắt quân trong FEN bị bỏ qua khi đọc.

## Kiểm tra

Chạy trong `crates/rules`:

```sh
cargo test
cargo run --release --example perft -- 4
```

- `tests/contract.rs`: so bàn, lượt, chiếu và tập nước hợp lệ với `contracts/states.json`.
- `tests/co_up.rs`: chơi ngẫu nhiên đến hết ván, mỗi thế so nước hợp lệ và chiếu với một bộ sinh nước viết riêng.
- `tests/perft.rs`: 44, 1.920, 79.666 nút, từng nhánh so với bộ sinh nước viết riêng trong `tests/common`.
- `src/diagrams.rs`: hai bộ phân xử so với `fixtures/wxf-diagrams.json` và `fixtures/cxa-diagrams.json`, và chạy qua ván ngẫu nhiên. `added_plies` là số nước thêm vào vì sách dừng trước khi thế lặp lại.
- `tests/starts.rs`: FEN, chấp quân và chấp nước.
- `tests/tournament.rs`: hai bộ luật thi đấu qua API công khai.
- `tests/edge_cases.rs`: luật lặp, 120 lượt, và các thế trong `fixtures/edge-cases.json`. Tệp này dùng chữ hoa cho Đỏ, chữ thường cho Đen, hàng 9 ở trên.
