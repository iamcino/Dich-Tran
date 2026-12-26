# dt-host

Phần Host của Dịch Trận, do đội D phụ trách. Hiện chỉ có đồng hồ ván đấu. Chưa có hàng đợi lệnh, SQLite hay API cho H và G.

## Loại thời gian

| Loại | Hằng số | Mỗi bên | Cộng mỗi nước |
|---|---|---:|---:|
| Tiêu chuẩn | `TimeControl::STANDARD` | 60 phút | 30 giây |
| Cờ nhanh | `TimeControl::RAPID` | 10 phút | 5 giây |
| Cờ chớp | `TimeControl::BLITZ` | 5 phút | 3 giây |

Ba mốc lấy từ tài liệu của WXF: [giải vô địch thế giới lần 19](https://www.wxf-xiangqi.org/images/2025wxf_shanghai/19th_WXF__World_Xiangqi_Championship_Regulations.pdf), [giải cờ nhanh lần 3](https://www.wxf-xiangqi.org/images/2025wxf_shanghai/19th_WXF__3rd_World_Open_Rapid_Tournament_Regulation.pdf) và [ván phụ cờ chớp](https://www.wxf-xiangqi.org/images/2025wxf_shanghai/19th_supplementary__rules19_.pdf). Giải trong nước có thể dùng mốc khác, khi đó tạo `TimeControl` riêng. Ván không tính giờ thì không tạo `Clock`.

Luật đi quân và mã `ruleset` không đổi theo loại thời gian.

## Dùng

```rust
let mut clock = Clock::new(TimeControl::BLITZ, Side::Red);
clock.start(now)?;                  // bắt đầu ván, hoặc tiếp tục
clock.press(now)?;                  // vừa đi xong: trừ giờ, cộng giây, chuyển lượt
clock.stop(now)?;                   // tạm dừng hoặc hết ván
clock.set_turn(Side::Red, now)?;    // sau khi hoãn nước
let saved = clock.save(now);        // ghi cùng giao dịch của ván
let clock = Clock::from(saved);     // đọc lên, luôn đang dừng
```

- Lấy `now` một lần khi lệnh đến Host, trước khi kiểm luật và ghi đĩa, rồi dùng cho mọi bước của lệnh đó.
- Hẹn giờ theo `deadline()`. Khi hẹn đến hoặc khi có lệnh, gọi `timed_out(now)` trước rồi mới xét nước đi.
- `Clock` là `Copy`: sửa trên bản sao, ghi giao dịch xong mới thay bản đang dùng.

## Quy ước

1. Hết giờ là thua, kể cả khi đối phương không còn quân tấn công. `reason` đề xuất là `timeout`, đội A chưa chốt.
2. Nước đến đúng lúc hết giờ bị tính là trễ và không được cộng giây.
3. Tạm dừng thì cả hai đồng hồ dừng.
4. Hoãn nước không trả lại giờ đã dùng.

## M1 · vòng đời ván cục bộ

`MatchHost<J>` sở hữu bàn, đồng hồ, ghế, rev, biên nhận và quyền hoàn tác.
`Journal` là biên ghi nguyên tử: chỉ sau khi append thành công mới đổi trạng
thái sống. `MemoryJournal` dùng cho kiểm thử Host độc lập, chưa phải SQLite.
`MatchActor` chạy một hàng đợi riêng cho mỗi ván, hẹn deadline kể cả khi UI
không thao tác. UI đọc Snapshot từ Host và không tự cấp rev.
`restore` phát lại sự kiện, đối chiếu snapshot/đồng hồ/biên nhận và ghi sự
kiện Recovered để tạm dừng ván đang chơi trước khi nhận lệnh mới.

DT01 kiểm trực tiếp board, lượt, history, status, check và legal do Rules
sinh ra ở cả 7 trạng thái. Mẫu rev 5 có reason agent_offline (từ mẫu có
agent); M1 tạm dừng thủ công, không gán lý do agent giả.

`cargo +1.95.0 test --locked -p dt-host` kiểm h2e2, DT01, gửi trùng,
sai quyền/lượt/rev, timeout đúng ranh giới, hàng đợi thật, undo không hoàn
giờ, phục hồi và lỗi ghi mô phỏng. Lỗi ghi được trả riêng ở HostError, không
phát snapshot chưa commit và không mở rộng ErrorCode JSON v1.
