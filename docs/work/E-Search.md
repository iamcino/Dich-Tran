# E · Search

**Nhánh đề xuất**  dt/e-search

**Phạm vi sở hữu**  crates/engine, tools/bench

## Bắt đầu độc lập

Theo Dich-Tran-Engine.md. Chia adapter, đánh giá và đo tốc độ. Làm E0 bằng mẫu, sau đó mới ghép minimax và alpha-beta.

## Bàn giao và tích hợp

Nhận Rules từ B, gửi best/info cho D và bộ đánh giá tham chiếu cho F.

## Điều kiện nghiệm thu

Log kết quả E0–E3, test hủy và stale, không cần NNUE để đấu máy. Báo riêng các thử nghiệm chưa chạy.

Đọc README.md ở gốc và contracts/README.md. Không sửa thư mục của đội khác. Khi cần đổi hợp đồng, gửi ví dụ đầu vào và đầu ra cho A trước khi ghép.
