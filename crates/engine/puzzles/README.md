# Kho thế

Nội dung của chế độ Giải thế, do đội B giữ. Kiểu dữ liệu đưa ra ngoài theo giao ước [puzzle-v1](../../../contracts/puzzles-v1.md) và [analysis-v1](../../../contracts/analysis-v1.md). Ứng dụng đọc kho qua `Library::bundled()` rồi gắn vào Host, xem mục "Giải thế" của [dt-host](../../host/README.md).

| Tệp | Nội dung | Ai được đọc |
|---|---|---|
| `catalog.json` | Nguồn, quyền, thế cờ, mục tiêu | Mọi nơi. Ra giao diện qua `Catalog::public` |
| `solutions.json` | Lời giải và bằng chứng | Chỉ phần kiểm, phần đối chiếu và chế độ Học lời giải |
| `book-solved.txt`, `self-play.txt` | Thế và bằng chứng dạng gọn | Như `solutions.json`; phần công khai do `Library` tách ra |
| `book-open.txt` | 141 thế sách ghi Đỏ thắng mà chưa chứng minh được. Chỉ có thế cờ, engine tự nâng cấp dùng để thử sức | Mọi nơi |
| `book-rules.txt` | Thế sách chỉ thắng theo luật thi đấu, vì bên thủ chỉ còn cách chiếu mãi. Ứng dụng chưa dùng | Phần kiểm |
| `samples.json` | 10 `AnalysisReport` mẫu do mã thật tính ra | Đội A, để ghép thử |

## Ba thế đầu

| Thế | Mục tiêu | Điều đã chứng minh |
|---|---|---|
| Song lộ khuy ngư (雙鷺窺魚) | Đỏ thắng | Nhanh nhất 4 nước, chỉ một nước đầu đạt được |
| Thu binh bãi chiến (收兵罷戰) | Hòa | Không bên nào thua được nếu đi đúng. Đỏ có 5 nước đầu, 3 nước thua |
| Hồng Môn toái đẩu (鴻門碎斗) | Đỏ thắng | Nhanh nhất 4 nước, có hai nước đầu khác nhau cùng đạt |

- Hai thế thắng đúng với cả ba bộ luật. Thế hòa chỉ chứng minh cho `casual-v1`, vì hai bộ luật thi đấu còn xử chiếu dai và đuổi dai.

## Nguồn và quyền

Cả ba thế ở *Thích Tình Nhã Thú* (適情雅趣), in năm 1570, đã hết thời hạn bảo hộ. Kho chỉ lấy tên thế, vị trí quân và nước đi trong sách. Không lấy lời bình hay hình của các bản in lại.

Vị trí quân lấy ở chỗ hai bản chép trên mạng giống hệt nhau. Hai bản này khác nhau ở 37 trong 551 thế, nên thế nào lệch thì không nhận. **Chưa so với ảnh chụp sách gốc**, vì vậy `original_scan_checked` là `false`.

## Độ khó

| Mức | Khi nào | Số thế |
|---|---|---|
| Dễ | Engine tự thấy đường thắng trong 600 nút, sức của máy mức Dễ, và thế dài không quá 3 nước | 304 |
| Vừa | Thấy trong 20.000 nút, sức của máy mức Vừa | 799 |
| Khó | Chưa thấy trong 20.000 nút | 220 |

- Đo bằng số nút vì số này tăng theo cả độ dài lẫn độ rối của thế: nhiều nước đáp, có nước lặng hay nước bỏ quân thì phải tìm lâu hơn. Hàm đo ở `src/puzzle/rate.rs`, dùng hàm đánh giá gốc.
- Độ khó ghi sẵn trong tệp. Engine tự nâng cấp không làm độ khó hay điểm của người chơi đổi theo.
- Ba thế soạn tay đặt là vừa từ trước. Hai thế thắng đo lại cũng ra vừa.
- Đây là độ khó với máy, chưa đo trên người chơi thật.

```sh
cargo run --release -p dt-engine --bin cino-puzzle -- rate crates/engine/puzzles/self-play.txt > tệp-mới.txt
```

## Thế trong sách, do engine tự giải

`book-solved.txt` có 284 thế của Thích Tình Nhã Thú mà dự án tự chứng minh được là Đỏ thắng, dài từ 3 tới 25 nước. Mỗi dòng có số ván, tên tiếng Việt, tên gốc rồi bằng chứng, dạng tệp ở `src/puzzle/pack.rs`. Lời giải là của bộ giải, không chép biến trong sách.

Thế nào cũng có cây thắng đủ mọi nước đáp của Đen, đã kiểm lại theo cả ba bộ luật. Khác nhau ở chỗ số nước có chắc là ít nhất không:

| Dấu sau số nước | Cách tìm | Số nước | Số thế |
|---|---|---|---|
| không có | Vét cạn | Chắc chắn ít nhất | 52 |
| `+` | Đỏ chiếu liên tục | Ít nhất nếu chỉ chiếu. Có thể còn cách nhanh hơn bằng nước lặng | 169 |
| `*` | Engine chọn nước cho Đỏ, có nước lặng | Chỉ biết là thắng | 63 |

