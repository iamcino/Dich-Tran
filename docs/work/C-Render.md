# C · Render

**Nhánh đề xuất**  dt/c-render

**Phạm vi sở hữu**  crates/render, assets/materials

## Bắt đầu độc lập

Vẽ lưới, 32 quân, bóng, viền chọn và dấu đích từ rev 0. Dùng cache cho lớp tĩnh. Đọc docs/core.md, themes/porcelain/theory.md của iamcino/Cino-UI.

## Bàn giao và tích hợp

Xuất BoardView, phép đổi giao điểm sang tọa độ và ngược lại cho H. Thử dùng chung GPU, nếu không được thì đo chi phí tạo texture từ CPU. Không fork thư viện chỉ để đổi màu.

## Điều kiện nghiệm thu

Ảnh 100/125/150/175/200/300% DPI, không cắt quân. Kiểm đủ 90 giao điểm cả hai chiều. Nộp thời gian khung hình p50/p95 khi kéo và mức dùng GPU lúc đứng yên.

Đọc README.md ở gốc và contracts/README.md. Không sửa thư mục của đội khác. Khi cần đổi hợp đồng, gửi ví dụ đầu vào và đầu ra cho A trước khi ghép.
