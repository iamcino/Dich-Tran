# I · QA

**Nhánh đề xuất**  dt/i-qa

**Phạm vi sở hữu**  tests/integration, ci, packaging

## Bắt đầu độc lập

Dựng CI build/test x64, chạy kiểm tra mẫu, lập checklist bàn phím, DPI, tắt mạng, lỗi ổ đĩa, mất kết nối.

## Bàn giao và tích hợp

Đo từng bản ghép M1–M4. Tách thử nghiệm hệ thống và kiểm định sức mạnh.

## Điều kiện nghiệm thu

Máy Windows sạch chơi được khi không có Python, agent hay GPU rời. Xác nhận mặc định không có listener mạng, ICO đúng nhiều DPI, không hồi quy sau phục hồi. Ghi OS/GPU/commit, log, ảnh và danh sách lỗi còn mở.

Đọc README.md ở gốc và contracts/README.md. Không sửa thư mục của đội khác. Khi cần đổi hợp đồng, gửi ví dụ đầu vào và đầu ra cho A trước khi ghép.