- Với hai loại sau, số nước chỉ là mốc tính điểm, và `optimal_solver_moves` để trống trừ khi lần chấm tự vét cạn được.
- Còn 141 thế sách ghi Đỏ thắng mà chưa chứng minh được, ở `book-open.txt`. Đem cả 191 thế còn lại của đợt trước hỏi engine đối chứng với 1,5 triệu nút mỗi thế: 76 thế nó thấy Đỏ chiếu hết, 102 thế nó cho Đỏ hơn mà chưa thấy chiếu hết, 13 thế nó không thấy Đỏ hơn. Mười ba thế này có thể đã chép sai từ sách, chưa đối chiếu được. Kết quả đó chỉ để tìm lý do, không đưa vào kho hay dữ liệu học.
- `book-rules.txt` giữ riêng các thế chỉ thắng theo `wxf-2018` và `cxa-2020`: bên thủ sống được là nhờ chiếu mãi, mà luật thi đấu xử bên đó thua. Theo `casual-v1` thì hòa, nên các thế này vẫn nằm trong `book-open.txt` và không bao giờ được đưa ra như một thế thắng của luật thường. `cino-puzzle rules` cho trọng tài đánh lại mọi đường đỡ theo cả ba bộ luật.
- Tên tiếng Việt là âm Hán Việt do Claude phiên từ tên chữ Hán, chưa có người đọc lại. Chữ phồn thể chuyển bằng máy từ bản chép giản thể.
- Mã thế theo số ván của sách, dạng `thich-tinh-137`.

```sh
cargo run --release -p dt-engine --bin cino-puzzle -- book thế.tsv > thế-giải-được.txt
```

## Thế engine tự đấu ra

`self-play.txt` có các thế nảy ra khi engine đấu với chính nó, do bộ giải của dự án tự chứng minh. Không lấy từ sách, trang web hay ứng dụng nào. Mỗi dòng một thế, dạng tệp ở đầu `src/puzzle/pack.rs`.

- Đỏ đi trước, thắng bắt buộc trong ít nhất hai nước, và có đúng một nước đầu nhanh nhất.
- Đỏ chưa hơn hẳn: điểm tĩnh dưới 400, khoảng một Pháo.
- Mỗi ván lấy nhiều nhất một thế. Thế trùng hoặc soi gương bị bỏ.
- Bằng chứng được đọc và kiểm khi có người mở thế đó. Test và `cino-puzzle check` kiểm cả tệp.
- Mã thế tính từ bàn cờ, tên thế tính theo số dòng. Vì vậy chỉ thêm dòng ở cuối tệp.

```sh
cargo run --release -p dt-engine --bin cino-puzzle -- mine 1 1000 > thế-mới.txt
```

## Thế để engine tự học

`book.txt` có 514 thế của Thích Tình Nhã Thú, là các thế mà hai bản chép giống hệt nhau. Chỉ có vị trí quân, không có tên, lời giải hay lời bình. Đây là chỗ bắt đầu cho ván tự đấu, gồm cả những thế chưa chứng minh được. Thế nào đã chứng minh thì nằm ở `book-solved.txt`.

`tactics.txt` là 22 thế trong đó mà engine gốc tìm ra chiếu hết trong 5.000 nút, dùng để loại bản mới bỏ sót đòn.

## Bằng chứng

- **Thắng**: cây có đủ mọi nước đáp hợp lệ của Đen, nhánh nào cũng dẫn tới Đen hết nước. `verify` đi lại cây bằng `dt-rules`, không gọi bộ giải.
- **Nhanh nhất**: không có cây nào để kiểm, nên `verify_shortest` vét cạn lại. Test so với một bản vét cạn viết riêng.
- **Hòa**: hai bảng giữ, mỗi bên một bảng, trả lời mọi thế có thể gặp. Theo bảng thì bên đó không bao giờ hết nước, nên ván chỉ có thể lặp hoặc đủ 120 lượt.

## Đánh giá một lượt giải

`assess` nhận `AnalysisJob` và tự tìm, không nhận lời giải. Sau đó `grade` mới đối chiếu với kho và lập `AnalysisReport`.

| `comparison` | Khi nào |
|---|---|
| `matched` | Mọi nước của Đỏ đều nằm trong lời giải của kho |
| `equivalent` | Nằm ngoài, nhưng nước nào cũng được chứng minh là tốt ngang |
| `better` | Bộ giải chứng minh được đường ngắn hơn số ghi trong kho. Khi đó kho cần sửa, trừ thế có dấu `+` hoặc `*` |
| `different` | Vẫn thắng chắc nhưng chậm hơn, hoặc đã đi nước thua |
| `unproven` | Chưa đủ căn cứ |

- Nộp khi ván chưa xong luôn là `provisional`. Thế gốc nào cũng thắng chắc, nên nếu nhận thì nộp ngay cũng thành đã giải.
- Thắng hoặc hòa nhờ hết giờ, xin thua, thỏa thuận hay đối phương phạm luật lặp cũng là `provisional`.
- Đỏ thắng ở thế hòa là đã giải. Không vì vậy mà thành `better`, vì chỉ thắng được khi Đen đi sai.
- `best`, `played_eval` và `quality` để trống: ở thế giải thì xét từng nước còn giữ được mục tiêu hay không, chứ không chấm theo điểm vị trí.
- `points` theo `scoring-v2`, xem [Chấm điểm](../README.md#chấm-điểm). Trống khi chưa giải được hoặc đã xem lời giải.
- Hết ngân sách thì thiếu kết luận chứ không sai kết luận. Giải thế hòa trên cần khoảng 570.000 nút và 120 MB.

## Thêm một thế

1. Thêm nguồn và thế vào `catalog.json`, thêm mục có `book_line` vào `solutions.json`.
2. Chạy các lệnh dưới, rồi `cargo test -p dt-engine`.

```sh
cargo run --release -p dt-engine --bin cino-puzzle -- build crates/engine/puzzles
cargo run --release -p dt-engine --bin cino-puzzle -- check crates/engine/puzzles
cargo run --release -p dt-engine --bin cino-puzzle -- samples crates/engine/puzzles
```

Sửa một thế đã phát hành thì phải tăng `catalog_version`.
