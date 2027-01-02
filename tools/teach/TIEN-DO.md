# Nhật ký luyện engine

Ghi sau mỗi chặng. Elo là tự đấu, kèm sai số 95%. "Đối chứng" là một engine ngoài chỉ dùng để đo.

## Mốc trước khi bắt đầu (2026-12-28)

Đấu engine đối chứng, 0,1 giây mỗi nước, một luồng, 400 ván (đợt 52 tới 55 của `duel`):
thắng 2, hòa 231, thua 167, được 29,4%. Máy 4 nhân Xeon 2,3 GHz.

## Chặng 1: cắt tỉa theo đổi quân, bù điểm tĩnh, bảng giảm độ sâu mới

Mọi con số nằm ở `crates/engine/src/tune.rs`, số 0 là tắt. `Tune::OFF` cho đúng cách tìm cũ, và
`Options::FIRST` dùng bộ đó, nên hai mức Dễ, Vừa không đổi.

Gói đầu tiên so với bản cũ, 8.000 nút mỗi nước, 600 ván (đợt 1): **+62,6 ± 17,8 Elo**.
Gồm: `swaps`, `swap_take`, `swap_quiet`, ba số `fix_*`, `table_score`, `table_deep`, `taken`, các số `late_*`.

Riêng lẻ trên bản cũ, mỗi thứ 600 ván: `swaps=1` -5,8 ± 16,7; thêm `swap_take=100` +7,5 ± 17,3.

Không còn xóa bảng `follow` (3,6 MB) ở mỗi lần tìm: nhanh hơn khoảng 20% khi mỗi nước 12.000 nút.

Cùng gói đó, 0,1 giây mỗi nước, 400 ván (đợt 3): **+31,4 ± 18,5 Elo**. Lợi ích ở số nút thấp co
lại khoảng một nửa khi có thời gian thật, nên từ đây mọi thứ nhận vào phải đo lại ở 0,1 giây.

## Cách đo với engine đối chứng

Phần lớn ván hòa ở luật thường là nhờ chiếu mãi lúc đang thua. Engine đối chứng chơi theo luật thi
đấu nên không tránh việc đó. Vì vậy `duel` có thêm `100ms@wxf` (cấm chiếu mãi cho cả hai bên), và mỗi
lần đo báo cả hai số. Gói đầu, đợt 52, 100 ván: luật thường 26,5% (1-51-48), luật thi đấu 3,5%
(0-7-93). `duel` nhận thêm tệp ghi ván ở cuối để xem lại từng nước.

Fairy-Stockfish dựng không nhúng mạng thì lặng lẽ dùng cách chấm cũ rất yếu. `uci.rs` giờ tự chỉ
đường tới `xiangqi-*.nnue` cạnh tệp chạy và báo lỗi khi thiếu.

## Chặng 2: mạng nhiều lớp và bài kiểm tra từng nước

Mạng nhiều lớp (512, 16, 32), 8.000 nút mỗi nước, 400 ván mỗi trận: +28,7 ± 25,3 Elo so với bản
trong ứng dụng, nhưng -10,4 ± 23,6 so với gói đầu, và chậm hơn 40%. **Bỏ.** Đầu vào theo ô Tướng gần
như không giảm sai số (0,006355 so với 0,006400 sau một vòng), cũng bỏ.

Trên gói đầu, `single=6` -1,7 ± 19,7 (400 ván) và `pass_*` +0,6 ± 17,2 (600 ván): để tắt.

`dt-teach exam` chấm từng nước bằng một engine ngoài nhìn sâu, trên cùng 2.000 thế. Mức mất trung
bình của engine này và của Fairy-Stockfish khi cả hai có cùng số nút (càng nhỏ càng tốt):

| Nút mỗi nước | Engine này | Fairy-Stockfish | Chênh |
|---:|---:|---:|---:|
| 1.000 | 4,18% | 3,74% | 0,43 ± 0,33 |
| 3.000 | 3,60% | 2,66% | 0,93 ± 0,27 |
| 30.000 | 2,17% | 1,31% | 0,86 ± 0,17 |

Vậy chỗ yếu chính là cách tìm nước, vì ở rất ít nút thì hai bên gần nhau. 5% số thế chiếm 36% mức
mất. Bật tắt từng phần ở 3.000 nút chưa thấy phần nào có lợi rõ; `prune_main=1` hại rõ.

`uci.rs` trước đây lấy cả điểm mới là cận trên hoặc cận dưới khi engine ngoài hết nút giữa chừng. Đã
sửa. Bộ 22,8 triệu thế được chấm qua đường cũ nên có thể lẫn điểm như vậy; chưa đo là bao nhiêu.

Năm số mới trong `tune.rs`, đều đang tắt và chưa đo bằng ván: `hint_low`, `praise_known`,
`late_first`, `late_hopeless`, `evade`.

## Chặng 3: nhớ điểm của nhánh có thế lặp, rồi chỉnh 32 số cùng lúc

`trust=1`: ghi điểm vào bảng cả khi nhánh có thế lặp. Trước đây một thế lặp ở rất sâu làm mọi nút
phía trên mất quyền dùng lại điểm. 10.000 nút, 596 ván: **+22,2 ± 15,4 Elo**.

`check_extension=0`, 532 ván: -17,6 ± 19,2, bỏ.

SPSA 6.000 bước (12.000 ván, 8.000 nút) từ bộ số có mọi ý mới ở mức nhẹ. So với `trust=1`, 8.000 nút,
264 ván: +45,0 ± 29,2. So với gói đầu ở **0,1 giây mỗi nước, 400 ván: +65,0 ± 18,7 Elo**. Đã nhận.

Đo gói hai, 0,1 giây mỗi nước: so với bản trong ứng dụng (`main` a177ce2), 300 ván, **+93,7 ± 20,0
Elo**. Với engine đối chứng, đợt 60, 100 ván mỗi luật: luật thường 32,5% (0-65-35), luật thi đấu 5,5%
(0-11-89). Test của `dt-rules`, `dt-engine`, `dt-protocol`, clippy và `contracts/check.mjs` đều qua.

Điểm chấm dở trong dữ liệu cũ: 53% số thế có dòng cuối là cận, nhưng chỉ lệch 0,019 phần thắng (căn
trung bình bình phương), nhỏ so với sai số của mạng. Không cần tạo lại dữ liệu.

Khi cho chính engine này nhìn sâu làm giám khảo, ở 3.000 nút nó vẫn mất 3,31%, nên chỗ yếu là cách
tìm chứ không chỉ do hai bên đánh giá khác nhau.

## Chặng 4: tự học, thử nước đã nhớ trước, sửa lỗi tràn số

**Tự học không cần engine ngoài** (`dt-teach own` rồi `tune`). Tự đấu 800 nút mỗi nước, 20 phút, 5,5
triệu thế, học tiếp 4 vòng từ mạng kèm app. Đấu ở 8.000 nút:

| Cách học | Ván | Elo so với mạng cũ |
|---|---:|---:|
| bước 1e-4, 100% theo điểm | 154 | +56,9 ± 33,1 |
| bước 3e-5, 80% điểm và 20% kết quả ván | 600 | +14,5 ± 17,5 |
| **bước 1e-4, 80% điểm và 20% kết quả ván** (nhận) | 190 | +66,6 ± 35,1 |

Hai số lớn là ván dừng sớm nên cao hơn thật. Bản nhận ở 0,1 giây, 400 ván: **+23,5 ± 17,4**. Kiểm định
400 cặp ở 20.000 nút: 54,7%, cận dưới 52,9%. Lặp thêm một đợt: +1,3 ± 15,8 (800 ván). Học từ đầu trên
33,4 triệu thế trộn: +2,9 ± 18,8. Hai cái sau không nhận.

**Cách tìm**, 10.000 nút, 800 ván mỗi thứ: `hint_first=1` +12,2 ± 13,9 và nhanh hơn 21%, nhận;
`quiet_late=1` -1,3 ± 14,4, để tắt.

**Lỗi tràn số**: `dot` trong `net.rs` cộng 512 nút vào số 32 bit, trọng số lớn nhất mà tệp cho phép thì
tràn. Đã cộng theo 256 nút vào số 64 bit, có test. Mạng kèm app chưa từng chạm tới.

**Cách đo công bằng hơn**: `duel` cho hai bên bảng nhớ bằng nhau 32 MiB, đợi engine ngoài sẵn sàng, đếm
lý do hết ván. Bản PR 45 đo lại với bảng bằng nhau: luật thường 32,5%, luật thi đấu 7,0% (trước 5,5%).

**Gói ba (PR 47)** so với bản trong app (PR 45), 0,1 giây, 400 ván: **+55,2 ± 15,9 Elo**. Với đối chứng,
hai đợt 100 ván mỗi luật: luật thường 39,5% rồi 40,0%, luật thi đấu 8,0% rồi 7,0%, có 4 ván thắng đầu
tiên. Mức Khó bỏ trần 2 triệu nút, giữ trần 5 giây.

## Phân tích: vì sao thua đối chứng

110 ván thua của 200 ván (đợt 70). Mốc ngoặt là lúc đối chứng bắt đầu luôn thấy hơn 150 điểm.

| Nguyên nhân | Luật thi đấu (88) | Luật thường (22) |
|---|---:|---:|
| Thế xấu dần, quân còn cân | 45 | 9 |
| Một nước hỏng, quân còn cân | 22 | 6 |
| Mất quân, sau khi thế đã xấu | 13 | 3 |
| Mất quân do một nước | 8 | 4 |

70 trên 110 ván ngoặt khi còn 9 tới 12 quân mạnh, thường quanh nửa nước thứ 20 tới 30.

Cho giờ lệch nhau, luật thi đấu: mình gấp 10 lần giờ (10 ms gặp 100 ms) được 23,0% (100 ván); gấp 8 lần
(100 ms gặp 800 ms) được 16,2% (40 ván). Nghĩ lâu hơn không tự nó lấp được khoảng cách.

Mức mất trung bình mỗi nước trên cùng 480 thế từ ván thật, luật thi đấu, đối chứng nhìn 300.000 nút chấm.
Chấm lại bằng Fairy-Stockfish cho cùng hình dạng, nên không phải do giám khảo thiên vị:

| Nút | Mình (sâu) | Fairy-Stockfish (sâu) | Đối chứng (sâu) |
|---:|---:|---:|---:|
| 1.000 | 2,37% (3,5) | 2,87% (4,6) | 2,47% (5,6) |
| 4.000 | 2,11% (5,5) | 1,87% (7,7) | 1,24% (8,8) |
| 16.000 | 1,71% (7,8) | 1,02% (10,7) | 0,67% (11,6) |
| 64.000 | 1,23% (10,3) | 0,85% (14,4) | 0,51% (15,4) |
| 256.000 | 1,05% | | |

Hai điều rút ra:

- **Tốn nút:** cùng độ sâu thì nước của mình tốt ngang Fairy-Stockfish, nhưng cần khoảng 4 lần số nút.
- **Chấm thế:** từ 256.000 lên 1 triệu nút mình không khá thêm. Điểm tĩnh của mình lệch 11,2% phần thắng so
  với thầy nhìn 100.000 nút, điểm tĩnh của thầy lệch 9,6%, của đối chứng 7,3% (994 thế).

Đếm nút của mình ở 64.000 nút: 39% ở bước xét bắt quân; nước đầu gây cắt 86%; nước xếp sau được giảm độ
sâu 39%, và chỉ 1,1% trong đó phải tìm lại. Nhưng 20 cách giảm và cắt mạnh tay hơn, thi trên 1.200 thế ở
16.000 nút, đều không khá hơn quá sai số (`late_base`, `late_slope`, `late_cut`, `late_first`,
`late_captures`, `prune_reduced`, `margin_depth`, `quiet_count`, `swap_quiet`, `no_hint`, `pass_depth`;
`razor=250` +0,13 ± 0,17 là khá nhất). Vặn riêng từng số ở quanh đây không còn lợi.

**Nhãn của thầy:** thế chấm ở 100 nút lệch 9,7% so với 100.000 nút, ở 1.000 nút 6,9%, 3.000 nút 5,4%,
10.000 nút 4,0%. Dữ liệu cũ chấm ở 60 tới 200 nút. `dt-teach relabel` chấm lại sâu hơn.

## Thước đo chung

Cino, 2026-12-30: "Ưu tiên cùng sức mạnh để chấm điểm và đấu với engine khác cùng thang đo". Từ đây số báo cáo lấy từ một cách đo duy nhất,
không đổi giữa các chặng. Số đo bằng cách khác, kể cả các bảng `duel` và `trial` trong tệp này, không so được với bảng dưới.

