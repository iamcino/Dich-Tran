# D · Host

**Nhánh đề xuất**  dt/d-host

**Phạm vi sở hữu**  crates/host, crates/storage, migrations

## Bắt đầu độc lập

Làm cino-host headless, SQLite WAL, giao dịch lưu sự kiện và biên nhận cùng snapshot. Dùng DT01 giả lập. Mọi ghi đi qua một hàng đợi trên mỗi ván.

## Bàn giao và tích hợp

Gọi B kiểm luật, E suy nghĩ ngoài khóa ghi. Cấp API cục bộ cho H và G. Phục hồi từ log, dừng ván chưa hoàn tất khi khởi động lại.

## Điều kiện nghiệm thu

Tắt đột ngột trước commit thì giữ rev cũ, sau commit trước phản hồi thì lệnh gửi lại không tăng ply. Thử hết đĩa, mất điện giả lập, di trú bản cũ, từ chối hai lệnh cùng rev.

Đọc README.md ở gốc và contracts/README.md. Không sửa thư mục của đội khác. Khi cần đổi hợp đồng, gửi ví dụ đầu vào và đầu ra cho A trước khi ghép.
