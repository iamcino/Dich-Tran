# Dịch Trận M1 · desktop
Ứng dụng Windows x64, Rust/winit/wgpu. Không có tài khoản, listener mạng,
Python hay Agent runtime. SQLite được đóng cùng EXE. Ứng dụng dùng Cino
UI core cho quân sứ, thẻ sơn mài, hốc đồng hồ và nút; glyph truyền thống
được đóng cùng ứng dụng và có bản quyền OFL trong gói.

Mở EXE, chọn thời gian và luật, bắt đầu. Ván đang lưu tự mở lại khi chạy
lần sau, Host tạm dừng ván trước khi nhận nước. CXA 2020 có các lựa
chọn tiêu chuẩn, nhanh và chớp; tối đa 15 phút cơ bản mỗi bên được Host
xử theo luật cờ nhanh. WXF/CXA không cho đi lại. Đổi men quân và đảo
hướng xem không thay luật hay mã tọa độ.

Chọn/quân và đích hoặc kéo thả, dùng Tab tới các nút, phím mũi tên chọn
giao điểm, Enter đi, F đảo bàn, P dừng/tiếp tục, U đi lại, PgUp/PgDn xem
kỳ phổ và Home về trực tiếp. Khi xem lại không gửi ý định đi quân. Xin
thua có xác nhận. Host là nguồn duy nhất của rev, luật và đồng hồ.

Cơ sở dữ liệu mặc định ở LocalAppData/Dich-Tran/games.sqlite3. Để test
trong thư mục riêng: `Dich-Tran.exe --db <file>`. Không sửa/cài app khác.
Thoát bình thường làm Host pause các ván active; thu nhỏ cửa sổ không
tắt Host. Ngắt đột ngột được xử lý khi mở lại.

Các bài test model thực chạy Host/SQLite và kỳ phổ DT01, nhưng không thay
nghiệm thu UI trên desktop Windows thật. Kiểm tra DPI và GPU theo phiếu
M1, ghi rõ backend/OS/GPU/commit với video và timing.

