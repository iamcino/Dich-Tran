# dt-engine

Engine Cờ tướng của Dịch Trận, do đội B phụ trách. Viết bằng Rust, chạy offline bằng CPU. Luật lấy hoàn toàn từ `dt-rules`. Chơi cờ tướng thường và cờ úp.

## Cờ úp

`dt_engine::co_up` là engine riêng cho cờ úp, vì quân úp làm mọi thứ khác đi.

- Máy chỉ nhận `CoUpSnapshot` đã lọc cho ghế của nó, đúng những gì một người ngồi chỗ đó được thấy. Nó không biết quân úp nào là quân gì, và không biết quân úp nào của mình đã bị ăn.
- Nước lật quân có nhiều kết quả. Điểm của nó là trung bình theo xác suất từng quân còn trong túi. Mỗi nước lật thử trước với một quân "giá trung bình", nước nào có vẻ hơn mới xét từng khả năng.
- Chấm điểm bằng giá quân, chỗ đứng, quân úp tính 60% giá trung bình của túi, rồi cộng phần chênh của một mạng nhỏ (`src/co_up/net.rs`, 256 nút ẩn, `models/co-up.net`, 0,9 MB). Mạng thấy quân đứng ở ô nào, quân nào còn úp và mỗi bên còn những quân gì chưa rõ, tức đúng những gì ghế đó được thấy. Nó chỉ học từ ván cờ úp tự đấu của engine này, không có thầy ngoài.
- Cách tìm nhớ nước hay giữa các nước trong cùng ván và biết ô nào đang bị dọa (`src/co_up/view.rs`, `risks`). Phần này cũng chỉ tính từ những gì ghế của máy được thấy. Các con số chỉnh ở 50.000 nút, vì số chỉnh ở chỗ nông không dùng được khi máy nghĩ lâu.
- Năm mức chơi như cờ thường, cùng tỉ lệ thắng nhắm tới, xem [Mức chơi](#mức-chơi). Điểm luyện tập tính riêng, vì giỏi cờ thường chưa chắc giỏi cờ úp. Người mới bắt đầu ở 400 điểm. Các mức nương tay luôn một luồng; dùng hết sức thì được nhiều luồng như cờ thường. Ván tạo trước khi có cách này vẫn là 300 nút, 10.000 nút và 5 giây.
- Kỳ Tiên biết gài (`src/co_up/play.rs`), nhưng chỉ khi đối thủ trong ván này đã mất trung bình từ 20 điểm mỗi nước, không tính lượt có quân vừa lật. Không gài bằng nước lật quân. Số đo ở `tools/teach/TIEN-DO.md`.
- Các ngân sách cũ cách nhau rõ: 300 nút thắng cả 80 ván trước máy đi bừa và được 66,7 ± 6,9% trước máy chỉ nhìn một lượt; 10.000 nút được 90,8 ± 4,9% trước 300 nút (120 ván); 60.000 nút được 82,5 ± 8,4% trước 10.000 nút (60 ván). Các số này đo trước khi có mạng.
- Bản có mạng gặp bản chỉ tính giá quân, 0,1 giây mỗi nước, 200 ván: thắng 144, hòa 6, thua 50. Gặp một engine cờ úp ngoài chạy bằng cách chấm viết tay: thắng 124, hòa 6, thua 70; bản cũ thắng 78, hòa 6, thua 116. Bản có cách tìm mới gặp bản có mạng ấy 400 ván: thắng 223, hòa 15, thua 162; gặp engine ngoài 200 ván: thắng 136, hòa 2, thua 62. Chưa đo với người chơi.
- `cino-co-up match <A> <B> <nút hoặc 100ms> <số cặp> <đợt>` cho hai bộ số đấu nhau. Mỗi cặp đánh hai ván đổi màu với cùng thứ tự bốc quân. Một bên có thể là engine ngoài nói UCI, `outside=<tệp>`; nó chỉ được báo những gì ghế của nó được biết.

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
- `limits.threads` là số luồng cùng tìm, nhiều nhất bằng số nhân. Một luồng thì cùng đầu vào luôn cho cùng kết quả khi giới hạn bằng số nút. Từ hai luồng trở lên thì không. Các luồng dùng chung bảng chuyển vị, mỗi luồng giữ lịch sử nước đi riêng (thêm khoảng 4 MiB), và nước đi luôn là của luồng chính. Nơi không mở được luồng, như trình duyệt, thì chạy một luồng.
- Hết ngân sách trước khi xong vòng đầu thì trả nước tốt nhất trong số đã thử, `depth` 0 và `pv` rỗng. Mức Dễ gặp việc này ở khoảng 6% thế cờ.
- Ván đã kết thúc thì `move` là null, `reason` là lý do.

## Mức chơi

Ván mới có năm mức. Bốn mức đầu dùng cùng một engine đầy đủ và cùng một cách thích nghi với sức người chơi, chỉ khác phần điểm mà người chơi được. Thích nghi còn đổi cả phần đó theo trình độ. Kỳ Tiên không chỉnh sức theo ai, luôn dùng hết sức.

| Mức | Người chơi được chừng | Ghi chú |
|---|---:|---|
| `easy` | 72% số điểm | Nhường nhiều |
| `medium` | 60% | Máy dưới sức người chơi một chút |
| `hard` | 48% | Ngang tay |
| `auto` | 68% khi mới chơi, xuống 54% khi đã giỏi | Theo điểm luyện tập |
| `master` | không giữ tỉ lệ | 5 giây mỗi nước, nhiều luồng trên Windows |

Một ván thắng là 100%, hòa là 50%.

### Điểm luyện tập

- `gentle::Rating` là điểm của người chơi trước máy, `gentle::Strength` là sức của máy, cùng một thang. Hơn 400 điểm là chừng 10 thắng 1 thua. Thang này đo bằng ván tự đấu giữa các nấc sức trên máy phát triển. Nó không phải Elo thi đấu, và chưa đối chiếu với người thật.
- Host tính lại điểm từ các ván cờ thường đã xong với máy trong tệp ván. Không gửi đi đâu, không giữ tổng riêng. Cờ chấp, cờ thế, lượt giải thế và ván dưới 10 lượt không tính. Cờ úp có điểm riêng, tính từ các ván cờ úp với máy.
- Điểm cộng trừ theo sức mà máy thật sự dùng trong ván đó, nên thắng máy đang nương tay thì được ít hơn thắng máy mạnh.
- Sức chốt lúc tạo ván và ghi cùng ván. Mở lại thì vẫn đúng sức cũ, giữa ván không đổi.
- Người mới bắt đầu ở 800 điểm. Vài ván đầu đổi nhiều để mau tìm đúng sức, về sau đổi chậm, trừ khi thắng hay thua liền nhiều ván hơn hẳn mức bình thường.
- Ván tạo trước khi có cách này không ghi sức, nên máy vẫn đánh đúng ngân sách cũ trong `Level::limits`. Gợi ý, giải thế và độ khó của kho thế cũng vẫn dùng các số đó.

### Máy nương tay thế nào

`gentle::Manner` nói cách đánh ở một mức sức. Máy vẫn là engine đầy đủ, chỉ nghĩ ít hơn và thỉnh thoảng lơ là như người: có nước chỉ nhìn một tới vài lượt rồi đi, ở mức cho người mới thì có khi đi theo ý thích. Nước lơ là được kiểm lại, và không dùng nếu mất quá mức cho phép hay khi đã thấy chiếu hết. Nhờ vậy máy để lại cơ hội tìm ra được, chứ không cho không quân hay tự dâng ván thắng. Cùng ván, cùng lượt thì vẫn ra cùng nước.

Thử bằng người chơi giả, mỗi người 8 lần, mỗi lần 40 ván liền và máy chưa biết gì về họ. Số là phần trăm điểm người chơi được từ ván 21 trở đi:

| Người chơi giả | Điểm cuối | Dễ | Vừa | Khó | Thích nghi |
|---|---:|---:|---:|---:|---:|
| Mới biết đi quân, nấc 2 | 540 | 72 | 58 | 47 | 68 |
| 60% số nước nhìn 1–3 lượt, còn lại 100 nút | 900 | 74 | 58 | 47 | 66 |
| 30% nhìn vội, còn lại 300 nút | 960 | 70 | 60 | 47 | 66 |
| 20% nhìn vội, còn lại 3.000 nút | 1.200 | 75 | 59 | 50 | 67 |
| Engine gốc 20.000 nút, là mức Vừa cũ | 1.500 | 75 | 65 | 49 | 61 |
| Nấc 7 | 1.500 | 74 | 59 | 48 | 62 |
| Engine đầy đủ 3.000 nút | 2.180 | 75 | 58 | 51 | 57 |

Người yếu và trung bình gần đúng tỉ lệ ngay từ năm ván đầu. Người rất mạnh thì cần chừng 10 tới 20 ván. Đây là người chơi giả, chưa đo với người thật. Chạy lại bằng `dt-teach ladder` và `dt-teach climb`.

## Cách tìm

- Negamax alpha-beta tìm sâu dần. PVS, giảm độ sâu cho nước xếp cuối, bỏ nhánh có điểm tĩnh quá xa, tìm thêm khi bị chiếu.
- Có hai cách tìm, chọn bằng `Options`. `Options::FIRST` là cách của bản đầu tiên, đi cùng engine gốc: mức Dễ và Vừa của các ván cũ, chấm điểm, nhận xét nước đi và độ khó của kho thế đều đo bằng nó nên phải giữ nguyên. Bản đã học dùng cách mặc định, thêm: nhường thử một lượt, giảm độ sâu theo cả độ sâu lẫn thứ tự nước, bỏ nước yên tĩnh xếp cuối, bỏ nước bắt lỗ khi hết độ sâu, cửa sổ hẹp ở gốc, nhớ nước hay theo hai nước vừa đi, nghĩ hết ngân sách, và dùng lại kết quả của nước trước trong cùng ván.
- Cách mặc định còn có các con số trong `tune.rs`, `Options::FIRST` thì tắt hết. Đang bật: bỏ sớm nước mất quân theo cả chuỗi đổi quân, bù điểm tĩnh theo phần thường sai ở các thế giống nhau, nhớ nước bắt quân hay, giảm độ sâu theo log của độ sâu và thứ tự nước, và thưởng phạt lịch sử nước đi mạnh hơn. Số 0 là phần đang tắt, mới có mã để thử.
- Các con số đó được chỉnh cùng lúc qua 12.000 ván tự đấu. Bản này hơn bản trước 93,7 ± 20,0 Elo khi mỗi nước 0,1 giây, một luồng, 300 ván từ khai cuộc ngẫu nhiên, hai bên đổi màu.
- Dùng lại kết quả của nước trước nghĩa là nước đi còn tùy các nước engine đã nghĩ trong ván đó. Cùng ván, cùng thứ tự hỏi thì vẫn ra cùng nước.
- Hết độ sâu thì xét tiếp các nước bắt quân, tối đa 12 lượt. Bị chiếu thì thử mọi nước đỡ.
- Bảng chuyển vị cỡ cố định. Với `Options::FIRST`, điểm dựa trên lặp thế hoặc đếm lượt không được ghi vào bảng. Cách mặc định vẫn ghi khi điểm không phải chính điểm hòa hay thua vì lặp, vì nếu không thì một thế lặp ở rất sâu làm mọi nút phía trên mất điểm đã tính. Khóa gồm cả các thế đã lặp, và số lượt không bắt quân khi gần giới hạn hòa.
- Đánh giá gốc là vật chất cộng vị trí. `EVAL_VERSION` tăng khi đổi số. Bản đã học cộng thêm một mạng NNUE, xem mục "Tự nâng cấp".
- Kết quả ván hỏi thẳng `Position::outcome_under`. Trong nhánh tìm, thế quay lại lần đầu đã được coi là lặp mãi: hòa, hoặc bên chiếu dai chịu thiệt nếu là luật thi đấu.

Giới hạn đã biết:

- Đuổi dai chỉ được xét khi luật thật sự xử, nên máy có thể đuổi vài vòng rồi mới đổi nước. Điều chín hiệp tấn công chỉ xét ở nước sắp đi và nước đáp, vì phân xử tốn cỡ một mili giây.
- Một lần phân xử CXA có thể mất tới 0,13 giây, và lệnh hủy phải chờ xong lần đó. Chỉ xảy ra khi thế đã lặp nhiều.
- Chưa có bảng tàn cuộc.

### Gài bẫy và khai cuộc

Chỉ khi `EngineJob::cunning` bật. Host bật cho ghế máy của ván thường. Gợi ý, chấm điểm, phân tích và Giải thế không bao giờ bật, vì ở đó cần nước đúng nhất. Máy đang nương tay thường nhìn không đủ sâu để gài, nên bẫy chủ yếu có ở Kỳ Tiên và khi gặp người mạnh.

- **Adaptive Thinking Engine** (`src/weave.rs`): cách tìm chính, với mạng làm nền, tìm nước hay nhất trước. Sau đó gài, nhịp độ, điểm yếu, luật, đòn kết liễu, nhẫn và một lần xem lại bằng engine gốc cùng chấm các nước không kém quá phần được phép, rồi bỏ phiếu.
  - Mỗi kỹ năng chấm riêng. Chỗ yếu của đối phương ghi vào một bảng chung, có hai kỹ năng thấy theo hai cách thì mới dùng.
  - Đổi nước cần ít nhất hai phiếu thuận và không ai phủ quyết, rồi phải qua một lần tìm sâu hơn. Không đủ thì đi nước của cách tìm chính.
  - Lá phiếu nặng nhẹ theo vòng ngũ hành: Mộc ra quân, Hỏa tấn công và gài, Thổ giữ chắc, Kim dứt điểm, Thủy đọc đối thủ. Hành đang dẫn nặng nhất, sinh thì chuyền tay, khắc thì ghìm bớt chứ không gạt bỏ.
  - Được liều tới đâu là theo những gì đối phương đã đi trong ván này. Họ đánh chắc thì engine cũng đánh chắc.
- **Gài khi tính nước** (`src/trap.rs`): tìm nước mà câu trả lời của người chỉ nhìn một tới sáu lượt làm mình hơn hẳn.
- **Dắt từ khai cuộc** (`src/plan.rs`, `models/plan.bin`): kho nước đầu ván do chính engine dựng, lý lịch ở `models/plan.json`. Không chép sách hay kho ván nào. Mỗi thế có thể có nhiều nước, máy bốc theo mã ván nên các ván không mở giống nhau.
- Những gì engine để ý về đối phương chỉ nằm trong bộ nhớ của ván đang đánh, không lưu lại.

## Tự nâng cấp

Engine tự đấu, học từ các ván đó, rồi chỉ thay bộ đánh giá khi bản mới thắng bản cũ rõ ràng. Chạy bằng CPU trên máy người chơi, không mạng, không tải lên hay tải về gì. Theo yêu cầu của Cino, việc này luôn chạy khi mở ứng dụng, và học từ mọi ván đã xong, bất kể hai bên là ai.

```rust
// dt_host. Giữ giá trị này suốt đời ứng dụng, bỏ đi là dừng.
let upgrade = AutoUpgrade::start(&host, &dir, |event| { /* UpgradeEvent, có thể bỏ qua */ })?;
```

- Học từ ván thật: `Host::played` đưa 2.000 ván gần nhất, gồm người với người, người với máy và lượt giải thế. Engine tự chấm từng thế rồi ghép với kết quả ván. Cứ năm ván tự đấu có một ván đi tiếp từ giữa một ván thật. Ván hết giờ chỉ lấy thế cờ, không lấy kết quả. Tệp học không mang tên người hay mã ván. Cờ úp chưa có, vì engine chưa chơi cờ úp.
- Dùng một luồng ở nền. Một đợt không hơn được bản cũ thì nghỉ 10 phút, rồi gấp đôi dần tới 6 giờ.
- Ứng dụng kèm sẵn một bản đã học (`models/bundled.net`, lý lịch ở `bundled.json`), xem mục "Bản kèm ứng dụng". Kho trống hay hỏng thì dùng bản này. Khi ứng dụng kèm bản mới, máy đã tự học từ bản kèm trước cũng chuyển sang bản mới rồi học tiếp từ đó, vì bản tự học chỉ được chứng minh là hơn bản kèm cũ.
- Mỗi đợt, bản đang dùng thử giải 16 thế trong `puzzles/book-open.txt`, là các thế sách mà engine của dự án chưa giải được. Chỉ thế có cây thắng đủ mọi nước đáp, kiểm lại bằng luật, mới tính là giải được. Thế đã giải, cả ở đợt này lẫn trong kho, thành dữ liệu học. Bản mạnh hơn thì thử lại từ đầu các thế còn mở.
- Mạng (`net.rs`, 1.024 nút ẩn mỗi bên, 4 bộ trọng số vào theo ô Tướng đứng, 8 lớp ra theo số quân còn lại, tệp 10,4 MB; vẫn đọc được tệp 512 nút của các bản trước) chỉ học phần chênh so với `eval.rs`. Mạng toàn số 0 chơi đúng như engine gốc. Tính bằng số nguyên, nên máy nào cũng ra cùng điểm.
- Học theo điểm tìm được của từng thế, không trộn kết quả ván. Học tiếp một bản có sẵn thì bước học bằng một phần mười khi học từ đầu, và thế trong các cây thắng chỉ bằng một phần hai mươi số thế của ván đấu: nhiều hơn thì bản mới đánh ván thường kém đi và không lần nào được nhận.
- Một đợt gồm 4.000 ván tự đấu, luyện, rồi kiểm định. Cứ năm ván có một ván bắt đầu từ thế trong sách (`puzzles/book.txt`) hoặc thế engine từng tự đấu ra (`puzzles/self-play.txt`): engine chỉ nhận thế cờ, không có lời giải, và tự tìm cách thắng.
- Dữ liệu của 16.000 ván gần nhất được giữ cho các đợt sau. Mỗi ván làm lại được từ hạt giống của nó. Thế trùng bị bỏ. Sai số đo trên các ván để riêng.
- Kiểm định: tìm ra chiếu hết không ít hơn bản cũ trong `puzzles/tactics.txt`, rồi đấu 200 cặp ván đổi màu từ khai cuộc chưa từng dùng để học, 20.000 nút mỗi nước. Chỉ thay khi cận dưới của khoảng tin cậy 95%, lấy mẫu lại 10.000 lần theo cặp, lớn hơn 50%.
- Dừng hay mất điện lúc nào cũng được: chạy lại thì tiếp từ chỗ dở, và bản đang dùng luôn nguyên vẹn. Tệp mạng hỏng thì tự lấy bản trước, rồi tới bản kèm ứng dụng. Quay về bản trước bằng tay: `ModelStore::roll_back`.
- Ván đang mở giữ bản của nó. Bản mới chỉ dùng cho ván mở sau đó. Phân tích ván và chấm điểm luôn dùng engine gốc, để điểm các lần so được với nhau.
- Tỉ lệ thắng chỉ so hai bản với nhau ở cùng số nút, không phải Elo.

### Bản kèm ứng dụng

Bản này học từ thầy ngoài rồi tự học thêm nhiều đợt, đều trên máy phát triển, không phải trên máy người chơi. Ứng dụng không chứa và không gọi engine ngoài nào.

Mạng học mọi kho cùng lúc (`net-34a1d368dc21845b`):

- Học lại chừng 211 triệu thế xáo chung, thay vì hết kho này mới tới kho kia. Có thêm ván tự đấu theo luật thi đấu và ván engine này đánh với thầy.
- Kiểm định với bản kèm ứng dụng trước (`net-0aa2c39a6101bf0f`), cùng cách tìm, 400 cặp ván, 20.000 nút. Luật thi đấu: thắng 301, hòa 323, thua 176, được 57,8%, cận dưới 55,5%.
  Luật thường: thắng 120, hòa 551, thua 129. Ở 0,1 giây mỗi nước, luật thường, 400 ván: thắng 52, hòa 305, thua 43. Tức mạnh hơn ở luật thi đấu, ngang ở luật thường.
- Từng bước, dữ liệu và mã SHA-256 ở [`tools/teach/NGUON.md`](../../tools/teach/NGUON.md).

Mạng rộng học ván của chính nó, kèm ứng dụng từ PR 65 (`net-0aa2c39a6101bf0f`):

- Học thêm 8 triệu thế từ ván hai ghế cùng sửa, 9 triệu thế ván thường và 65 triệu thế giữa đường tính, đều do mạng trước của chính engine đánh ra. Kho khai cuộc dựng lại theo mạng này.
- Kiểm định với bản kèm ứng dụng trước (`net-45ac34ad7fac2190`), cùng cách tìm, 400 cặp ván, 20.000 nút: thắng 180, hòa 521, thua 99, được 55,1%, cận dưới 53,3%. Ở 0,1 giây mỗi nước, 400 ván: thắng 76, hòa 267, thua 57.
- Từng bước, dữ liệu và mã SHA-256 ở [`tools/teach/NGUON.md`](../../tools/teach/NGUON.md).

Mạng rộng gấp đôi, kèm ứng dụng từ PR 61 (`net-45ac34ad7fac2190`):

- 1.024 nút ẩn mỗi bên thay vì 512. Học trước cách nhìn một thoáng của mạng thầy trên 55 triệu thế nằm giữa đường tính, lúc hai bên đang giằng co, rồi học tiếp mọi kho cũ, mỗi thế một lần.
- Kiểm định với bản kèm ứng dụng trước (`net-c229108204890df1`), cùng cách tìm, 400 cặp ván, 20.000 nút: thắng 239, hòa 464, thua 97, được 58,9%, cận dưới 56,9%. Ở 0,1 giây mỗi nước, đấu với bản trong ứng dụng, 400 ván: thắng 74, hòa 284, thua 42.
- Mỗi giây xét ít hơn chừng 10 tới 16% số nút, đã tính cả phần tăng tốc cùng đợt: nhớ điểm mạng của thế vừa gặp, Tướng đi thì chỉ tính lại một góc nhìn.

Đợt hai ghế cùng sửa, kèm ứng dụng từ PR 60 (`net-c229108204890df1`):

- Đánh hết ván rồi bên thua lùi về chỗ cuối cùng còn giữ được và đi lại, tới lượt bên kia thua thì bên kia sửa. Mạng học kết quả sau khi đã sửa. Học cùng với ván thường và mọi dữ liệu cũ, mỗi thế một lần.
- Kiểm định với bản kèm ứng dụng trước (`net-0ca8e04b17d52f8e`), cùng cách tìm, 600 cặp ván, 20.000 nút: thắng 306, hòa 710, thua 184, được 55,1%, cận dưới 53,5%. Ở 0,1 giây mỗi nước, 400 ván: thắng 60, hòa 299, thua 41.
- Từng bước, dữ liệu và mã SHA-256 ở [`tools/teach/NGUON.md`](../../tools/teach/NGUON.md).

Đợt suy ngược, kèm ứng dụng từ PR 54 (`net-0ca8e04b17d52f8e`):

- Thêm bốn bộ trọng số vào theo ô Tướng của mỗi bên đứng.
- Học từ tàn cuộc trở lui, rồi từ ghế của bên thua: tìm thế cuối cùng còn giữ được trong các ván thua, đánh lại từ đó với cả nước sai lẫn nước giữ được. Mọi dữ liệu cũ vẫn được giữ, để mạng không quên.
- Kiểm định với bản kèm ứng dụng trước (`net-0db257f4c20e6cae`), cùng cách tìm, 1.000 cặp ván, 20.000 nút: thắng 474, hòa 1.174, thua 352, được 53,0%, cận dưới 51,8%.
- Từng bước, dữ liệu và mã SHA-256 ở [`tools/teach/NGUON.md`](../../tools/teach/NGUON.md).

Đợt tự học, không có engine ngoài:

- Engine tự đấu 20 phút trên 4 nhân, 800 nút mỗi nước, được 5,5 triệu thế. Mỗi thế lấy điểm engine tìm được và kết quả ván.
- Học tiếp từ bản có thầy (`net-87026d7258111258`) 4 vòng, bước 0,0001. Mục tiêu gồm 80% điểm và 20% kết quả ván.
- Kiểm định với chính bản đó, cùng cách tìm, 400 cặp ván, 20.000 nút: thắng 195, hòa 485, thua 120, được 54,7%, cận dưới 52,9%. Ở 0,1 giây mỗi nước, 400 ván: +23,5 ± 17,4 Elo.
- Lặp lại đợt nữa từ bản mới thì không mạnh thêm: +1,3 ± 15,8 Elo sau 800 ván.

Bản có thầy trước đó:

- Học 22,8 triệu thế. Fairy-Stockfish tự đấu từ các khai cuộc ngẫu nhiên và tự chấm điểm từng thế, 100 tới 500 nút mỗi nước. Chỉ học điểm, không học kết quả ván.
- Mạng của thầy là `xiangqi-c07e94a5c7cb.nnue`, sha256 `c07e94a5c7cbeae443ed79a8fa412875d833a7f8e04333815e39729c59d52e11`. Tệp trên máy luyện đã đối chiếu, đúng mã này.
  - Nhóm Pikafish luyện mạng này cho Fairy-Stockfish. Nó vào kho [`Fairy-Stockfish-NNUE`](https://github.com/fairy-stockfish/Fairy-Stockfish-NNUE) ở commit `5fbbb9e15fd882cec18a2a5c3d4bfa25dc07169b` ngày 2025-11-05, với ghi chú là mạng do Pikafish luyện.
  - README của kho [`Networks`](https://github.com/official-pikafish/Networks/blob/a238f8da2df269c28fec0e2bd2ca0ffd241f83fe/README.md) (commit `a238f8da2df269c28fec0e2bd2ca0ffd241f83fe`) ghi các mạng họ luyện cho cờ tướng của Fairy-Stockfish là CC0, và điều khoản cấm dùng thương mại của mạng Pikafish không áp cho chúng dù cùng nguồn dữ liệu. Câu này không giới hạn theo năm.
  - Quyền với một mạng học từ điểm của thầy vẫn cần được xác nhận pháp lý trước khi phát hành thương mại.
- Mã của Fairy-Stockfish và Pikafish theo GPLv3. Dự án không chép mã, chỉ dùng các kỹ thuật tìm nước đã công bố rộng rãi.
- Pikafish chỉ làm đối thủ để đo sức. Giấy phép mạng của Pikafish cấm dùng thương mại, kể cả mạng luyện tiếp từ nó, nên không có điểm nào của Pikafish trong dữ liệu học.
- Kiểm định với bản kèm ứng dụng trước nữa (`net-de93dac08eb959fa`, tìm theo cách cũ), 200 cặp ván, 20.000 nút: thắng 395, hòa 4, thua 1.
- Đấu Pikafish (bản dựng từ mã nguồn, một luồng), 0,1 giây mỗi nước, 50 ván: thắng 1, hòa 30, thua 19.

Cách luyện lại hay luyện tiếp bản này ở [`tools/teach`](../../tools/teach/README.md).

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

Bộ thế ở `fixtures/positions.json`. Kết quả gốc ở [`bench/`](bench/). Các số dưới đây đo engine gốc, trước khi mức Khó đổi sang bản đã học.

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