- Mọi engine chạy ở tiến trình riêng qua UCI, bản của mình là `cino-uci` dựng đúng như bản phát hành ở commit đã merge, không gài, không kho khai cuộc.
- Mỗi bên một nhân, 0,1 giây mỗi nước, bảng nhớ 64 MB, bốn bàn cùng lúc trên máy bốn nhân, máy không chạy việc khác.
- 50 khai cuộc trong `khai-cuoc-do.txt`, mỗi khai cuộc hai ván đổi màu, trọng tài của dự án xử, quá 300 lượt thì hòa.
- Đo cả luật thường lẫn luật thi đấu. Dòng thứ hai ở 1 giây mỗi nước khi máy rảnh.

```sh
$T measure 100ms 1 64 khai-cuoc-do.txt cino=<cino-uci> <loại>=<engine>      # và lại với 100ms@wxf
```

Lượt 1, 2026-12-30, thắng-hòa-thua nhìn từ bên đứng trước:

| Cặp | Luật thường | Luật thi đấu |
|---|---|---|
| PR 65 gặp Fairy-Stockfish | 14-76-10 | 2-30-68 |
| PR 65 gặp Fairy-Stockfish, lượt 2 | 6-81-13 | 7-27-66 |
| PR 62 gặp Fairy-Stockfish | 7-79-14 | 4-33-63 |
| PR 65 gặp engine đối chứng | 0-86-14 | 0-16-84 |
| PR 65 gặp engine đối chứng, lượt 2 | 0-72-28 | 0-14-86 |
| PR 62 gặp engine đối chứng | 0-72-28 | 0-15-85 |
| Kỳ Tiên (PR 66) gặp Fairy-Stockfish | 7-81-12 | 4-26-70 |
| Kỳ Tiên (PR 66) gặp engine đối chứng | 0-75-25 | 0-13-87 |
| Fairy-Stockfish gặp engine đối chứng | 1-27-72 | 2-30-68 |

Hai bên dùng 92 tới 99 ms mỗi nước ở mọi cặp. Ở luật thường 70 tới 78 ván hòa là do lặp thế. Hai engine kia không coi đuổi dai là hòa nên
bỏ lỡ lối hòa mà luật thường cho; vì vậy luật thi đấu nói đúng sức hơn. Chưa đo: PR 49, 54, 60 và dòng 1 giây.

Hàng Kỳ Tiên bật mọi kỹ năng (`cino-uci` với `Skills=5`), dùng 103 tới 110 ms mỗi nước. Các khai cuộc này đã rời thế gốc nên kho khai cuộc
không dùng tới. Trước hai engine này nó ngang bản không kỹ năng.

## Nhiều nhân và phần tăng tốc của PR 50 (2026-12-29, PR 49)

Các luồng dùng chung bảng chuyển vị không khóa. 0,1 giây mỗi nước, luật thường, so với một luồng: hai luồng
+73,1 ± 36,9 Elo (82 ván, dừng sớm), ba luồng **+88,7 ± 33,8 Elo** (120 ván).

Tăng tốc bằng AVX2, nạp trước hàng của bảng, `lto = "thin"` và một `codegen-unit`: 0,81 lên 0,97 triệu nút
mỗi giây trên cùng máy, nước đi và số nút giống hệt (48 ván ở 3.000 nút, mọi cặp đối xứng).

Các cách tìm của PR 50, mỗi cách thử riêng ở 60.000 nút:

| Cách | Ván | Elo | Quyết định |
|---|---:|---:|---|
| `mate_near`: cắt đường chiếu hết dài hơn đường đã có | 198 | -1,8 ± 9,1 | tắt: mọi cặp trừ 7 giống hệt nhau, nên hầu như không đổi gì |
| `pass_check=10`: tìm lại sau khi nhường lượt gây cắt | 300 | +6,9 ± 15,7 | tắt, đáng thử lại với nhiều ván hơn |
| Đổi chỗ thay vì dồn dãy khi xếp nước | 100 | -13,9 ± 37,3 | chưa rõ, đang đấu thêm; nhanh hơn 2% |
| Cách chia việc khác giữa ba luồng, kèm bỏ phiếu lấy nước, 0,1 giây | 50 | 0,0 ± 27,3 | chưa rõ, sẽ đấu thêm |

Mã của bốn cách này còn ở commit `9033013` của nhánh `cino/engine-threads`, bật bằng các số trong `tune.rs`.

Bản gộp so với bản trong ứng dụng ở 0,1 giây: một luồng **+24,4 ± 24,7 Elo** (200 ván), ba luồng
**+79,5 ± 33,5 Elo** (80 ván, dừng sớm).

## Sổ các ý tưởng

Cino, 2026-12-29: đừng bác một ý chỉ vì đọc thấy không hay, phải thử. Từ đây một ý chỉ được bỏ khi nằm ở bảng
đầu: đã đấu thật và yếu hơn hoặc không hơn với sai số đủ nhỏ. Sai số trên dữ liệu để riêng không đủ để bỏ, vì đã
nhiều lần không đi cùng sức chơi.

**Đã đấu, yếu hơn hoặc không hơn**

| Ý tưởng | Ván | Elo |
|---|---:|---|
| Mạng nhiều lớp luyện lâu, cùng số nút, mà chậm hơn 2,2 lần | 400 | -3 ± 23 |
| Gài kiểu cũ (`tools/teach/src/trap.rs` ở nhánh `cino/engine-trap`), kiểm quá nông | 80 | -25 điểm phần trăm |
| Chỉ dạy bằng thế ở lá của cây tìm, bỏ thế trong ván | 192 | -69,7 ± 40,3 |

**Đã đấu, chưa rõ**

| Ý tưởng | Ván | Elo | Còn phải làm |
|---|---:|---|---|
| Mạng biết trạng thái từng quân (6 trạng thái), 8.000 nút, học 10,2 triệu thế, sai số giảm 5,1% | 260 | -10,7 ± 31,0 | Học đủ dữ liệu rồi đấu lại |
| `pass_check=10`, 60.000 nút | 300 | +6,9 ± 15,7 | Thêm 1.000 ván |
| Đổi chỗ khi xếp nước, 60.000 nút | 100 | -13,9 ± 37,3 | Thêm 600 ván |
| Cách chia việc khác giữa ba luồng, 0,1 giây | 50 | 0,0 ± 27,3 | Thêm 150 ván, cần máy rảnh |
| Dạy tiếp mạng kèm engine bằng ván tự đấu cộng 4,9 triệu thế ở lá của cây tìm, 8.000 nút | 600 | +18,5 ± 18,3 | Chặng hai, rồi đo ở thời gian thật |

**Chưa đấu**

| Ý tưởng | Mới biết gì |
|---|---|
| Thêm lại thế đang ăn quân hay bị chiếu, chấm ở thế lặng cuối đường tính, cùng số thế | Chưa chạy |
| Giải thế sách bằng tìm theo số bằng chứng, tự viết từ cách đã công bố | Chưa chạy |
| Nhãn tự đấu 3.800 nút thay cho 800, cùng thời gian máy | Chưa chạy |

