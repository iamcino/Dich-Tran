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

## Đang làm

- Mục tiêu gần, Cino đồng ý 2026-12-28: hơn bản đang có trong ứng dụng càng nhiều càng tốt, đo ở
  thời gian thật. Vượt engine đối chứng là đích dài hạn.
- Thử kiểu mạng khác bằng `dt-teach lab`: nhiều lớp nhỏ phía sau, đầu vào theo ô Tướng, lớp ra theo
  quân mạnh. So sai số trên tệp cuối trước, rồi mới đổi mạng thật.
- Thử thêm từng số trong `tune.rs`, rồi chỉnh mọi số cùng lúc bằng `dt-teach spsa`.

## Công cụ mới

```sh
$T trial -:probe=150 - 8000 300 7 0          # bên mới, bên cũ, nút mỗi nước, số cặp, đợt, Elo mong đợi
$T spsa - late_slope=20,probe=20 8000 4000 1 spsa.log
$T speed - 100ms
```

`-` là mạng kèm engine. Elo mong đợi khác 0 thì trận dừng ngay khi đủ rõ (SPRT). Đợt đã dùng: 1, 2, 3.
