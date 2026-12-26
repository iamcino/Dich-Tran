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

Xét theo đúng thứ tự trên. Chưa có luật chiếu dai và đuổi dai. Bốn chuỗi `reason` là đề xuất, đội A chưa chốt trong giao ước.

## Kiểm tra

Chạy trong `crates/rules`:

```sh
cargo test
cargo run --release --example perft -- 4
```

- `tests/contract.rs`: so bàn, lượt, chiếu và tập nước hợp lệ với `contracts/states.json`.
- `tests/perft.rs`: 44, 1.920, 79.666 nút, từng nhánh so với bộ sinh nước viết riêng trong `tests/common`.
- `tests/edge_cases.rs`: luật lặp, 120 lượt, và các thế trong `fixtures/edge-cases.json`. Tệp này dùng chữ hoa cho Đỏ, chữ thường cho Đen, hàng 9 ở trên.
