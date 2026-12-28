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

## Đang làm

- Mục tiêu gần, Cino đồng ý 2026-12-28: hơn bản đang có trong ứng dụng càng nhiều càng tốt, đo ở
  thời gian thật. Vượt engine đối chứng là đích dài hạn.
- Đo xem dữ liệu cũ lẫn bao nhiêu điểm chấm dở; nếu đáng kể thì tạo lại dữ liệu và luyện lại mạng.
- Thử thêm từng số trong `tune.rs`, rồi chỉnh mọi số cùng lúc bằng `dt-teach spsa`.

## Công cụ mới

```sh
$T trial -:probe=150 - 8000 300 7 0          # bên mới, bên cũ, nút mỗi nước, số cặp, đợt, Elo mong đợi
$T spsa - late_slope=20,probe=20 8000 4000 1 spsa.log
$T speed - 100ms
```

`-` là mạng kèm engine. Elo mong đợi khác 0 thì trận dừng ngay khi đủ rõ (SPRT). Đợt đã dùng: 1, 2, 3.
