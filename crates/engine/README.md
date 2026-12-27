# dt-engine

Engine Cờ tướng của Dịch Trận, do đội B phụ trách. Viết bằng Rust, chạy offline bằng CPU, một luồng, không cần tệp trọng số. Luật lấy hoàn toàn từ `dt-rules`. Chỉ chơi cờ tướng thường, chưa có cờ úp.

## Dùng từ desktop

Xin việc từ Host, xem mục "Đấu với máy" trong [README của Host](../host/README.md).

```rust
let engine = Engine::start(64 << 20)?;      // trần RAM của bảng chuyển vị
engine.search(job, move |event| { ... })?;  // trả về ngay, sự kiện đến trên luồng của engine
engine.cancel(&search_id);                  // gọi nhiều lần cũng được
```

- Mỗi yêu cầu được nhận có nhiều `info` rồi đúng một sự kiện cuối: `best` hoặc `cancelled`.
- Mỗi lúc chỉ có một lần tìm. Yêu cầu mới hủy yêu cầu cũ.
- Yêu cầu sai trả `JobError` ngay: model lạ, bản cài luật chưa hỗ trợ, snapshot không khớp lịch sử. Engine không tự đổi model hay luật.
- `limits.threads` lớn hơn 1 vẫn chạy một luồng.
- Hết ngân sách trước khi xong vòng đầu thì trả nước tốt nhất trong số đã thử, `depth` 0 và `pv` rỗng. Mức Dễ gặp việc này ở khoảng 6% thế cờ.
- Ván đã kết thúc thì `move` là null, `reason` là lý do.

## Mức chơi

| Mức | Số nút | Thời gian tối đa |
|---|---:|---:|
| `easy` | 600 | 1 giây |
| `medium` | 20.000 | 2 giây |
| `hard` | 4.000.000 | 5 giây |

Cách chọn mốc: Dễ nhìn trước khoảng một đến hai lượt, ngang engine chỉ tìm sâu 1 (54% điểm sau 120 ván) và kém tìm sâu 2 (28%). Khó dừng dưới 2 giây trên máy đo. Đây là số tự đấu, chưa có người chơi thật thử.

Số nút quyết định sức chơi, nên cùng thế cờ thì máy nào cũng ra cùng nước, trừ khi hết thời gian trước. Hệ quả là máy đi lại đúng nước cũ nếu người chơi lặp lại đúng ván cũ.

## Cách tìm

- Negamax alpha-beta tìm sâu dần, chỉ dùng kết quả của vòng đã tìm xong. PVS, giảm độ sâu cho nước xếp cuối, bỏ nhánh có điểm tĩnh quá xa, tìm thêm khi bị chiếu.
- Hết độ sâu thì xét tiếp các nước bắt quân, tối đa 12 lượt. Bị chiếu thì thử mọi nước đỡ.
- Bảng chuyển vị cỡ cố định. Điểm dựa trên lặp thế hoặc đếm lượt không được ghi vào bảng. Khóa gồm cả các thế đã lặp, và số lượt không bắt quân khi gần giới hạn hòa.
- Đánh giá là vật chất cộng vị trí. `EVAL_VERSION` tăng khi đổi số.
- Kết quả ván hỏi thẳng `Position::outcome_under`. Trong nhánh tìm, thế quay lại lần đầu đã được coi là lặp mãi: hòa, hoặc bên chiếu dai chịu thiệt nếu là luật thi đấu.

Giới hạn đã biết:

- Đuổi dai chỉ được xét khi luật thật sự xử, nên máy có thể đuổi vài vòng rồi mới đổi nước. Điều chín hiệp tấn công chỉ xét ở nước sắp đi và nước đáp, vì phân xử tốn cỡ một mili giây.
- Một lần phân xử CXA có thể mất tới 0,13 giây, và lệnh hủy phải chờ xong lần đó. Chỉ xảy ra khi thế đã lặp nhiều.
- Chưa có sách khai cuộc, bảng tàn cuộc, NNUE. Chưa đo Elo.

## Đo

```sh
cargo run --release -p dt-engine --bin cino-engine-bench -- speed 100 500 2000
cargo run --release -p dt-engine --bin cino-engine-bench -- cancel 200
cargo run --release -p dt-engine --bin cino-engine-bench -- ablate 6
cargo run --release -p dt-engine --bin cino-engine-bench -- levels
cargo run --release -p dt-engine --bin cino-engine-bench -- match easy medium 40
```

Bộ thế ở `fixtures/positions.json`. Kết quả gốc ở [`bench/`](bench/).

Windows x64, máy CI của GitHub (Intel Xeon Platinum 8573C), một luồng, bảng 64 MiB, 10 thế. Chưa đo trên máy của người chơi.

| Giới hạn | Nút (cả 10 thế) | Nút mỗi giây | Độ sâu | Lâu nhất |
|---:|---:|---:|---|---:|
| 100 ms | 1,6 triệu | 2,1 triệu | 6–9 | 100 ms |
| 500 ms | 10,2 triệu | 2,3 triệu | 7–11 | 500 ms |
| 2.000 ms | 39,2 triệu | 2,3 triệu | 8–12 | 2.000 ms |

- RAM cao nhất của cả tiến trình: 72 MB.
- Hủy 200 lần: p50 0,01 ms, p95 0,04 ms, lâu nhất 15 ms.

| Mức, trên 80 thế | Thời gian giữa | Lâu nhất | Độ sâu giữa |
|---|---:|---:|---:|
| Dễ | 0,3 ms | 0,4 ms | 2 |
| Vừa | 7 ms | 11 ms | 5 |
| Khó | 1,3 giây | 2,0 giây | 11 |

Tự đấu trên Linux, chỉ giới hạn nút: Dễ gặp Vừa 120 ván, Vừa thắng 108, hòa 12. Vừa gặp Khó 16 ván, Khó thắng 15, hòa 1.

Workflow `engine-bench.yml` đo lại trên Windows mỗi khi engine đổi. Bản đo trên Linux (Xeon 2,1 GHz) cho tốc độ tương đương, ở `bench/speed.json`.

## Luật biên

`tests/rulings.rs` đưa engine tới ngay trước nước làm luật xử, ở mọi hình có vòng lặp trong sách WXF (110) và CXA (79), rồi chơi thêm ván với đối thủ hay đi qua đi lại. Engine phải đổi nước khi sắp thua vì luật và phải lấy phần thắng khi có. Chạy lâu hơn bằng `DT_SOAK`:

```sh
DT_SOAK=20 cargo test --release -p dt-engine --test rulings -- --nocapture
```
