# Dịch Trận — Sở Hà Hán Giới | Điều phối v0.1

Đây là thiết kế và kế hoạch, chưa có bản chạy native. Phát hành đầu nhắm Windows x64, Rust + winit + wgpu, ưu tiên D3D12 và lõi vẽ Cino UI. Không cần tài khoản khi chơi máy. Tên Cino chỉ dùng cho công nghệ. Tên thư mục dưới đây là đề xuất cho repo mới.

## Giao ngay

Gửi cả thư mục cho mỗi đội. Đọc phiếu trong docs/work theo mã, rồi contracts/README.md. Mở tài liệu thiết kế trong gói bàn giao để xem màn hình. Tài nguyên và hình thiết kế nằm trong gói bàn giao riêng. Chạy node contracts/check.mjs từ thư mục này để kiểm tính nhất quán của ví dụ. Lệnh không kiểm chứng thuật toán Rust.

| Gói | Phạm vi | Công sức dự kiến | Làm ngay | Cần khi ghép |
|---|---|---:|---|---|
| A | Kiến trúc và hợp đồng | 7% | Khóa v1 | Chủ trì |
| B | Luật | 14% | Kiểm thử độc lập | A |
| C | Renderer, vật liệu | 17% | Bàn tĩnh | A, H |
| D | Host và SQLite | 14% | Ghi và phát lại mẫu | A, B |
| E | Engine tìm kiếm | 18% | Adapter, đánh giá | B, D |
| F | Trainer | 10% | Định dạng dữ liệu | B, E |
| G | MCP tùy chọn | 5% | Mô phỏng hai ghế | D |
| H | UX và Windows | 9% | UI dùng mẫu | C, D |
| I | QA và phát hành | 6% | Kịch bản và CI | Từng mốc |

Tỷ lệ là ước lượng công sức toàn dự án, không phải số người hoặc lịch cam kết. Nếu có bốn đội, ghép A+D+G, B+E, C+H, F+I. Người kiểm định mô hình cần độc lập với người huấn luyện khi quyết định phát hành. Với hai đội, giao đội engine B+E+F, đội ứng dụng A+C+D+G+H+I. Hoãn G và phần huấn luyện nặng của F đến sau ván đầu.

## Thứ tự ghép

1. M0 • A chốt cấu trúc và v1. Các đội cùng chạy mẫu DT01, I kiểm tra. Không phải chờ tạo repo để thiết kế và viết test riêng.
2. M1 • Ghép B vào D và C vào H đồng thời. Sau đó ghép D với H. Chơi hai người, lưu, đóng, mở và xem lại đúng. Đây là bản chạy đầu tiên, không phụ thuộc E/F/G.
3. M2 • Ghép E vào D. Song song G thử lại kết nối với D, F kiểm tra tệp kỳ phổ. Đấu máy offline đạt trước khi nhận tự đấu.
4. M3 • E+F kiểm định baseline và ứng viên. G+D+H chạy ván hai agent có khôi phục. Hai nhánh này độc lập. Chỉ nhập ván agent vào F sau khi cả hai đạt và người dùng bật.
5. M4 • I xác nhận bản sạch, không bật MCP hoặc tải mô hình mặc định. Tách công cụ huấn luyện và gói nâng cao khỏi phụ thuộc bắt buộc.

## Quy tắc phối hợp

Mỗi nhóm mở nhánh riêng, gửi PR nhỏ có bằng chứng theo phiếu. Chỉ A sửa Cargo.toml gốc, Cargo.lock và hợp đồng sau khi người tiêu thụ duyệt. Bất đồng về luật do B lập thế cờ tối thiểu để chủ sản phẩm quyết định. Mỗi ngày báo phần đã chạy, điều còn giả lập và phụ thuộc đang chờ. Không chấp nhận ảnh mẫu thay bằng chứng chạy thật.

Các quyết định cần xác nhận trước phát hành gồm bộ luật thi đấu nếu có, cấu hình máy đo, ngân sách huấn luyện và cách triển khai endpoint HTTPS cho cloud. Giai đoạn đầu dùng casual-v1, mạng tắt và dữ liệu cục bộ.

## M3/E4 theo phân công hai đội hiện hành

Xem [plan M3/E4](Dich-Tran-M3-E4.md). Cino đã chốt bổ sung Giải thế,
Học lời giải và engine đánh giá người chơi. Đội A: giao ước, workspace,
renderer, desktop, CI và QA. Đội B: Rules, Host, SQLite, Search/Trainer.
E4-T bổ sung solver/đối chiếu/đánh giá độc lập; E4-N NNUE tùy chọn và
nhánh G-MCP vẫn độc lập theo kế hoạch gốc. A1/B1 có thể chạy song song;
Host/engine API thật của B và test contract là tiền đề bật UI ở A2/A3.
