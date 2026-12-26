# G · Agent

**Nhánh đề xuất**  dt/g-agent

**Phạm vi sở hữu**  crates/mcp, tests/agent

## Bắt đầu độc lập

Mô phỏng hai client độc lập. Tạo công cụ list_pending_matches, resume_match, get_state, make_move, wait_for_turn. Chờ có hạn, hết hạn chỉ trả trạng thái.

## Bàn giao và tích hợp

Dùng API D. Mặc định tắt, không mở cổng. Khi bật dùng endpoint HTTPS có xác thực, danh tính bền vững tách khỏi phiên MCP. Xác minh tương thích Muse trước khi công bố. Không gắn nhà cung cấp cố định.

## Điều kiện nghiệm thu

Giới hạn hai ghế, người xem chỉ đọc. Mô phỏng mất tín hiệu 90 giây có thể đổi, dừng cả hai đồng hồ. Reset cả hai runtime, đăng nhập lại đúng ghế, nối tiếp rev 6. Không tự thay người hoặc xử thua. Không ghi bí mật vào log.

Đọc README.md ở gốc và contracts/README.md. Không sửa thư mục của đội khác. Khi cần đổi hợp đồng, gửi ví dụ đầu vào và đầu ra cho A trước khi ghép.