**Ý bản đầu yếu nhưng thêm khả năng mà engine chưa có** (Cino, 2026-12-29: "cái gì mình chưa có thì mang vào bổ sung cho
cái đang có"). Không bỏ hẳn ý nào ở đây; tìm chỗ nó đáng dùng rồi nuôi tiếp trên bản mới nhất.

| Ý | Khả năng nó thêm | Vì sao bản đầu yếu | Chỗ dùng tiếp |
|---|---|---|---|
| Mạng nhiều lớp | Chấm thế rối đúng hơn, sai số thấp hơn | Chậm 2,2 lần ở mọi nút | Chỉ hỏi ở gốc và vài lượt đầu, để chọn giữa các nước gần ngang nhau |
| Nhìn ra chiếu bí khi có thể chiếu dai, bản nháp của phần đọc Ziga | Thấy đòn thí bị cắt mất vì điểm tĩnh đang cao | Nhường lượt thử ở mọi nút, tốn thời gian | Bộ giải cờ thế; trong ván chỉ khi Tướng của bên sắp cắt bị hở |
| Chỉ dạy bằng thế ở lá của cây tìm | Chấm đúng những thế mà cách tìm thật sự hỏi | Quên thế trong ván | Đã trộn với ván tự đấu và hơn, xem bảng "chưa rõ" |
| Gài kiểu cũ | Biết câu trả lời nào trông hay mà thua | Kiểm quá nông, tốn gần hết thời gian | Đã viết lại trong engine, xem mục Binh pháp |
| Mạng biết quân nào bị đánh, được giữ | Thấy quân lơ lửng mà không cần tìm | Mới học 10 triệu thế | Học đủ dữ liệu; hoặc dùng làm điểm cộng khi chọn nước dọa |
| Tìm riêng cho nước chiếu (`checks`), xét đủ nước mất quân | Thấy đòn thí dài | Rộng cây, nông hơn | Đã dùng làm lối thứ hai của bộ giải, thêm 7 thế mà lối thường không giải được |

Kho thế gài làm sẵn: 0 trên 6.000 thế trong ván thật trùng 1.322 thế trong kho, 0,02% cách trong hai ô, nên không có
chỗ để dùng. Đây là phép đếm, không phải trận đấu.

## Binh pháp: gài, khai cuộc và độ liều (đang làm, nhánh `cino/engine-sets-traps`)

Cino, 2026-12-29: engine **phải** biết gài, dắt từ khai cuộc, không ngại thí hay đổi để ra hòa; thủ thì khó
thắng nhất, công thì khó đoán nhất. Số đo quyết định làm thế nào, không quyết định có làm hay không. Chỉ mức Khó
lúc ngồi đánh với người; gợi ý, chấm điểm, phân tích, Giải thế, Dễ và Vừa không đổi.

| Phần | Ở đâu | Số trong `Tune` |
|---|---|---|
| Gài khi tính nước: sau vòng chính, tìm nước mà câu trả lời của người nhìn 1 tới 6 lượt làm mình hơn thêm | `trap.rs` | `trap` (% thời gian), `trap_margin`, `trap_gain` |
| Biết địch: trong ván, đếm đối thủ đi giống người nhìn mấy lượt và mất bao nhiêu điểm mỗi nước | `trap.rs`, `Foe` | `trap_bold` |
| Tử địa: đang thua thì càng thua càng liều; chưa thua thì không được liều xuống dưới -120 | `trap.rs` | `trap_desperate` |
| Chê hòa để đánh tiếp tìm thắng | `search.rs`, `drawn` | `dislike_draw` |
| Dắt từ khai cuộc: cây lấy nước có kỳ vọng cao nhất khi đối thủ chỉ đi đúng một nửa số lần | `plan.rs`, `dt-teach plan` | |

Kho khai cuộc `models/plan.bin` dựng từ chính các lần tìm của engine, không chép sách hay kho ván nào:

```sh
dt-teach plan - 40000 1500 0.5 plan.bin   # nút mỗi thế, giây, phần đối thủ đi đúng, tệp ra
```

Đo bằng `dt-teach traps <bản gài> <bản thường> <đối thủ> <nút của mình> <nút của họ> <số khai cuộc> <đợt>`. Mỗi khai
cuộc đánh bốn ván: hai bản, mỗi bản cầm hai màu, cùng một đối thủ. Đối thủ `rush=25,-` là chính engine này, 25% số
nước chỉ nhìn một tới bốn lượt rồi đi luôn. Đây là người chơi giả, chưa đo với người thật.

### Bản đầy đủ và ba thước đo

Bản đầy đủ là `Options::default()` cộng `Tune::cunning()`, dùng cho Kỳ Tiên và làm nền cho mọi lần thử sau. Mỗi
bản đầy đủ được xét theo ba hàng: **sức** (thắng, hòa, thua ở thời gian thật), **độ quái** (đối thủ mắc bẫy, đổi hòa
thành thắng, thế khó giải được), **trải nghiệm** (người chơi các trình độ được đúng phần điểm của mức mình chọn).

| Hàng | Phép đo | Kết quả | Loại số |
|---|---|---|---|
| Sức | Bản đầy đủ và cùng engine tắt hết kỹ năng, cùng đánh một đối thủ 20% nước đi vội; 0,1 giây, đối thủ 0,25 giây; 120 ván mỗi bản | 86-33-1 và 88-32-0 | Người chơi giả |
| Độ quái | Như trên nhưng 20.000 nút, đối thủ 60.000 nút; 200 ván mỗi bản | 134-56-10 và 119-72-9, hơn 3,5 ± 4,9 điểm phần trăm; đối thủ lỗi 9,2% sau bẫy, 1,2% sau nước thường | Người chơi giả |
| Trải nghiệm | `climb`, bảy người chơi giả, 8 lần 40 ván | Dễ 70–75%, Vừa 58–65%, Khó 47–51%, Thích nghi 57–68% | Người chơi giả |

Ở 0,1 giây chỉ 4% số nước là bẫy, ở số nút cố định là 27%: gài cần thời gian. Kỳ Tiên nghĩ 5 giây nên giống cột
số nút hơn, nhưng chưa đo ở 5 giây.

### Bảng kỹ năng

Mỗi chặng nâng hàng yếu nhất. Số trong ngoặc là số ván hoặc số thế.

| Kỹ năng | Thước đo | Hiện giờ | Việc kế |
|---|---|---|---|
| Khai cuộc | Bỏ kho khỏi bản đầy đủ | Không có kho thì kém bản thường 3,2 ± 5,9; có kho thì hơn 3,5 ± 4,9 (200) | Kho rộng hơn, dựng bằng mạng mới |
| Trung cuộc nước 20–30 | Điểm mất từ nước 20 tới 30 trong ván thua đối chứng | 82 trên 110 ván thua là đuối dần ở đoạn này | Chỉnh số ở nhiều nút hơn; mạng theo ô Tướng |
| Gài | Lỗi của đối thủ sau bẫy | 9,2% so với 1,2% (200) | Cân bằng cái giá thật và tỉ lệ mắc trong ván (`trap_price`) |
| Biết địch | Như trên | Chưa đo riêng | Cùng phép thử `trap_price` |
| Nhịp độ | Bỏ `vary` khỏi bản đầy đủ | Đang đo | |
| Giữ thế không thua | Số ván thua của bản đầy đủ | 10 trên 200 | |
| Đổi hòa thành thắng | Bỏ `dislike_draw` | Đang đo; giữ bàn căng (`tension`) thì không giúp: 10 là +0,5 ± 6,6, 25 là −11 ± 9,4 (100) | |
| Thí quân, giải thế | Thế sách thấy thắng trong 300.000 nút | 245 trên 279, cách thường 234 | Nhân phụ canh nước thí (`mate_look`) |
| Tàn cuộc | Chưa có thước riêng | | Bộ thế tàn cuộc từ ván của mình |
| Luật thi đấu | Điểm trước đối chứng theo luật thi đấu | 8,0%, luật thường 39,5% | Dùng luật cấm chiếu dai, hết nước là thua làm vũ khí |

### Adaptive Thinking Engine (`weave.rs`)

Tên do Cino đặt, 2026-12-29. Mỗi kỹ năng là một luồng suy nghĩ trên nền mạng và cách tìm chính. Trước đó chúng nối
tiếp nhau, cái nào cũng tự đổi nước với phần liều của riêng nó. Chỗ hỏng lộ ra khi gặp đối thủ chắc tay ngang sức
(chính engine này, 20.000 nút, 200 ván mỗi bản, cùng các khai cuộc):

| Bản | Thắng-hòa-thua | So với tắt hết |
|---|---|---|
| Tắt hết | 66-119-15 | |
| Chỉ kho khai cuộc | 68-119-13 | +1,0 ± 5,0 điểm phần trăm |
| Chỉ gài | 38-135-27 | −11,0 ± 4,8 so với bản chỉ có kho |
| Đủ, nối tiếp nhau | 51-119-30 | **−7,5 ± 5,6** |

Vậy gài là chỗ gây thua: liều cả với người không sai. Cino: không bỏ kỹ năng nào, dạy nó lúc nào và bao nhiêu. Số
trong `weave`:

| `weave` | Cách quyết định |
|---|---|
| 0 | Nối tiếp như cũ |
| 1 | Mọi kỹ năng chấm cùng danh sách nước, cùng ngân sách, trừ cái giá thật của nước đó |
| 2 | Thêm bảng điểm yếu chung theo ô cờ, giữ qua nhiều nước, phai dần |
| 3 | Kiểm chéo rồi bỏ phiếu: chỗ yếu cần hai người thấy, đổi nước cần ít nhất hai phiếu thuận và không bị phủ quyết |
| 4 | Thêm người khuyên nhẫn: đưa quân đứng bí nhất ra chỗ thoáng khi chưa có đòn |
| 5 | Lá phiếu nặng nhẹ theo ngũ hành (Mộc ra quân, Hỏa tấn công, Thổ giữ chắc, Kim dứt điểm, Thủy đọc đối thủ): có hành dẫn, sinh thì đỡ, khắc thì ghìm; chưa đấu |

Chấm 600 thế ở 300.000 nút, phần thắng hơn bản tắt hết khi đối thủ đi vội 0, 20, 50, 100% số nước: nối tiếp
−0,03 / +0,03 / +0,12 / +0,27; `weave=1` với `trap=25` −0,05 / +0,09 / +0,29 / +0,62 (±0,10 tới 0,29). Gài cần đủ thời gian.

Bảng nhóm quân (`shapes.rs`, học từ ván của mình) đoán kết quả ván chưa học đúng hơn 16%, nhưng nhân thẳng vào điểm thì
yếu hơn: −27,9 ± 22,0 rồi −18,5 ± 14,8 Elo (300 ván mỗi bản). Để tắt, sẽ thử làm một lá phiếu.

Đọc đối thủ: đầu ván coi là người chắc tay; nước gần đây nặng hơn; sai chỗ rẻ mà né được bẫy thì nghi là giả yếu.
Đo với ba đối thủ: chắc tay (`rush=0`), hay vội (`rush=20`), giả yếu (`heo=40`: bốn mươi lượt đầu vội, rồi đánh
hết sức).

**Cẩn thận khi đo:** ván bắt đầu từ thế gốc mà đối thủ không đi vội thì nhiều ván trùng hệt nhau. Lần đo đầu ra
32 so với 68 ván thắng chỉ từ bốn, năm ván lặp lại; đã sửa trong `careless`. Đặt biến môi trường `VAN` để in từng ván.
Các lần nhìn nông của đối thủ giả định không tính vào số nút, nên kết quả ở số nút cố định phải đo lại ở cùng thời gian.

### Luyện suy ngược

Cino, 2026-12-29: trung cuộc mạnh nhờ tàn cuộc suy ngược và khai cuộc suy xuôi; và phải ngồi ở ghế người thua mới biết
vì sao thua (âm dương). Công cụ trong `dt-teach`:

| Lệnh | Việc |
|---|---|
| `CHANG=0-3 dt-teach own …` | Tự đấu bắt đầu từ thế còn từng ấy quân mạnh (Xe, Pháo, Mã cả hai bên) |
| `THE=tệp dt-teach own …` | Tự đấu từ các thế trong tệp, mỗi lần nghĩ lâu một khác |
| `THE=tệp dt-teach trial …` | Đấu hai bản từ các thế đó, hai bên đổi màu |
| `dt-teach tune … suy0.9@lui …` | Điểm của mỗi thế trộn với điều xảy ra sau đó trong ván, chỉ với tệp có `lui` trong đường dẫn |
| `dt-teach turns …` | Từ ván thua, tìm thế cuối còn giữ được, nước giữ được và nước nhìn tự nhiên (1.000 nút) mà thua |

Kết quả, so với n4, 4.000 nút mỗi nước:

| Bản | Tàn cuộc (0–3 quân mạnh) | Trung tàn (4–7) | Trung cuộc (8–12) | Từ khai cuộc, 8.000 nút |
|---|---|---|---|---|
| Suy ngược 0,9 trên mọi ván cũ | | | | −12,2 ± 21,0 (400) |
| Chỉ học tàn cuộc mới, không giữ dữ liệu cũ | 7-179-14 | 18-155-27 | 40-102-58 | −123 ± 57 (50) |
| Dữ liệu cũ + 1,5 triệu thế tàn cuộc, suy ngược 0,97 | 17-269-14 | 36-233-31 | 57-174-69 | +1,2 ± 24,2 (300) |
| Như trên, học theo điểm | 14-279-7 | 32-233-35 | 58-170-72 | +1,2 ± 22,2 (300) |
| Như trên, suy ngược 0,8 | 16-274-10 | 36-230-34 | 65-170-65 | +5,8 ± 22,8 (300) |

Bài học: **luôn giữ đủ dữ liệu cũ khi thêm chặng mới**, nếu không mạng quên và thua đậm. Thêm tàn cuộc thì đánh tàn cuộc
khá lên (47-822-31 gộp ba bản); trung cuộc chưa đổi.

**Thước đo nhanh nhất:** `dt-teach deep data/m3000b.txt 60000 mạng…` cho biết điểm tĩnh lệch bao nhiêu so với thầy nhìn
sâu, trên 3.000 thế trung cuộc của mình, trong vài giây: bản trong ứng dụng 8,89%, n2 8,81%, n4 8,44%, thêm tàn cuộc
8,36%, k4 8,39%.

**Trung cuộc không thiếu cách tìm nước, mà thiếu cách chấm thế:** 16 cách đổi số tìm nước trên 3.000 thế trung cuộc ở
16.000 nút, gồm cả các bó nhiều thay đổi cùng lúc, đều trong sai số.

**Ngồi vào ghế bên thua.** `dt-teach turns` tìm ra 6.550 chỗ ngoặt khác nhau, 73% ở trung cuộc, thành 305.197 bài học. Đánh lại
từng chỗ nhiều lần, cả với nước sai lẫn nước giữ được, được 5.847.696 thế. Mạng `ghe-ghe` (`net-0ca8e04b17d52f8e`) học thêm hai
phần đó từ k4, giữ đủ dữ liệu cũ:

| Đấu với | Bắt đầu từ | Thắng-hòa-thua | |
|---|---|---|---|
| k4 | Trung cuộc | 139-335-126 | +7,5 ± 17,1 Elo |
| k4 | Khai cuộc | 140-325-135 | +2,9 ± 17,3 |

Đấu với mạng trong ứng dụng (`net-0db257f4c20e6cae`), 20.000 nút, 2.000 ván: **474-1.174-352, +21,2 ± 8,6 Elo**. Kèm ứng dụng từ PR 54.

Ở 0,1 giây, 400 ván: 73-282-45, +24,4 ± 15,9. Với engine đối chứng, đợt 81, 0,1 giây, 100 ván mỗi luật: luật thường 2-67-31 (35,5%), luật thi
đấu 1-11-88 (6,5%), tức chưa khác bản trước (39,5% và 8,0%, sai số chừng 6 điểm).

Bài `deep` trên `m3000b`: k4 8,39%, chỉ thêm tàn cuộc 8,31%, thêm cả ghế bên thua 8,26%. Thầy tự chấm tĩnh thì lệch 8,13%, nên ở
thế yên tĩnh mạng đã gần bằng thầy. Nước đi ở 16.000 nút vẫn kém thầy 0,6 điểm phần trăm (thầy mất 1,75%, mình 2,31%), và mỗi
nước thầy nhìn sâu 10,2 lượt, mình 7,7. Chỗ kém nhiều khả năng nằm ở cách tìm.

Lý do ở các chỗ ngoặt: đi nhầm quân 28,3%, đúng quân sai ô 11,5%, đẩy Tốt chậm nhịp 11,1%, ham tiến 9,3%, lo giữ Tướng khi phải đi
việc khác 9,2%, bỏ lỡ nước bắt 9,1%, quên củng cố quanh Tướng 8,5%, lùi khi phải tiến 7,4%, tham bắt 5,5%.

Đã đo mà chưa khá hơn, có thể dùng lại khi mạng hay cách tìm đổi: chia lớp ra theo số Xe (8,25%), bỏ hoặc giảm sâu cả nước có
chiếu (sâu thêm 0,3 lượt, nước đi không khác), `late_slope` 200 (sâu thêm 0,8 lượt, nước đi không khác), `hint_low=1` (+0,13 ±
0,12% với n4, −0,00 ± 0,12% và +0,09 ± 0,12% khi thử lại với mạng mới).

**Nhóm đối chứng** (2026-12-29, sau PR 54): cùng mạng gốc k4, cùng 5,8 triệu thế mới, nhưng từ ván tự đấu thường (1.000 nút, bắt
đầu từ khai cuộc) thành mạng `doi-thuong`. Mỗi dòng là 600 ván từ trung cuộc (6.000 nút) cộng 600 ván từ khai cuộc (8.000 nút):

| Trận | Trung cuộc | Khai cuộc | Cộng |
|---|---|---|---|
| Ghế người thua với ván thường | 134-326-140 | 123-320-157 | **257-646-297**, chừng −12 ± 13 Elo |
| Ván thường với k4 | 142-345-113 | 141-332-127 | 283-677-240, chừng +12 ± 12 |
| Ghế người thua với k4 | 139-335-126 | 140-325-135 | 279-660-261, chừng +5 ± 12 |

Vậy ở cùng số thế, dạy từ ghế người thua **chưa hơn** cách dạy thường; hai cách ngang nhau trong sai số, nghiêng về cách thường.
Điểm tĩnh thì ngược lại (`deep`: 8,26% so với 8,34%), nên **đừng chọn mạng chỉ bằng `deep`** khi hai bản cách nhau dưới 0,1 điểm.

**Thế trùng trong kho.** Đếm thế khác nhau trên mỗi kho: `own800` 95%, nhãn cuối đường tính 87%, `chang2/van` **48%**, chặng tàn cuộc
66%, ván thường mới 94%, đánh lại chỗ ngoặt 91% trong một tệp nhưng 82% trên cả bốn. `chang2/van` trùng nguyên cả ván, vì một phần ba số ván
bắt đầu từ kho khai cuộc chỉ có vài chục đường mà lại nghĩ đúng ngần ấy nút. Bài học chỗ ngoặt còn tệ hơn: 305.197 bài chỉ có
53.525 thế, vì bốc chỗ ngoặt có lặp lại từ một kho đã trùng sẵn. Đã sửa: `MOT=1 dt-teach tune …` chỉ học mỗi thế một lần
cho mỗi loại nhãn, `turns` lọc trùng rồi mới xem, và ván từ kho khai cuộc nghĩ lâu mỗi lần một khác.

Mạng `mot1` học tất cả các kho trên, cả ghế người thua lẫn ván thường, mỗi thế một lần (22,1 triệu thế); `gop1` như vậy mà không lọc.
Mỗi dòng 1.200 ván, 8.000 nút, một nửa từ trung cuộc:

| Trận | Thắng-hòa-thua |
|---|---|
| mot1 với mạng trong ứng dụng (`ghe-ghe`) | 278-678-244, chừng +10 ± 12 Elo |
| mot1 với gop1 | 276-674-250, chừng +8 ± 12 |
| mot1 với ván thường (`doi-thuong`) | 274-657-269, ngang nhau |

Lọc trùng nghiêng về phía có lợi, chưa chắc. Mạng này chưa đủ hơn để thay mạng trong ứng dụng.

### Ván hai ghế cùng sửa (`dt-teach mend`)

Đánh hết một ván ở 1.000 nút. Bên thua, hay bên từng hơn 200 điểm mà chỉ hòa, lùi về chỗ cuối cùng còn giữ được, nghĩ lại lâu gấp tám,
đi nước khác rồi đánh tiếp tới hết; sau đó tới lượt bên kia, nhiều nhất tám lần. Mỗi thế được ghi kết quả của ván sau khi đã sửa
hết, phần ván bị bỏ thì ghi là thua. Khi học, `kq0.3@sua` trộn 30% kết quả đó vào điểm, chỉ cho các tệp ấy.

2026-12-29, từ `mot1`, 25 phút tự đấu mỗi lối, học tiếp trên mọi kho cũ (`MOT=1`): lối sửa được 30.639 ván, 30.647 lần sửa, 4,8 triệu
thế; ván thường được chừng ấy thế. Mỗi dòng 1.200 ván, 8.000 nút, một nửa từ trung cuộc:

| Trận | Thắng-hòa-thua | Elo, chừng |
|---|---|---|
| Hai ghế cùng sửa, học điểm và kết quả, với mạng trong ứng dụng | 295-700-205 | +26 ± 12 |
| Hai ghế cùng sửa, chỉ học điểm, với mạng trong ứng dụng | 310-642-248 | +18 ± 12 |
| Ván thường, học điểm và kết quả, với mạng trong ứng dụng | 312-669-219 | +27 ± 12 |
| Hai ghế cùng sửa với ván thường | 284-651-265 | +5 ± 12 |

Vậy lối từ ghế người thua đã hết kém (đợt đầu 257-646-297), đang nghiêng về phía hơn, chưa chắc. Phần lớn mức tăng của cả hai là nhờ
ván mới từ mạng mới hơn và kho đã lọc trùng. `deep` lại cho các mạng này kém hơn (8,57% so với 8,26%): thước đó so với thầy,
nên không dùng để chọn mạng nữa.

### Mạng gộp hai nguồn (chặng 3)

`hop1` (`net-c229108204890df1`) học tiếp từ `mot1` trên mọi kho, cả ván hai ghế cùng sửa lẫn ván thường mới, 31,5 triệu thế khác nhau,
riêng hai nguồn mới trộn 30% kết quả ván. Với mạng trong ứng dụng, 2026-12-29:

| Giới hạn mỗi nước | Ván | Thắng-hòa-thua | Elo |
|---|---:|---|---|
| 8.000 nút, một nửa từ trung cuộc | 1.200 | 311-652-237 | +21 ± 12 |
| 20.000 nút | 1.200 | 306-710-184 | **+35,4 ± 11,1** |
| 0,1 giây | 400 | 60-299-41 | +16,5 ± 14,2 |

Chỉnh 27 con số của cách tìm cho mạng này bằng 8.000 ván `spsa`, 14.000 nút: 1.600 ván mới thắng 348, hòa 928, thua 324
(+5 ± 10 Elo), chưa đủ để đổi.

**Bẫy khi dạy nối tiếp.** Phần để riêng của đợt sau có thế mà mạng cha đã học, nên sai số lúc chưa luyện thấp giả và `tune` trả lại đúng
mạng cha. `CUOI=1` lấy vòng cuối, rồi để trận đấu phân xử. `XAO=1` rải phần để riêng khắp mọi kho.

### Kho khai cuộc phải dựng lại khi đổi mạng

Kỳ Tiên trên mạng rộng với kho cũ (dựng bằng `net-0db257f4c20e6cae`, ba đời mạng trước) kém bản không kỹ năng khi gặp người chắc tay: kho
bắt mạng mạnh đi theo ý mạng yếu chừng năm nước mỗi ván. Dựng lại bằng chính mạng rộng, cùng lệnh `dt-teach plan - 40000 1500 0.5`, được
2.509 thế thay vì 1.354. Đo 0,1 giây, 200 ván mỗi bản, thắng-hòa-thua:

| Đối thủ | Đợt | Kho mới | Kho cũ | Không kỹ năng |
|---|---|---|---|---|
| Chắc tay | 62, kho cũ | | 40-145-15 | 52-139-9 |
| Chắc tay | 62, kho mới | 64-115-21 | | 38-150-12 |
| Chắc tay | 64 | 71-118-11 | 51-143-6 | |
| Đi vội 20% | 51 | | 165-33-2 | 162-36-2 |
| Đi vội 20%, chỉ 120 ván mỗi bản | 65 | 101-19-0 | 103-17-0 | |

Mỗi lần thay `bundled.net` thì dựng lại `plan.bin` rồi đo lại bảng này.

### Vì sao nghĩ thêm mà ít khá lên

2026-12-29, 1.000 thế từ ván thật, Fairy-Stockfish nhìn 200.000 nút chấm, phần thắng mất mỗi nước:

| Nút | Mình | Cách tìm của Fairy-Stockfish, điểm viết tay | Cách tìm của Fairy-Stockfish, điểm của thầy |
|---:|---:|---:|---:|
| 1.000 | 4,56% | 8,10% | 4,72% |
| 4.000 | 3,59% | 6,74% | 3,09% |
| 16.000 | 2,78% | 5,37% | 2,00% |

Đọc bảng này lúc đầu mình kết luận chỗ kém nằm ở điểm, không ở cách tìm. Đo tách hẳn hai phần thì thấy kết luận ấy chưa đủ: cho cách
tìm của mình dùng điểm tĩnh của thầy (chỉ để đo, trên máy luyện, không nằm trong mã này), 600 thế, giám khảo 600.000 nút:

| Nút | Cách tìm và điểm của thầy | Cách tìm của mình, điểm của thầy | Cách tìm của mình, mạng `la2` |
|---:|---:|---:|---:|
| 16.000 | 2,00% | 2,24% | 2,59% |
| 64.000 | 1,41% | 1,55% | 1,90% |

Ở 64.000 nút thì chừng bảy phần chỗ kém nằm ở điểm, ba phần ở cách tìm. Độ sâu in ra của hai cách tìm không so được với nhau. Chín
cách đổi cách tìm (kéo dài khi bị chiếu, giảm sâu mạnh tay hơn, nước hơn hẳn) và bốn cách xếp nước (`soil`, `flee`, `enter`, `give`,
đều tắt sẵn) trên 3.000 thế ở 16.000 nút chưa khá hơn rõ; `soil=1024` nhích +0,05 ± 0,14.

### Dạy thế nằm giữa đường tính

Điểm tĩnh lệch so với thầy nhìn sâu, thế trong ván và thế giữa đường tính: mạng ứng dụng 8,56% và 15,81%, `la1` 8,64% và 15,61%,
`la2` 8,54% và 15,35%, điểm tĩnh của thầy 8,13% và 15,08%. `dt-teach leaves` lấy đúng những thế ấy để `relabel` chấm rồi học; dạy
tiếp từ mạng đã thấy phần giữ lại thì đặt `CUOI=1`, nếu không `tune` trả lại mạng cũ. Đấu ở 8.000 nút, 1.200 ván mỗi cặp:

| Cặp | Thắng-hòa-thua |
|---|---|
| `la1` với mạng ứng dụng | 281-685-234 |
| `la2` với `la1` | 261-669-270 |
| `la2` với mạng ứng dụng | 295-653-252 |

`dt-teach glance` lấy điểm tĩnh của thầy: 55 triệu thế trong bảy phút, trên bản Fairy-Stockfish dựng riêng ở máy luyện có thêm vài dòng để
`eval` chỉ in một số. Mạng chỉ học điểm ấy (`li1`) đấu `la2` 800 ván: 161-447-192, chưa hơn. Học tiếp mọi kho cũ thành `li2` thì 1.200 ván 287-665-248.

### Mạng rộng gấp đôi (chặng 4)

Lần đầu nới từ 512 lên 1.024 nút, chỉ dạy một vòng: ngang mạng ứng dụng, 600 ván 129-339-132. Mạng rộng cần nhiều bài hơn. Nới `li1` bằng
`rong.py`, học 55 triệu điểm tĩnh năm vòng (`rong2`) rồi mọi kho bốn vòng (`rong3`, `net-45ac34ad7fac2190`). Lệnh đủ ở `NGUON.md`.

| Cặp | Giới hạn | Thắng-hòa-thua |
|---|---|---|
| `rong3` với `li2` (512 nút, học cùng bài) | 8.000 nút | 302-646-252 |
| `rong3` với mạng ứng dụng | 8.000 nút | 746-1307-347 |
| `rong3` với mạng ứng dụng | 20.000 nút | 239-464-97 |
| Bản dựng mới với bản trong ứng dụng | 0,1 giây | 74-284-42 |

Điểm tĩnh lệch 8,38% ở thế trong ván và 15,03% ở thế giữa đường tính; mạng thầy nhìn một thoáng lệch 8,13% và 15,08%.

Đấu engine đối chứng 0,1 giây, 100 ván mỗi luật: luật thường 2-78-20 (mạng PR 60: 3-71-26), luật thi đấu 1-12-87 (2-15-83). Ở luật thường
72 trong 78 ván hòa là do lặp thế; luật thi đấu cấm chiếu dai và đuổi dai nên lối hòa đó mất.

Các mức, bảy người chơi giả, phần điểm của người chơi sau ván 20: Dễ 71–77%, Vừa 56–66%, Khó 45–54%, Thích nghi 60–72%.

Tăng tốc cùng đợt, không đổi nước nào (so 200 thế ở 20.000 nút, ra y hệt): nhớ điểm mạng của thế vừa gặp trong bảng 1 MB mỗi luồng, Tướng
đi thì chỉ tính lại góc nhìn của bên đó, dò Mã chiếu bằng bảng. Bản 512 nút nhanh thêm chừng 1%, bản rộng chừng 6%.

Trang web có máy chơi chạy trong trình duyệt (`web-qa`): 264 nghìn nút mỗi giây với mạng cũ, 215 tới 222 nghìn với mạng rộng. Cino chọn "Chỉ bản
nhanh" (2026-12-30): dựng với `-C target-feature=+simd128`, được 498 tới 527 nghìn, 12 nước ở 60.000 nút ra y hệt cả nước lẫn điểm. Đổi lại
Safari trước 16.4 không mở được và thấy một câu báo trình duyệt quá cũ. Đo bằng Node.

Bản web đủ (`web-full`) thì máy chơi chạy trên máy chủ, có AVX2, nên không chậm như trên. SIMD ở đó giúp vẽ bàn nhanh hơn chừng 17%. Cino muốn
"Ưu tiên nhanh, mạnh" (2026-12-30), nên cả hai bản web đều dựng với SIMD và cùng nhắc khi trình duyệt quá cũ.
### Mạng rộng học ván của chính nó (chặng 5)

`rong3` tự đánh ra bài mới: 8.045.297 thế ván hai ghế cùng sửa (`mend`), 8.979.616 thế ván thường (`own`), 64.829.441 thế giữa đường tính
của những ván đó (`leaves`, `glance`). Học ba vòng thế giữa đường tính rồi bốn vòng mọi kho, ra `r5` (`net-0aa2c39a6101bf0f`).
Thắng-hòa-thua của `r5`:

| Đối thủ | Giới hạn | Đợt | Thắng-hòa-thua |
|---|---|---|---|
| `rong3`, trung cuộc và khai cuộc | 8.000 nút | 191 | 305-663-232 |
| `rong3`, cổng nhận mạng | 20.000 nút | 192 | 180-521-99 |
| `rong3` | 0,1 giây | 193 | 76-267-57 |
| Engine đối chứng, luật thường | 0,1 giây | 81 | 1-82-17 (`rong3`: 2-78-20) |
| Engine đối chứng, luật thi đấu | 0,1 giây | 81 | 3-13-84 (`rong3`: 1-12-87) |

Kỳ Tiên với kho khai cuộc dựng lại (2.796 thế), so với bản trong ứng dụng, 0,1 giây: trước người chắc tay (đợt 66, 200 ván mỗi bản) 57-138-5
so với 69-112-19; trước người đi vội 20% (đợt 51, 120 ván mỗi bản) 99-21-0 so với 95-25-0. Bớt thua, số ván thắng chưa hơn rõ.

Cino muốn thắng nhiều hơn, dù thua thêm vài ván ("thà bại chứ ít cầu hoà", 2026-12-30). Giữ nguyên `r5`, chỉ đổi kho khai cuộc, thắng-hòa-thua
trước người chắc tay (`rush=0`, `rong3`), 0,1 giây:

| Đợt | Ván mỗi bản | Kho dựng bằng `rong3` (2.509 thế) | Kho dựng bằng `r5` (2.796 thế) |
|---|---|---|---|
| 66 | 200 | 83-106-11 | 57-134-9 (chê hòa 60 thay vì 30) |
| 171 | 200 | 80-104-16 | 58-132-10 |

Trước người đi vội 20% số nước (đợt 172, 120 ván mỗi bản): 102-18-0 so với 99-21-0.
Ứng dụng quay về kho 2.509 thế. Vậy kho dựng bằng mạng mới hơn chưa chắc đã hơn: mỗi lần dựng lại phải đo với kho đang dùng. Chê hòa 100
hay liều 100 chưa đo xong.

Luật thi đấu là chỗ yếu nhất: 82 ván hòa ở luật thường phần lớn nhờ lặp thế, mất lối đó thì thua gần hết, đều do bị chiếu hết hoặc hết nước.
Từ đây `LUAT=wxf` cho `own`, `mend`, `leaves` và `trial` đánh theo luật thi đấu, bản kê ghi `nut = 1000 wxf`.

### Tìm nước đi ngược lúc đánh

Cino, 2026-12-29 17:15: kết hợp bện và ghế người thua, nghịch đảo từ tàn cuộc, trung cuộc để tìm đường; tìm giống thầy thì sao hơn
thầy được. Hai kiểu đã viết, đều tắt sẵn, trên mạng trong ứng dụng:

| Kiểu | Số | Cách làm | So với không có, cùng số nút |
|---|---|---|---|
| Đi ngược trên đường đang tính | `back`, `search.rs` | Sau mỗi vòng, đi hết đường chính rồi lùi về, mỗi chặng nhìn sâu thêm từ ghế bên tới lượt | 16.000 nút, 3.000 thế: từ −0,02 ± 0,12 (`back=8,back_more=3`) tới −0,28 ± 0,14 (`back=50`); 64.000 nút, 1.200 thế: +0,02 ± 0,16 |
| Đi thử thật xa rồi hai ghế sửa đường | `path`, `path.rs` | Bốn nước gần ngang nhau, mỗi nước đi thử tới 40 lượt; bên thua lùi về chỗ cuối còn giữ được, đi lại từ đó, rồi tới bên kia | 64.000 nút, 1.200 thế: từ −0,12 ± 0,11 tới −0,19 ± 0,13 với 25% thời gian |

Số âm là mất thêm điểm phần trăm mỗi nước. Cái giá là phần thời gian lấy của cách tìm chính. Chưa đo ở 5 giây mỗi nước. Hướng kế
tiếp: dùng đường đã sửa để chấm dữ liệu dạy, nơi không bị giới hạn giờ, rồi mạng mang sẵn cái biết đó vào ván.

Ghế đối phương trong bản bện (`weave=6, seat=5`) với đối thủ cùng mạng nghĩ 6.000 nút, mình 40.000, 200 ván: 176-24-0, bản `weave=5`
183-17-0.

### Bản bện trên mạng mới

`weave=5`, `guess=1024`, `trap=25`, 100 ms mỗi nước, 200 ván mỗi ô, đối thủ là chính engine này không kỹ năng:

| Đối thủ | Bản bện | Không kỹ năng |
|---|---|---|
| Chắc tay | 56-128-16 | 57-127-16 |
| Đi vội 20% số nước | 161-38-1 | 153-46-1 |

`weave=6` thêm hai người ngồi sang ghế đối phương lúc đánh: nhường thử một lượt để thấy đường thắng của họ, ghi lên bảng chung, rồi
đếm trong các nước đáp nhìn ổn có bao nhiêu nước thật ra thua. Bài `lure`, 600 thế, 300.000 nút, phần trăm hơn bản không kỹ năng khi
đối phương đi vội 0, 20, 50, 100% số nước: `weave=5` −0,07, +0,09, +0,34, +0,74 (± 0,2 tới 0,3); `weave=6` với `seat` 12: −0,02, +0,09, +0,26, +0,54; `seat` 5: −0,02, +0,10,
+0,29, +0,60; `seat` 0: −0,09, +0,07, +0,32, +0,73.
Chưa hơn vì tốn thời gian nghĩ, còn phải làm nhẹ.

### Giải thế ngược

`cino-puzzle back <tệp> <giây>` gom dần các thế con đã chứng minh rồi đi lùi từ đó về đề, tự đổi giữa xuôi và ngược. Mạng `r5`, 25 giây mỗi
thế: thử đủ 143 thế còn mở, xong thế 399 và 440, đã vào kho: 1.323 thế, còn 141 thế mở.

`LUAT=wxf` thì giải theo luật thi đấu: bên thủ chỉ sống được nhờ chiếu mãi thì thua. Bộ giải nhận một vòng lặp khi trong vòng đó bên thủ nước
nào cũng chiếu còn bên công thì không, và không nhớ kết quả nào còn tùy đường đi. Xong cây thì trọng tài đánh lại mọi đường đỡ tới hết ván
(`verify_by_playing`). `DUOI=1` nhận thêm vòng đuổi dai; vòng đuổi hai quân khác nhau nối nhau có thể hết phạm luật, nên ở đó chỉ tin kết quả
của trọng tài. Cây dựa vào luật có nút `=`, phần kiểm của luật thường không nhận, nên không lọt vào kho thường.

Lượt 40 giây mỗi thế theo `wxf-2018` cho 141 thế còn mở: thêm 11 thế (56, 74, 95, 294, 309, 322, 358, 368, 382, 389, 398) chỉ thắng nhờ bên thủ
phải chiếu mãi, trọng tài đánh lại mọi đường đỡ đều đạt ở cả hai luật thi đấu; giữ ở `book-rules.txt`, luật thường vẫn hòa.
`cino-puzzle rules puzzles` đánh lại cả kho: 1.322 trên 1.322 thế thắng vẫn thắng theo cả hai luật thi đấu.

### Mổ ván thua và ván hòa từ hai ghế (`dt-teach seats`)

`measure` ghi được ván ra tệp, `seats` đọc lại: ghế mình thì tìm thế cuối cùng còn giữ được (ván thua) hay còn đường thắng (ván hòa), ghế người
thắng thì tìm nước của họ mà cách tìm của mình không thấy, rồi bộ giải chứng minh đoạn cuối. Thầy CC0 chấm, điểm của đối thủ không dùng.
Tệp ra để đọc, không đem đi dạy, và không đưa vào kho mã.

`r5`, luật thi đấu, 0,1 giây, gặp hai đối thủ của thước đo chung:

| | Ván | Có chỗ ngoặt | Đánh lại 6 lần, giữ được từ một nửa | Có lần thắng |
|---|---|---|---|---|
| Thua | 152 | 135 | 99 | 57 |
| Hòa | 41 | 24 | 24 | 23 |

Đoạn cuối của cả 152 ván thua đều chứng minh được là bên kia thắng, chừng 5 thế mỗi ván. Chỗ mình hay sai nhất: chấm sai nước điều quân, rồi nước
dọa bắt, phần lớn ở đầu trung cuộc. Nước của người thắng mà mình hay không thấy cũng là hai loại đó.

Đấu lại từ mỗi chỗ ngoặt một ván với đúng đối thủ cũ (`MOT_GHE=1`, 0,1 giây, luật thi đấu), thắng-hòa-thua:

| Chỗ ngoặt của | Bản không kỹ năng | Kỳ Tiên |
|---|---|---|
| 135 ván thua | 2-6-127 | 1-5-129 |
| 24 ván hòa | 0-19-5 | 5-13-6 |
| Trong đó phần để riêng (50 thua, 8 hòa) | 0-2-48 và 0-7-1 | 1-2-47 và 0-7-1 |

Tự đánh hai ghế thì giữ được, gặp lại đối thủ mạnh hơn thì vẫn đuối: đó là khoảng cách sức, không phải một nước sai. `lead=1..5` cho một hành dẫn
suốt ván để đo từng lối đánh; chưa đo xong.

Thử ngay ý rút ra từ đây: nước yên tĩnh dọa bắt thêm quân thì xét sớm hơn (`press`) và giảm độ sâu ít hơn (`press_deep`). Bài chấm từng thế, 16.000
nút: +0,124 ± 0,119 trên 3.000 thế, +0,044 ± 0,118 trên 3.000 thế khác. Nhưng 1.000 ván luật thi đấu ở 8.000 nút thì 268-418-314, kém hơn, nên
để tắt. Lỗi chính là chấm sai chứ không phải bỏ sót, nên hướng kế tiếp là dạy mạng.

### Tự đấu theo luật thi đấu (chặng 6, đang làm)

`LUAT=wxf`, `chase=1`: cách tìm thấy trước đuổi dai là thua. Dữ liệu `sua3` đánh bằng bản chưa có `chase`, nên bỏ 43.280 trên 6.299.299 thế mang
điểm đúng 0 trong ván không hòa. `mend` giờ sửa cả ván hòa từ hai ghế, và khi sắp lặp lại thế cũ mà chưa bí thì nghĩ lại một lần với ý chê hòa;
điểm và kết quả ghi lại vẫn là thật. 17.633 ván: thua thành hòa 5.147 lần, thua thành thắng 3.656, hòa thành thắng 552.

**Mạng `r6`** (r5 học 37,5 triệu thế giằng co mới, rồi 56,4 triệu thế, bỏ `own800`, `leaf/a-diem`, `chang2/van` cho vừa 15 GB RAM), đấu với
`r5` đang kèm ứng dụng: 20.000 nút, 800 ván 142-512-146; 8.000 nút từ trung cuộc, 400 ván mỗi luật: luật thường 82-236-82 và 73-252-75,
luật thi đấu 136-158-106. Chưa hơn, nên không thay.

### Vì sao học thêm mà không mạnh lên (2026-12-30, chiều)

Đo trên 100 ván `r5` gặp Fairy-Stockfish theo luật thi đấu (7-27-66), giám khảo là engine đối chứng, chỉ để đo, không đem đi dạy:

- Mỗi nước mình mất 0,96% phần thắng, Fairy-Stockfish 0,19%.
- Tìm lại từ đầu ở đúng các thế đó với 75.000 nút mất 0,85%, với 300.000 nút vẫn mất 0,84%, giảm sâu mạnh tay hơn (`late_slope=200`)
  cũng 0,86%. Lúc đầu tôi kết luận lỗi nằm cả ở cách chấm thế, nhưng chỉ có 100 thế nên sai số tới 0,3%; đo lại ở dưới.
- Điểm tĩnh lệch so với thầy nhìn 60.000 nút, theo phần thắng:

| Thế lấy từ | r5 | r6 | rong3 | la2 | Thầy nhìn một thoáng |
|---|---|---|---|---|---|
| Ván tự đấu (`m3000b.txt`, 2.996 thế) | 8,36% | 8,39% | 8,38% | | 8,26% |
| Ván gặp Fairy-Stockfish (916 thế) | 12,35% | 12,11% | 12,13% | 12,20% | 9,90% |

Vậy bài kiểm tra cũ đã chạm trần: trên thế của chính mình thì mình chấm ngang thầy, còn trên thế mà đối thủ mạnh dắt tới thì kém hẳn, và ba đợt
gần đây không khá lên ở đó. Từ giờ đo cả hai loại thế. Lệnh mới `school` cho engine mình đánh với thầy, thầy chấm mọi thế của cả hai ghế.

### Chặng 7: đi học với thầy

`truong1`: 6.022 ván luật thi đấu, mình 6.000 nút gặp thầy 4.000 nút, 1.302-1.298-3.422, 602.752 thế. `liec4`: 27,5 triệu thế giằng co quanh đó, điểm
tĩnh của thầy. `r7a` = r6 học `liec4` 3 vòng; `r7` = r7a học 52 triệu thế gồm `truong1` ba lần.

| Mạng | Lệch trên ván gặp Fairy-Stockfish | Lệch trên ván tự đấu | Kết quả |
|---|---|---|---|
| r6 | 12,11% | 8,39% | |
| r7a | **10,76%** | 8,38% | gặp Fairy-Stockfish, luật thi đấu, 200 ván: 11-61-128 (20,8%) |
| r7 | 11,89% | 8,36% | gặp r5, 20.000 nút, 800 ván: 149-511-140 |

Chấm đúng hơn hẳn mà điểm trận gần như không đổi, nên soi lại, giám khảo là engine đối chứng 150.000 tới 200.000 nút:

- 300 thế trong ván, tìm mới từ đầu: Fairy-Stockfish 33.000 nút mất 0,95%, cách tìm của mình với điểm của thầy 75.000 nút 1,10%, `r5` 1,18%,
  `r7a` 1,13%, `r7` 1,09%, sai số mỗi số chừng 0,28%.
- 236 thế ở lượt của Fairy-Stockfish: nhớ các nước trước thì nó mất 0,43%, tìm mới 0,68%; mình 0,71% và 0,96%. Nó sâu 13,3 lượt ở 45.000 nút, mình 11,6
  lượt ở 75.000 nút.

Vậy phần kém còn lại nghiêng về cách tìm nhiều hơn cách chấm. Thi trên 4.997 thế lấy từ ván với thầy (`that5000.txt`, luật thi đấu, 60.000 nút, thầy
nhìn 200.000 nút chấm), phần thắng hơn `r5` tính theo điểm phần trăm, sai số chừng 0,06:

| Cách tìm | Hơn mốc | Cách tìm | Hơn mốc |
|---|---|---|---|
| `late_cut=2200` | +0,058 | `razor=250` | +0,009 |
| `late_captures=512` | +0,047 | `no_hint=6` | −0,011 |
| `probe=200` | +0,036 | `pass_base=4` | −0,013 |
| `margin_depth=8` | +0,032 | `single=7,single_gap=32` | −0,015 |
| `deeper=40` | +0,032 | `quiet_count=12` | −0,016 |
| `hint_low=1` | +0,018 | `checks=1` | −0,023 |
| `few_replies=2` | +0,013 | `late_slope=200` | −0,047 |
| `late_history=8000` | +0,010 | `late_slope=260,late_base=0,late_main=900` | −0,048 |

Gộp `margin_depth=8,probe=200,late_captures=512` được +0,034, không cộng dồn. Riêng mạng `r7a` với cách tìm cũ được **+0,083 ± 0,077**. Vặn số của
cách tìm không còn lợi; học với thầy thì có, nên chặng 8 lặp lại từ `r7a`.

### Chặng 8: học mọi kho cùng lúc

`r7a` chấm sát thầy hơn hẳn mà gặp `r5` ở 20.000 nút, 800 ván, chỉ được **100-490-210**. Vậy bài thi do thầy làm giám khảo thiên vị mạng
nhìn giống thầy: **chỉ trận đấu mới quyết**. Học nối tiếp còn làm bài sau xóa bài trước, nên lần này xáo chung mọi kho: 211 triệu thế, tám lượt, mỗi
lượt một phần tư mọi kho, từ `r7`, bước giảm dần từ 0,0004 tới 0,00007. Tốn 55 phút trên 4 nhân.

| Sau lượt | Lệch trên ván gặp Fairy-Stockfish | Lệch trên ván tự đấu |
|---|---|---|
| `r5` | 12,1% | 8,4% |
| 1 | 11,18% | 8,12% |
| 3 | 10,93% | 8,05% |
| 8 | 10,94% | **7,98%** |

`r8` = `net-34a1d368dc21845b`, gặp `r5` (bản trong ứng dụng), 2026-12-30 tối:

| Trận | Thắng-hòa-thua |
|---|---|
| Luật thi đấu, 20.000 nút, 800 ván | **301-323-176**, +54,7 ± 16,8 Elo |
| Luật thường, 20.000 nút, 800 ván | 120-551-129 |
| Luật thường, 0,1 giây, 400 ván | 52-305-43 |
| Kỳ Tiên trước người chắc tay, 200 ván mỗi bản | 80-112-8, `r5` 79-109-12 |
| Kỳ Tiên trước người hay vội, 120 ván mỗi bản | 98-20-2, `r5` 96-22-2 |

Luật thường hòa nhiều vì được chiếu và đuổi mãi, nên nó che mất phần mạnh lên. Từ nay kiểm định cả hai luật.

Thước đo chung, luật thi đấu, 0,1 giây, một nhân, 64 MB, 100 khai cuộc đổi màu (200 ván mỗi hàng):

| Bản | Gặp Fairy-Stockfish | Gặp engine đối chứng |
|---|---|---|
| `r8`, thấy trước đuổi dai là thua (`chase=1`) | 13-63-124 | 1-40-159 |
| `r8` | 13-57-130 | 3-37-160 |
| `r5` (bản trong ứng dụng lúc đó), `chase=1` | 12-58-130 | 2-29-169 |
| Kỳ Tiên đủ kỹ năng trên `r8`, `chase=1` | 7-64-129 | 1-40-159 |

Luật thường, cùng cách đo, 50 khai cuộc đổi màu (100 ván mỗi hàng):

| Bản | Gặp Fairy-Stockfish | Gặp engine đối chứng |
|---|---|---|
| `r8` | 9-74-17 | 0-77-23 |
| Kỳ Tiên đủ kỹ năng trên `r8` | 4-80-16 | 0-70-30 |

Đọc bảng:

- `chase=1` không khác bản tắt quá sai số ở cả hai đối thủ, nên vẫn để tắt: **chưa rõ**, không phải kém.
- Hơn `r5` 55 Elo khi tự đấu, nhưng gặp Fairy-Stockfish thì gần như không đổi (13-57-130 so với 12-58-130). **Hơn chính mình chưa phải hơn người ngoài**,
  nên mỗi chặng phải đo cả hai.
- Kỳ Tiên thắng ít hơn bản không kỹ năng trước engine ngoài (7 so với 13, 4 so với 9), vì tiêu chừng ba phần mười thời gian cho gài và đòn kết liễu mà
  đối thủ không sai: nhìn nông hơn 0,7 lượt. Việc kế: đọc ra đối thủ không sai thì trả thời gian lại cho cách tìm chính.

### Chạy nhanh hơn một phần tư (2026-12-31)

Soi bằng `perf` (đồng hồ CPU, không cần quyền gì) thấy ba chỗ phí:

- Tướng đổi chỗ thì cộng lại cả bàn cho góc nhìn đó, mà vòng cộng ấy chưa dùng AVX2: 12% thời gian. Nay nhớ tổng của thế gần nhất với từng nhóm ô
  Tướng (`Seen`), chỉ sửa quân nào khác.
- Chờ bộ nhớ ở bảng chuyển vị, bảng điểm mạng và bảng `follow`: nạp trước ngay khi biết khóa của thế sau, trước cả khi đi nước đó.
- Chọn nước hay nhất bằng cách dò lại cả danh sách ở mỗi nước: từ nước thứ tư thì sắp một lần. Xét chiếu hỏi bằng tập ô 128 bit, không phải chép bàn.

48 thế, 400.000 nút, máy yên: CPU 31,5 giây còn 25,3 giây, **nhanh hơn 1,245 lần, nước, điểm, độ sâu và số nút y hệt ở cả 48 thế**. So bằng
`nhanh.py`: hai bản xen kẽ, đo thời gian CPU chứ không đo đồng hồ.

Đấu thật ở 0,1 giây với bản trong ứng dụng, cùng mạng, 100 khai cuộc đổi màu, một nhân: luật thường **35-145-20**, luật thi đấu **52-123-25**.

Chưa hơn: `quiet_late=1` (1%, mà đổi cả nước đi), bảng hướng tính sẵn cho `cheapest` (1%).

### Lời đoán ban đầu về đối thủ (`doubt`)

Kỳ Tiên bắt đầu ván với lời đoán là đối thủ hay sai (`guess=1024`), và lời đoán đó không bao giờ nhạt hẳn: gặp người không sai nước nào vẫn tiêu
chừng một phần sáu thời gian cho gài. `doubt=12` cho nó nhạt dần sau 12 nước, rồi trả thời gian lại cho cách tìm chính. Trên `r8`, bản nhanh, 2026-12-31:

| Đối thủ | Không có | `doubt=12` |
|---|---|---|
| Fairy-Stockfish, luật thi đấu, 0,1 giây, 200 ván | 12-68-120 | 6-82-112 |
| Người chắc tay, 200 ván | 65-118-17 | 66-124-10 |
| Người hay vội, 120 ván (có việc khác chen vào) | 98-20-2 | 97-21-2 |

Bớt thua ở hai loại đầu nhưng thắng không nhiều hơn, mà đích là thắng, nên còn để tắt: **chưa rõ**. Bản nhanh hơn thì tự nó đã giúp: gặp
Fairy-Stockfish Kỳ Tiên từ 7-64-129 (đo với `chase=1`) lên 12-68-120.

### Sàng cách tìm trên mạng `r8` (2026-12-31)

Mỗi ý 800 ván luật thi đấu, 12.000 nút, cùng một loạt khai cuộc (đợt 921), gặp bản trong ứng dụng, thắng-hòa-thua:

| Ý | Kết quả | Ý | Kết quả |
|---|---|---|---|
| `hint_low=1` | **242-368-190** | `raise_less=1` | 219-354-227 |
| `back_deep=3` | 227-377-196 | `raise_less=2` | 223-335-242 |
| `deeper=40` | 223-385-192 | `single=7,single_gap=32` | 205-390-205 |
| `no_hint=6` | 231-361-208 | thêm `single_twice=30` | 216-364-220 |
| `quiet_late=1` | 233-343-224 | `late_captures=512` | 218-359-223 |
| `razor=250` | 224-359-217 | `probe=180` | 216-346-238 |
| `late_first=1` | 220-367-213 | `late_unsure=600` | 215-345-240 |
| `near_sure=200` | 226-346-228 | `back_less=180` | 199-365-236 |
| `take_gap=100` | 214-369-217 | `quiet_bad=1500` | 180-378-242 |

`hint_low` là ý ăn rõ nhất: nút không nước nào vượt cửa sổ thì không biết nước nào hay nhất, nên không ghi nước vào bảng.
Trước đây bảng nhớ một nước gần như ngẫu nhiên và lần sau thử nó trước tiên.

Loạt khai cuộc mới (đợt 931), 800 ván mỗi dòng:

| Bộ số | Kết quả |
|---|---|
| `hint_low=1` | 258-377-165 |
| thêm `back_deep=3` | 261-357-182 |
| thêm `deeper=40` | 265-366-169 |
| thêm `no_hint=6` | **271-362-167** (+45,4 ± 16,7 Elo) |

Cả bốn đã bật sẵn. Đo ở 0,1 giây, một nhân, 64 MB, cùng mạng `r8`, bản nhanh:

| Trận | Bốn ý mới | Bản trước |
|---|---|---|
| Gặp bản trước, luật thi đấu, 400 ván | 104-229-67 | |
| Gặp bản trước, luật thường, 400 ván | 64-293-43 | |
| Fairy-Stockfish, luật thi đấu, 200 ván | 21-75-104 | 17-73-110 |
| Engine đối chứng, luật thi đấu, 200 ván | 0-46-154 | 3-37-160 (đo trên bản chậm hơn) |

Kỳ Tiên, mọi kỹ năng bật, 0,1 giây:

| Đối thủ | Bốn ý mới | Bản trước |
|---|---|---|
| Người chắc tay, 200 ván | 65-124-11 | 57-129-14 |
| Người hay vội, 120 ván | 95-25-0 | 99-21-0 |

Trước người hay vội thắng ít hơn 4 ván trên 120, trong sai số (−1,7 ± 4,5 điểm phần trăm).

Đã vào `main` cùng PR 73. Sau đó, trên bản ấy, luật thi đấu:

| Ý | Nút | Ván | Thắng-hòa-thua |
| --- | --- | --- | --- |
| `table_keep=4`: bảng không để kết quả nông đè kết quả sâu hơn 4 lượt | 12.000 | 800 | 207-387-206 |
| `single=7,single_gap=32,single_twice=30`: nước duy nhất tốt thì tìm sâu thêm | 50.000 | 300 | 71-170-59 |
| `late_base=700`: bớt sâu nhiều hơn cho mọi nước xếp sau | 50.000 | 300 | 60-186-54 |

### Chỗ kém nằm ở cách tìm, không phải ở mạng (2026-12-31, tối)

Luật thi đấu, 100 ván mỗi dòng, gặp Fairy-Stockfish ở cùng số nút:

| Bên mình | Nút mình / họ | Thắng-hòa-thua |
|---|---|---|
| mạng `r8`, cách tìm của PR 73 | 20.000 / 20.000 | 16-28-56 |
| cách tìm của PR 73, mượn đúng điểm tĩnh của họ (chỉ để đo, không có trong mã này) | 20.000 / 20.000 | 7-37-56 |
| mạng `r8`, cách tìm của PR 73 | 40.000 / 40.000 | 12-33-55 |
| mạng `r8`, cách tìm của PR 73 | 160.000 / 40.000 | 26-45-29 |

Có điểm của họ mà vẫn thua như cũ, nên bấy giờ chỗ kém là cách tìm, đáng chừng bốn lần số nút. Kết luận cũ "bảy phần ở điểm" đo trên mạng
`la2`, không còn đúng với `r8`. Đếm nút: họ giảm trung bình 2,65 lượt cho nước xếp sau và phải tìm lại 5,9% số nước đã giảm; mình giảm 1,14 và
tìm lại 1,05%. Nước đầu gây cắt ngay 86% ở nút không có gợi ý, mình 76%.

Thử từng thứ một thì gần như không gì ăn rõ (20 ý chấm trên 7.000 thế đều trong sai số; tự chỉnh 27 số cũ bằng SPSA: 130-339-131). Ăn được là
khi **thêm hiểu biết mới vào thứ tự nước rồi chỉnh tất cả cùng lúc**: 35 số, 4.000 bước, 20.000 nút, bắt đầu từ bản đã bật các ý mới.

| Bản, gặp bản trong ứng dụng, luật thi đấu, 30.000 nút | Ván | Thắng-hòa-thua |
|---|---|---|
| cả bộ số mới, đổi quân tính đúng từng ô | 600 | **209-304-87** |
| cả bộ số mới, chỉ nhìn quân rẻ hơn có ngó tới không (`glance=1`) | 300 | **101-163-36** |
| bỏ ba ý nhìn nước dọa (`enter`, `press`, `flee`) | 300 | 79-168-53 |
| bỏ thêm `origin`, `soil` | 300 | 78-160-62 |

Ý ăn nhất là nhìn nước dọa khi xếp nước: tránh ô bị quân rẻ hơn ngó tới, rời chỗ đang bị nó ngó, và ưu tiên nước dọa bắt có lời. Ba ý ấy từng
thử riêng trên mạng cũ và bị ghi là chưa hơn. Tính đổi quân từng nước thì chậm 2,2 lần, nên đổi sang tập ô 128 bit cho cả nút (`reach`, `aims`), và
nút nào điểm tĩnh kém quá xa thì khỏi xếp nước yên tĩnh. Còn chậm hơn bản cũ 1,25 lần.

Đã bật sẵn. Ở 0,1 giây, một nhân, 64 MB, mạng `r8`:

| Trận | Bộ số mới | Bản trước (PR 73) |
|---|---|---|
| Gặp bản trước, luật thi đấu, 400 ván | 83-265-52 | |
| Gặp bản trước, luật thường, 300 ván | 50-225-25 | |
| Fairy-Stockfish, luật thi đấu, 200 ván | 26-84-90 | 21-75-104 |
| Engine đối chứng, luật thi đấu, 200 ván | 2-55-143 | 0-46-154 |
| Kỳ Tiên gặp người chắc tay, 200 ván | 53-137-10 | 45-143-12 (cùng loạt) |
| Kỳ Tiên gặp người hay vội, 120 ván | 106-14-0 | 102-18-0 (cùng loạt) |

Các mức có nương tay đo lại trên bản này với bảy người chơi giả, 3 lần 40 ván, từ ván 21 họ được: Dễ 68–78%, Vừa 53–63%, Khó 45–56%, Thích nghi
63–68% (người đánh hết sức engine ở 3.000 nút: 50%). Vẫn trong khoảng cũ nên thang sức giữ nguyên.

Cách đo nhanh đã dùng, chỉ tốn vài giây mỗi bộ số: tỉ lệ nút mà nước đầu gây cắt ngay. Nó chỉ để sàng; `soil=2048,origin=2048` làm sâu thêm một
lượt mà đấu lại thua 52-169-79.

### Chia lại chỗ kém sau PR 74 (2027-01-01)

Mục trước nói chỗ kém nằm ở cách tìm. Sau PR 74 đo lại bằng hai bản lai, chỉ để đo, không vào ứng dụng hay repo. 20.000 nút, luật thi đấu,
200 ván mỗi dòng, mạng `r8`:

| Trận | Thắng-hòa-thua |
|---|---|
| Bản PR 74 gặp Fairy-Stockfish | 32-73-95 |
| Cách tìm của họ với mạng của mình, gặp Fairy-Stockfish nguyên bản | 37-72-91 |
| Bản PR 74 gặp cách tìm của họ với mạng của mình | 26-94-80 |
| Bản PR 74 gặp Fairy-Stockfish bị tắt bảy phần của cách tìm | 69-67-64 |

Tức bây giờ cách chấm và cách tìm mỗi thứ kém chừng một nửa, mỗi nửa chừng 95 Elo. Tắt từng phần của họ ở 10.000 nút thì phần nào cũng chỉ đáng
10 tới 60 Elo: sửa điểm tĩnh, kéo dài nước duy nhất, dùng lịch sử khi bỏ nước, giảm thêm ở nút cắt. Cùng phần ấy ở bên mình (`fix_*`, `single*`,
`prune_history`) gần như không đáng gì: tắt sửa điểm tĩnh 99-190-111, tắt kéo dài 92-203-105. Bật riêng từng ý mới, 400 tới 600 ván mỗi ý, không ý
nào ra ngoài sai số theo hướng tốt; bảng sửa điểm tĩnh giàu hơn làm điểm tĩnh sát hơn mà đấu thua 20 tới 30 Elo. Cách hiểu hiện giờ: các phần ấy
chỉ ăn khi chỉnh cùng nhau, nên đã chỉnh 79 số một lúc, kết quả ở mục sau.

Xếp các mạng của mình trong cách tìm của họ, gặp Fairy-Stockfish nguyên bản, 10.000 nút, 200 ván:

| Mạng | Thắng-hòa-thua |
|---|---|
| `r8-4` (khúc bốn của chặng 8) | 58-42-100 |
| `r8` (trong ứng dụng) | 43-69-88 |
| `r7a` | 45-60-95 |
| `r5a` | 37-67-96 |
| `rong3` | 40-49-111 |

Cũng đã đo: chỉnh tiếp 43 số từ bản PR 74, 600 ván 30.000 nút, +7,5 ± 15,5; `danger=800` +5,2 ± 18,5; `follow_three/six` −7,8 ± 18,4. Độ sâu ghi
trên màn hình của hai bên không so được: họ ghi 14 tới 16, mình ghi 9, nhưng cả hai đều thêm chừng hai lượt khi có gấp bốn số nút.

### Chỉnh 79 con số cùng lúc (2027-01-02)

SPSA 10.000 nút từ bản PR 74, dừng ở bước 8.250; các phần thử riêng không ăn ở mục trên cũng được thả cho chỉnh. Số cũ nằm ở commit `c2fafd7`.
Mọi trận dùng mạng `r8` đang có trong ứng dụng:

| Trận | Bộ số mới | Bản trước (PR 74) |
|---|---|---|
| Gặp bản trước, luật thi đấu, 30.000 nút, 400 ván | 106-211-83 | |
| Gặp bản trước, luật thi đấu, 0,1 giây, 400 ván | 92-241-67 | |
| Gặp bản trước, luật thường, 0,1 giây, 300 ván | 39-236-25 | |
| Fairy-Stockfish, luật thi đấu, 0,1 giây, 200 ván | 20-88-92 | 26-84-90 |
| Fairy-Stockfish, bộ khai cuộc thứ hai, 200 ván | 29-88-83 | 25-80-95 |
| Engine đối chứng, luật thi đấu, 0,1 giây, 200 ván | 1-52-147 | 2-55-143 |
| Kỳ Tiên gặp người chắc tay, 200 ván | 60-123-17 | 50-135-15 (cùng loạt) |
| Kỳ Tiên gặp người hay vội, 120 ván | 103-16-1 | 104-15-1 (cùng loạt) |

Gộp hai bộ khai cuộc, 400 ván gặp Fairy-Stockfish: bộ mới 49-176-175, bản trước 51-164-185. Tức hơn rõ khi đánh với bản cũ, còn trước engine ngoài thì bớt thua một ít mà
chưa thắng thêm.

Các mức có nương tay, bảy người chơi giả, 3 lần 40 ván, từ ván 21 họ được: Dễ 69–79%, Vừa 58–66%, Khó 43–57%, Thích nghi 60–69% (người đánh hết sức engine ở 3.000
nút: 54%). Thang sức giữ nguyên.

Bộ khai cuộc thứ hai là `dt-teach starts 100 777`.

### Mạng chặng 9 và đầu vào "quân bị ngó", chưa vào ứng dụng (2027-01-02)

**Mạng chặng 9** (`r9p`): thêm ván tự đấu và ván hai ghế cùng sửa của `r8` theo luật thi đấu, 8.358 ván với thầy (2.465-2.399-3.494), 38,6 triệu thế giằng co mới, xáo
chung mọi kho, mười lượt. Cùng cách tìm, 20.000 nút, 800 ván gặp `r8`: 182-443-175. Lệch tĩnh 10,84% và 7,97%, `r8` là 10,94% và 7,98%. Tức **thêm dữ liệu cùng kiểu
không còn làm mạng mạnh lên**. Chỉ học các thế thầy nhìn sâu (16,5 triệu thế, 400 tới 4.000 nút) thì 105-267-128 với `r9p`, cũng không hơn.

**Đầu vào "quân bị ngó"** (`marks.rs`, nhánh `cino/leg6`). Mỗi quân bị ngó mang một trong 11 trạng thái: quân rẻ nhất đang ngó nó thuộc bậc nào, có ai giữ nó không, và
quân không ai ngó mà cũng không ai giữ. Mỗi trạng thái, loại quân và ô là một hàng trọng số cộng vào lớp đầu. Cùng bài học 38 triệu thế, hai vòng, 15.000 nút, luật thi
đấu, 500 ván với bản không có nó:

| Bản | Thắng-hòa-thua | Sai số phần để riêng (không có: 0,003118) |
|---|---|---|
| 4 trạng thái, rộng 1.024 | 138-272-90 | 0,003070 |
| 4 trạng thái, rộng 256 | 141-247-112 | 0,003070 |
| 11 trạng thái, rộng 256 | 147-249-104 | 0,003062 |

Học đủ chặng 9 rồi gặp `r9p`: 15.000 nút 144-262-94 (500 ván), 60.000 nút 45-121-34 (200 ván). Đã bớt giá từ 24% còn 13% thời gian, mà ở 0,1 giây vẫn 66-254-80 (400
ván). Cách hiểu: tính càng sâu thì cách tìm tự thấy nước dọa, nên phần mạng biết trước càng ít đáng. Để dành cho lúc nghĩ rất nhanh, chưa bỏ.

### Đánh lại 159 chỗ ngoặt cũ bằng bản PR 76 (2027-01-02)

Các chỗ ngoặt lấy từ ván thua và hòa ngày 30/12, ngồi lại đúng ghế của mình, gặp đúng đối thủ cũ, luật thi đấu, 0,1 giây, mỗi chỗ một ván:

| Bản | Fairy-Stockfish, 72 chỗ | Engine đối chứng, 87 chỗ |
|---|---|---|
| Bản ngày 30/12, không kỹ năng | 2-17-53 | 0-8-79 |
| PR 76, không kỹ năng | 5-21-46 | 0-10-77 |
| Bản ngày 30/12, Kỳ Tiên | 5-11-56 | 1-7-79 |
| PR 76, Kỳ Tiên | 2-23-47 | 0-9-78 |

Khá lên ít: cộng lại 159 chỗ, số thua từ 132 còn 123. Đa số chỗ này đã thua thật trước đối thủ mạnh, nên phải sửa từ sớm hơn trong ván.

### Chia mạng theo số Xe của đối phương (đang thử, 2027-01-02)

Bốn bộ trọng số theo ô Tướng nhân ba theo số Xe đối phương còn lại, lúc đầu chép từ `r8`. Cùng bài học 38 triệu thế, hai vòng như các bản ở mục trên: sai số phần để
riêng 0,003063 (bốn bộ: 0,003118), đấu với bản bốn bộ 15.000 nút 126-276-98 (500 ván), 60.000 nút 39-130-31 (200 ván). Chỉ chậm hơn 3%. Hơn hẳn đầu vào "quân bị ngó"
ở chỗ gần như không mất thời gian.

### Mạng của đợt này

8.000 nút mỗi nước, khai cuộc ngẫu nhiên, đấu với mạng trong ứng dụng:

| Mạng | Học từ | Kết quả |
|---|---|---|
| n3 | Chỉ ván mới, ván dừng không tính là hòa | −27,9 ± 18,2 Elo |
| n4 | Dữ liệu cũ lẫn ván mới | +6,4 ± 17,1 (600 ván) |
| k4 | Như n4, chia bốn nhóm theo ô Tướng | **+12,7 ± 12,4 (1.200 ván)**, còn phải đấu ở thời gian thật |

### Cờ úp

Cùng cách nương tay và cùng năm mức, nhưng thang sức và điểm người chơi riêng. Đo bằng `cino-co-up climb`, sáu người
chơi giả, 8 lần 40 ván, từ ván 21: Dễ 70–78%, Vừa 58–64%, Khó 44–53%, Thích nghi 54–66%.

Phần gài (`co_up/play.rs`), 30.000 nút, thắng-hòa-thua:

| Bản | Gặp chính engine không gài | Gặp người 20% nước đi vội |
|---|---|---|
| Gài mọi lúc, 400 ván mỗi ô | 183-12-205 và 181-12-207 | 236-4-160; không gài 247-8-145 |
| Chỉ gài khi đối thủ mất trung bình 20 điểm mỗi nước, không tính lượt có quân vừa lật | 193-11-196 | 258-11-131; không gài 259-8-133 |
| Như trên, 24% ngân sách, kiểm lại kỹ hơn, 600 ván | | 356-12-232; không gài 352-16-232 |

Gặp người 40% nước vội: 417-14-169, không gài 411-16-173. Lần đo 200 ván trước đó (116 so với 101 thắng) là may.
Một bản thử cho 266-8-126 nhưng tính ra đã dùng quá ngân sách 24%, nên không tính.

#### Mạng chấm thế cho cờ úp (2026-12-31)

Trước đó engine cờ úp chỉ đếm giá quân. Có thêm bản cờ úp của engine đối chứng để đấu tập; nó thiếu tệp mạng nên chạy
bằng cách chấm viết tay. Mã nó theo GPL, nên chỉ đấu, không chép mã, điểm hay ván nào của nó. Thỉnh thoảng nó tự hỏng
giữa ván, `cino-co-up` mở lại rồi hỏi tiếp.

Vòng luyện: `dt-teach covered own <mạng> 5000 6000 <đợt> <tệp>` rồi `dt-teach covered fit <mạng mẹ> <mạng ra> 6 0.0003 0.9
<tệp>`. Mỗi đợt 6.000 ván chừng 4 phút với 4 nhân, ra 420.000 thế. Ngoài thế trước nước đi, mỗi nước lật còn cho một thế
"vừa lật, chưa biết quân gì", vì điểm của nước lật chính là trung bình các khả năng.

| Mạng | Học từ | Kết quả, thắng-hòa-thua |
|---|---|---|
| t1 | 1,8 triệu thế của bản tính giá quân | 0,1 giây, gặp bản tính giá quân: 74-5-41 |
| n2b | thêm 4,2 triệu thế của t1 | 20.000 nút, gặp t1: 179-12-109 |
| n3, `co-up-1e9a2190c556d4a7` | thêm 3,4 triệu thế của n2b | 20.000 nút, gặp n2b: 170-11-119 |

Học đợt mới từ mạng trước tốt hơn trộn lại cả đợt cũ (n3b, 162-9-129 trước n2b). Học lâu với kết quả ván chiếm 20% thì
mạng thuộc lòng: sai số trên phần để riêng tăng từ vòng hai, nên `fit` giữ vòng tốt nhất.

0,1 giây mỗi nước, 200 ván, một nhân:

| Bản | Gặp engine đối chứng cờ úp | Gặp bản trong ứng dụng |
|---|---|---|
| Bản trong ứng dụng | 78-6-116 | |
| Bản đó, có gài | 75-10-115 | |
| n2b | 113-8-79 | |
| n3 | 124-6-70 | 144-6-50 |
| n3, có gài | 119-6-75 | |

Bốn nhân gặp một nhân, cùng mạng, 80 ván: 45-4-31. Mức dùng hết sức giờ được nhiều nhân như cờ thường.

Bốn cách tìm mới (`late`, `futile`, `slope`, `hintless`) và mười hai cách đổi số cũ, 400 ván 20.000 nút mỗi cách trên
mạng t1: không cách nào ra ngoài sai số, trừ `blur=2` kém hẳn (165-28-207). Tất cả giữ như cũ.

Thang sức cờ úp đo lại vì cùng số nút giờ mạnh hơn. Neo vào thang cũ bằng bốn trận cùng nấc (0, 400, 800, 1.200), rồi nối
các nấc kề nhau. Người chơi giả vẫn dùng bản tính giá quân, 8 lần 40 ván, từ ván 21: Dễ 66–78%, Vừa 58–67%, Khó 46–51%,
Thích nghi 60–70%.

Các đợt sau n3 (chưa vào ứng dụng), 300 ván, 20.000 nút:

| Mạng | Học gì | Gặp | Thắng-hòa-thua |
| --- | --- | --- | --- |
| n4 | tám đợt tự đấu của n3 | n3 | 162-14-124 |
| n5x | tám đợt tự đấu của n4 | n4 | 151-19-130 |
| n5 | như n5x, thêm thế ở cuối đường tính của mọi lượt | n4 | **74-13-213** |

n5 hỏng vì lấy cả thế đang ăn quân dở: điểm của chúng là điểm sau khi ăn xong, mà mạng thì phải chấm lúc chưa ăn. `own` giờ chỉ giữ thế cuối
đường tính nào mà nước hay nhất không ăn quân (tham số thứ ba là số nút để chấm thế ấy). Đấu lại ở dưới, n7e.

#### Cách tìm và mạng thứ hai cho cờ úp (2027-01-01)

Cách tìm thêm bốn thứ, tất cả bật tắt được trong `Knobs` (`co_up/search.rs`):

- Bảng nhớ nước hay theo ô bị dọa, theo nước vừa đi và nước trước đó; bảng giữ lại giữa các nước của cùng ván.
- Bản đồ ô bị dọa (`view.rs`, `risks`), chỉ tính từ những gì ghế này thấy. Quân úp đi theo ô nó đứng, Sĩ và Tượng đã lật
  đi khắp bàn.
- Giảm độ sâu theo lôgarit, nhìn sâu hơn nước duy nhất giữ được thế, và sửa điểm tĩnh theo các lần tìm trước.
- Xếp dần nước thường, chỉ khi cần tới.

Chỉnh 19 con số ở 8.000 nút thì thắng 333-23-244 (600 ván, cùng số nút), nhưng ở 0,1 giây chỉ 164-7-129 rồi 201-8-191:
0,1 giây bằng chừng 270.000 nút, số chỉnh ở chỗ nông không dùng được ở chỗ sâu. Chỉnh lại 24 con số ở 50.000 nút,
4.000 bước thì được. Từ giờ cờ úp phải chỉnh ở 50.000 nút trở lên.

| Mạng | Học gì | Gặp | 8.000 nút, 600 ván, thắng-hòa-thua |
| --- | --- | --- | --- |
| n6 | từ n5x, cả bốn lượt tự đấu từ n2b tới n5x | n5x | 277-17-306 |
| n6f | như n6, thêm thế cuối đường tính đã yên | n6 | 256-33-311 |
| n7t, `co-up-aac762f749b462b7` | từ n5x, tám đợt tự đấu của n4 và bốn đợt của n5x, điểm chiếm 60%, giữ vòng đầu | | mạng của bản này |

Bản này (n7t và các số mới), một nhân, 0,1 giây mỗi nước:

| Gặp | Ván | Thắng-hòa-thua |
| --- | --- | --- |
| Bản trong ứng dụng (PR 72) | 400 | **223-15-162** |
| Engine đối chứng cờ úp | 200 | **136-2-62** (bản PR 72: 124-6-70) |

Các mức, người chơi giả, 8 lần 40 ván, từ ván 21, đo với thang sức mới (neo và nối như đợt trước): Dễ 71–80%, Vừa 57–63%, Khó 43–49%,
Thích nghi 62–68%.


## Báo cáo ngoài đã đọc

Các báo cáo học từ cờ vua, cờ vây và cờ Shogi (Cino gửi, 2026-12-28 tới 29) là điều cần kiểm, không phải kết quả
của mình. Những ý của chúng nằm ở bảng "Chưa đấu".

## Đang làm

- Mục tiêu gần: hơn bản đang có trong ứng dụng càng nhiều càng tốt, đo ở thời gian thật. Vượt engine đối
  chứng là đích dài hạn. Cino: mạnh trước, tối ưu sau.
- Mạng lớn hơn (nhiều lớp, nhóm theo ô Tướng) luyện lâu hơn, trên nhãn chấm sâu hơn.

## Cho người hoặc agent làm tiếp

Đo sức, theo thứ tự rẻ tới đắt:

```sh
T=tools/teach/target/release/dt-teach         # RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release
$T deep e1.txt 100000 mang.net                # điểm tĩnh lệch bao nhiêu, vài giây
$T exam 16000 the.txt fairy <engine> 40000 - -:razor=250   # từng nước, vài phút
$T trial moi.net - 8000 300 7 0               # tự đấu ở số nút cố định; đợt phải mới
$T trial moi.net - 100ms 200 8 0              # con số được phép báo cáo
$T duel - <tên engine> <tệp chạy> 100ms@wxf 50 70 van.tsv   # và lại với 100ms
$T duel - <tên engine> <tệp chạy> 100ms:800ms@wxf 20 71     # mình 800 ms, bên kia 100 ms
cino-trainer match moi.net cu.net 400 20000   # cổng nhận mạng, không được nới
```

Kiểm rằng tăng tốc không đổi kết quả: cùng số nút, cùng thế thì nước, điểm, độ sâu và số nút phải giống hệt
trước khi sửa. Dễ và Vừa dùng `Options::FIRST`, luôn phải giống `main`.

Việc tăng tốc đã hoãn, chưa làm:

- `[profile.release]` ở gốc: `lto = "thin"`, `codegen-units = 1` (chỉ bản web có). Đổi thời gian dựng trên CI.
- Sinh riêng nước bắt quân; bớt `has_legal_move` ở mỗi nút xét bắt quân.
- Ghi điểm tĩnh vào bảng; khóa bảng ngắn hơn để vừa nhiều hàng hơn.
- SIMD và nhiều luồng cần Cino quyết, vì đụng `forbid(unsafe_code)` và cách dùng máy của người chơi.

## Đợt đã dùng

`trial`: 1 tới 3, 9 tới 14 và các đợt SPSA. `duel`: 52 tới 55, 60, 70, 71.

## Công cụ mới

```sh
$T trial -:probe=150 - 8000 300 7 0          # bên mới, bên cũ, nút mỗi nước, số cặp, đợt, Elo mong đợi
$T spsa - late_slope=20,probe=20 8000 4000 1 spsa.log
$T speed - 100ms
```

`-` là mạng kèm engine. Elo mong đợi khác 0 thì trận dừng ngay khi đủ rõ (SPRT).
