# Giao ước đề xuất A → B: mục tiêu cờ thế

PR 13 đưa thế bắt đầu qua `Setup::starting_from`, rồi lưu bàn và lượt đã
xác nhận. FEN nhập là thế mới (ply 0, bộ đếm mới), không phải kỳ phổ hoặc
khôi phục ván cũ. Mục tiêu giải thế là một dữ kiện của ván, không phải một
bộ luật mới và không suy ra từ FEN.

## Metadata bền vững

Đề xuất trường tùy chọn `puzzle_goal` trong Setup/match metadata của Host:

| Giá trị | Hiển thị |
| --- | --- |
| Không có trường | Ván thế tự do, không chấm giải |
| `red_win` | Đỏ thắng |
| `draw` | Đỏ hòa |

Chỉ đặt khi tạo ván thế có mục tiêu. Các ván hiện hữu thiếu trường giữ
nguyên hành vi; không đổi Snapshot v1 hoặc lý do kết thúc ván. Host lưu
cùng setup, giữ qua mở lại và replay; đấu lại giữ metadata của thế gốc.
Không giả lập bằng nhãn UI hoặc lưu trong lựa chọn tạm thời.

## Chấm và hiển thị

- Host tiếp tục áp dụng ruleset thực tế và trả winner/reason chính thức.
- Kết quả mục tiêu là metadata đánh giá riêng, chỉ tính khi ván kết thúc.
  Hành động xin thua và hết giờ không đủ để tuyên bố đã giải thế cờ.
- Xác định rõ các lý do hòa thi đấu, thỏa thuận hòa và khả năng thắng theo
  luật trong giao ước trước khi bật chấm tự động; B đề xuất kiểm chứng.
- A chỉ hiển thị/chấm mục tiêu sau khi B lưu trường thật và có test
  round-trip, mở lại, replay, đấu lại; không thêm bộ chấm giả trong PR này.

Đây là đề xuất tích hợp, chưa phải trường mà Host hiện chấp nhận.

## M3 / E4-T

Xem [giao ước puzzle-v1](../contracts/puzzles-v1.md) và
[analysis-v1](../contracts/analysis-v1.md) của A1: metadata goal/attempt lưu
bền ngoài Snapshot, Tự giải và Học lời giải tách projection, phân tích sau
submit/finished. Các kiểu và fixture đang chờ B triển khai, không phải chế
độ đã chạy.
