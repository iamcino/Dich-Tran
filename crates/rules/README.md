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
| Dựng lại ván từ `history` | `Position::replay(board, turn, &moves)` |
| Đi nước từ ngoài vào | `try_make`, lỗi thì thế cờ giữ nguyên |
| Đi nước lấy từ `legal_moves` | `make`, bản release không kiểm tra lại |
| Tránh cấp phát mỗi nút | `legal_moves_into(&mut moves)` |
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
| Không bắt quân | hòa sau 50 hiệp | hòa sau 60 hiệp |

- "Lần thứ" đếm số lần cùng bàn và lượt xuất hiện, kể cả lần đầu. Luật cho trọng tài nhắc ở lần thứ ba rồi mới xử; máy bỏ bước nhắc và xử ở lần thứ tư.
- Phải phạm luật suốt các vòng nối ba lần lặp gần nhất. Vòng cuối có phạm mà chưa đủ ba vòng thì chơi tiếp.
- Đếm hiệp không bắt quân: nước chiếu của bên xin hòa chỉ tính tối đa 10. Máy xử hòa ngay khi có một bên đủ điều kiện, không đợi xin.
- `reason` mới: `perpetual_check` và `perpetual_chase`. Bên thua là bên phạm luật.

Mọi chuỗi `reason` và hai mã luật mới là đề xuất, đội A chưa chốt trong giao ước.

Giới hạn đã biết:

- Kết luận khớp mọi hình có vòng lặp trong hai cuốn luật: WXF 110/110, CXA 79/79. Tính chất từng nước của CXA khớp 317/336; 19 nước lệch không làm đổi kết luận.
- Luật CXA không có thuật toán, một số tiêu chí được rút từ chính các hình này. Chưa có bộ thế độc lập để kiểm chứng, nên thế lạ vẫn có thể bị xử khác trọng tài.
- Chưa làm: CXA 23.4 và WXF 17.3.G.IV (chín hiệp tấn công từ ba điểm trở lên khi chưa lặp đủ), luật riêng cho cờ nhanh.
- Phân xử CXA trung bình khoảng 1,5 ms một nước, có thế tới 0,13 giây. Chỉ chạy khi thế đã lặp đủ số lần. Engine không nên gọi `outcome` với `cxa-2020` ở mọi nút lặp.

## Kiểm tra

Chạy trong `crates/rules`:

```sh
cargo test
cargo run --release --example perft -- 4
```

- `tests/contract.rs`: so bàn, lượt, chiếu và tập nước hợp lệ với `contracts/states.json`.
- `tests/perft.rs`: 44, 1.920, 79.666 nút, từng nhánh so với bộ sinh nước viết riêng trong `tests/common`.
- `src/diagrams.rs`: hai bộ phân xử so với `fixtures/wxf-diagrams.json` và `fixtures/cxa-diagrams.json`, và chạy qua ván ngẫu nhiên. `added_plies` là số nước thêm vào vì sách dừng trước khi thế lặp lại.
- `tests/tournament.rs`: hai bộ luật thi đấu qua API công khai.
- `tests/edge_cases.rs`: luật lặp, 120 lượt, và các thế trong `fixtures/edge-cases.json`. Tệp này dùng chữ hoa cho Đỏ, chữ thường cho Đen, hàng 9 ở trên.
