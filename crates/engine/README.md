# dt-engine

Engine Cờ tướng của Dịch Trận, do đội B phụ trách. Viết bằng Rust, chạy offline bằng CPU, một luồng, không bắt buộc có tệp trọng số. Luật lấy hoàn toàn từ `dt-rules`. Chỉ chơi cờ tướng thường, chưa có cờ úp.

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

## Tự nâng cấp

Engine tự đấu, học từ các ván đó, rồi chỉ thay bộ đánh giá khi bản mới thắng bản cũ rõ ràng. Chạy bằng CPU trên máy người chơi, không mạng, không tải lên hay tải về gì. Theo yêu cầu của Cino, việc này luôn chạy khi mở ứng dụng, và học từ mọi ván đã xong, bất kể hai bên là ai.

```rust
// dt_host. Giữ giá trị này suốt đời ứng dụng, bỏ đi là dừng.
let upgrade = AutoUpgrade::start(&host, &dir, |event| { /* UpgradeEvent, có thể bỏ qua */ })?;
```

- Học từ ván thật: `Host::played` đưa 2.000 ván gần nhất, gồm người với người, người với máy và lượt giải thế. Engine tự chấm từng thế rồi ghép với kết quả ván. Cứ năm ván tự đấu có một ván đi tiếp từ giữa một ván thật. Ván hết giờ chỉ lấy thế cờ, không lấy kết quả. Tệp học không mang tên người hay mã ván. Cờ úp chưa có, vì engine chưa chơi cờ úp.
- Dùng một luồng ở nền. Một đợt không hơn được bản cũ thì nghỉ 10 phút, rồi gấp đôi dần tới 6 giờ.
- Ứng dụng kèm sẵn một bản đã học (`models/bundled.net`, lý lịch ở `bundled.json`). Kho trống hay hỏng thì dùng bản này.
- Mạng nhỏ (`net.rs`, 64 nút ẩn mỗi bên, tệp 162 KB) chỉ học phần chênh so với `eval.rs`. Mạng toàn số 0 chơi đúng như engine gốc. Tính bằng số nguyên, nên máy nào cũng ra cùng điểm.
- Một đợt gồm 4.000 ván tự đấu, luyện, rồi kiểm định. Cứ năm ván có một ván bắt đầu từ thế trong sách (`puzzles/book.txt`) hoặc thế engine từng tự đấu ra (`puzzles/self-play.txt`): engine chỉ nhận thế cờ, không có lời giải, và tự tìm cách thắng.
- Dữ liệu của 16.000 ván gần nhất được giữ cho các đợt sau. Mỗi ván làm lại được từ hạt giống của nó. Thế trùng bị bỏ. Sai số đo trên các ván để riêng.
- Kiểm định: tìm ra chiếu hết không ít hơn bản cũ trong `puzzles/tactics.txt`, rồi đấu 200 cặp ván đổi màu từ khai cuộc chưa từng dùng để học, 20.000 nút mỗi nước. Chỉ thay khi cận dưới của khoảng tin cậy 95%, lấy mẫu lại 10.000 lần theo cặp, lớn hơn 50%.
- Dừng hay mất điện lúc nào cũng được: chạy lại thì tiếp từ chỗ dở, và bản đang dùng luôn nguyên vẹn. Tệp mạng hỏng thì tự lấy bản trước, rồi tới bản kèm ứng dụng. Quay về bản trước bằng tay: `ModelStore::roll_back`.
- Ván đang mở giữ bản của nó. Bản mới chỉ dùng cho ván mở sau đó. Giải thế, phân tích ván và chấm điểm luôn dùng engine gốc, để điểm các lần so được với nhau.
- Tỉ lệ thắng chỉ so hai bản với nhau ở cùng số nút, không phải Elo.

Chạy tay bằng `cino-trainer`, cách dùng ở đầu `src/bin/trainer.rs`.

## Chấm điểm

`scoring-v2` nằm trọn trong `src/scoring.rs`, Cino duyệt ngày 2026-12-27. Đổi số nào cũng phải đổi tên phiên bản. Bản này khác `scoring-v1` ở điểm ván và mức hồ sơ; điểm Giải thế và xếp loại nước đi giữ nguyên.

Điểm Giải thế: `round(B × (0,7 + 0,3 × e) × h)`.

- B là 100, 200, 300 theo độ khó Dễ, Vừa, Khó.
- e là số nước thắng ngắn nhất đã chứng minh chia cho số nước đã đi, nhiều nhất là 1. Thế hòa luôn có e = 1.
- h là 1 khi không gợi ý, 0,85 khi gợi ý quân nên đi, 0,6 khi gợi ý cả nước. Đã xem lời giải thì không có điểm.

Chất lượng nước đi trong ván thường, do `review` chấm sau khi ván xong:

- Mỗi nước tìm hai lần ở cùng thế: nước tốt nhất, rồi riêng nước đã đi. So ở cùng độ sâu, mỗi lần 100.000 nút.
- `chất lượng một nước = 100 × exp(−mất / 100)`.
- `điểm ván = 100 × exp(−mất trung bình / 100)`, tức trung bình nhân của chất lượng từng nước. Điểm hồ sơ tính như vậy trên mọi nước của mọi ván.
- Mất tới 10 là tốt nhất, 50 là tốt, 120 là chưa chính xác, 300 là sai, hơn nữa là sai nặng. Một Tốt là 90.
- Chỉ xếp loại, không cho số: nước ở thế mà một bên đã hơn từ 600, và nước dính thắng chắc hay thua chắc. Nước duy nhất là `forced`. Tìm chưa sâu 4 lượt thì là `unclear`.

Đo trên 836 ván của 25 kiểu người chơi mô phỏng, `eval-1`, gộp mọi đối thủ:

| Người chơi | `scoring-v1` | `scoring-v2` |
|---|---:|---:|
| Đi bừa gặp máy | 73 | 13 |
| Đi bừa, mọi đối thủ | 43 | 1 |
| Một phần tư số nước là đi bừa | 76 | 31 |
| Dễ | 82 | 59 |
| Vừa | 95 | 90 |
| Khó | 97 | 94 |

Mức ước lượng trong hồ sơ: dưới 45 là `beginner`, tới 74 là gần mức Dễ, từ 75 là gần mức Vừa, từ 93 và đủ 20 ván là gần mức Khó. Giới hạn đã biết:

- Điểm một ván dao động nhiều và còn theo đối thủ, nên hồ sơ cần ít nhất 5 ván và 30 nước được chấm mới có mức.
- Từ khoảng 90 thang gần chạm trần: engine 40.000 nút cũng được 94 như mức Khó.
- Chưa đối chiếu với người chơi thật.
- Các mốc gắn với `eval-1` và 100.000 nút. Chấm bằng ít nút hơn thì điểm cao lên. Đổi một trong hai thì phải đo lại mốc.

## Đo

```sh
cargo run --release -p dt-engine --bin cino-engine-bench -- speed 100 500 2000
cargo run --release -p dt-engine --bin cino-engine-bench -- cancel 200
cargo run --release -p dt-engine --bin cino-engine-bench -- ablate 6
cargo run --release -p dt-engine --bin cino-engine-bench -- levels
cargo run --release -p dt-engine --bin cino-engine-bench -- match easy medium 40
cargo run --release -p dt-engine --bin cino-engine-bench -- review easy medium 8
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
