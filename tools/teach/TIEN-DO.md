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

## Đang làm

- Đợt 2: thử thêm từng thứ trên gói này: `single`, `probe`, `razor`, `no_hint`, `check_depth`,
  `late_captures`, `quiet_bad`, `deeper`, `margin`, `quiet_count`, `praise`.
- Rồi chỉnh mọi số cùng lúc bằng `dt-teach spsa`, và đo lại với engine đối chứng.

## Công cụ mới

```sh
$T trial -:probe=150 - 8000 300 7 0          # bên mới, bên cũ, nút mỗi nước, số cặp, đợt, Elo mong đợi
$T spsa - late_slope=20,probe=20 8000 4000 1 spsa.log
$T speed - 100ms
```

`-` là mạng kèm engine. Elo mong đợi khác 0 thì trận dừng ngay khi đủ rõ (SPRT). Đợt đã dùng: 1, 2.