Cino UI 0.20.4, draw, [commit cc66cef](https://github.com/iamcino/Cino-UI/commit/cc66ceff6c6e8f2863aab73064adcd9a29209979).
Cargo của desktop và renderer cùng pin này. Font UI Thư Tịch Medium/SemiBold,
Charm cho tiêu đề mực, chữ số đồng hồ và glyph Hán Khải được đóng cùng
ứng dụng theo giấy phép OFL tương ứng; không tải font từ mạng. Nếu cần đo chi phí CPU đến present trong lần test, đặt
DT_FRAME_LOG là đường dẫn tệp CSV của phiên test, chỉ ghi thời gian,
trạng thái kéo/present và kích thước cửa sổ; không ghi nước đi.
`cpu_submit_us` đo chi phí CPU tới lời gọi submit/present, không đo GPU
hoàn tất hoặc thời điểm khung hình thực sự xuất hiện trên màn hình.
Đo idle khi ván tạm dừng/không tính giờ riêng với ván đang tính giờ;
đồng hồ thay đổi mỗi giây có thể làm redraw khi không có thao tác.


## Cờ chấp và cờ thế

Bấm kiểu ván trên trang bắt đầu. Chọn khai cuộc chuẩn, chấp quân, chấp
nước hoặc nhập FEN. Chấp quân chọn bên chấp, lượt đi đầu; bấm quân trên
bàn để bỏ và bấm dấu + để khôi phục, không bỏ được Tướng hoặc quân đối
phương. Chấp nước chọn 2 hoặc 3, chọn quân rồi bấm đích hoặc kéo thả;
đích hợp lệ hiện ngay, có thể lùi từng nước. Ô tọa độ là cách nhập phụ.
Sau khi đủ nước chấp, Đen đi ở ply 0; chưa đủ thì không áp dụng.
FEN nhận bản văn vị trí và lượt; không nhập lịch sử, đồng hồ, bộ đếm.
Trên Windows, bấm ô nhập rồi Ctrl+V để dán văn bản; Ctrl+A chọn tất cả,
Backspace xóa. Áp dụng kiểm tra thế, không tạo ván cho tới khi bấm Bắt đầu.
Host là nguồn xác nhận cuối cùng; giao diện không sửa luật hay journal.
Đấu lại lấy đúng thế gốc và lượt đầu đã lưu của ván, kể cả sau mở lại.

Mục tiêu của ván FEN tự nhập không phải kết quả Cờ thế đã được chấm.
Không hiển thị trạng thái đã giải giả; kết thúc ván vẫn theo bộ luật chọn.

## Đấu máy và Cờ thế

Chơi nhanh dùng thiết lập đấu máy gần nhất; chọn bên, độ khó và đồng hồ
trong Đấu máy. Dễ, Vừa, Khó và Thích nghi đều chỉnh sức theo điểm luyện tập
với máy, do Host tính; Kỳ Tiên luôn dùng hết sức. Màn hình ghi một câu
cho mức đang chọn và điểm của người chơi, không gọi đó là Elo. Ván WXF/CXA tính giờ giữa hai danh
tính khác nhau không tự tạm dừng. Đề nghị hòa/gợi ý/nước máy chịu kiểm
tra của Host.

Cờ thế dùng kho và lượt giải do Host lưu; tự giải, xin gợi ý, xem lời giải
khi người chơi xác nhận, nộp và thử lại. Báo cáo/kết quả/hồ sơ lấy từ
Host và engine, không chấm điểm bằng giao diện. Không đồng nhất luyện
thế đã tiết lộ với tự giải; xem lại không tăng điểm lần nữa. Cần nghiệm
thu thật các luồng này, không chỉ ảnh render hoặc CI.


## Đề nghị hòa

Bấm Đề nghị hòa cạnh đồng hồ; bên đến lượt đề nghị riêng, bên còn lại
chọn đồng ý hoặc từ chối trong hộp xác nhận. Lời chờ hiển thị theo
`MatchState.draw_offer`, cả khi mở lại ván đang dừng. Chỉ tiếp tục ván
mới trả lời được (không tự resume). UI xác nhận đúng lời chờ và rev đang
hiển thị, không tự retry khi Host trả stale_rev. Xem kỳ phổ không gửi lệnh.
WXF không cho một bên đề nghị hai lần liền; CXA giới hạn 25 hiệp đầu
khai cuộc và số lần đề nghị. Host xác nhận cuối cùng.

Bản tích hợp PR 14 nâng schema DB; không dùng lại tệp đã nâng cấp với
bản PR 9. Khi kiểm thử dùng `--db` đường dẫn riêng. Ván cũ replay theo
edition đã lưu. Windows CI và kiểm thử desktop thật là hai cổng riêng.


## Biến thể cờ úp (trên máy này)

Chọn Cờ úp trong bộ luật trên trang chủ để chơi hai người cùng máy, từ thế
chuẩn. Host chịu trách nhiệm nước hợp lệ, bốc quân và lưu SQLite; với
hai người, desktop chỉ nhận projection công khai dù cùng một danh tính giữ hai ghế.
Nút “Đổi: đấu máy” chuyển sang đấu với máy, chọn bên và một trong năm mức như cờ thường.
Mức Thích nghi đi theo điểm cờ úp, tính riêng với điểm cờ thường.
Khi đó desktop chỉ nhận góc nhìn của ghế người chơi, và máy chỉ nhận góc nhìn
của ghế máy, nên không bên nào biết hơn luật cho phép.
Quân úp không có chữ chỉ danh tính; sau nước được commit mới xuất hiện mặt
lật (giảm chuyển động: hiện ngay) và âm/lời thông báo phù hợp. Có xem kỳ phổ,
đảo bàn, đồng hồ, tạm dừng/tiếp tục, xin thua, tái đấu; không chấp quân/nước,
không đi lại, không đề nghị hòa tùy ý. Số “chưa rõ” tính cả quân bị ăn úp chưa
được công khai; khi xem lại chỉ hiển thị bàn theo số nước đã chọn.

Kiểm thử headless App dùng thật Host/SQLite và các pha hình ảnh; đặt
`DT_CO_UP_EVIDENCE_DIR` để lưu ảnh bằng test
`co_up_app_real_host_board_flip_review_accessibility_and_reopen`.
Ảnh render và CI không thay nghiệm thu native Windows/AccessKit trên máy thật.
