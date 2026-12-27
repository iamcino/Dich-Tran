# Cờ úp · co-up-v1, ảnh trạng thái v2

Đội A thống nhất theo đề xuất đội B gửi 27/12/2026. Đây là giao ước riêng,
không phải tuyên bố cờ úp đã chơi được. M1 ván thường vẫn lưu và dùng
Snapshot/Board/Ruleset v1 nguyên vẹn. Không nới giới hạn -7..7 của Board v1.

## Quyết định

- CoUpSnapshot: v=2, ruleset co-up-v1; CoUpBoard chỉ ở v2 nhận
  ±8 cho quân úp Đỏ/Xanh (Đen). Tướng không úp.
- Ván thường và cờ úp gửi Move v1, match_id/rev/request_id như cũ. Receipt
  v1 không ghi quân lật/ăn. Chỉ ảnh trạng thái và lịch sử theo người xem
  dùng v2. Cờ chấp/cờ thế cờ úp chưa nằm trong phạm vi này.
- Đỏ đi trước. Hai bên 15 quân không biết danh tính trên 15 ô gốc; Tướng
  ngửa. Quân úp đi như vị trí gốc rồi lật; quân đã ngửa đi theo quân thật,
  Sĩ/Tượng ra ngoài cung/qua sông theo luật B đề xuất. Tốt giữ quy tắc
  trước/sau sông. B giữ toàn quyền sinh nước, check và phán định.
- Lặp lần 3: một bên chiếu xuyên suốt, bên kia không thì bên chiếu thua;
  còn lại hòa. Không xử riêng đuổi dai v1. 120 ply không ăn hòa, lật
  không reset bộ đếm. Chỉ hai Tướng thì hòa. Các lý do terminal đã dùng:
  checkmate, no_moves, timeout, resign, perpetual_check (thắng một bên);
  repetition, no_capture, no_winning_chance (draw). WXF/CXA không áp cho
  cờ úp. Chưa mở thỏa thuận hòa nếu B chưa chốt thêm quy tắc.

## Trạng thái được chiếu

Dùng module dt_protocol::co_up: CoUpSnapshot, CoUpHistory, CoUpPly,
CoUpCapture, CoUpBoard, Viewer, CoUpQuery, V2. Fixture
co-up-views.json ghi cả ba view Cờ úp CU01 của cùng rev/ply. Mã ô dùng
dấu đỏ/dương, xanh/âm. Ô úp ±8, trống 0; 1..7 như cờ thường.

- Snapshot có match_id, rev, ply, status, turn, board, legal, check,
  ruleset, viewer, plies, unseen, winner/reason khi kết thúc.
- viewer: red, black, public. plies thay history: move, revealed
  khi quân úp tự đi, captured{was_dark,piece?} khi ăn. Mã revealed là
  quân đã lật (2..7 và cùng dấu bên đi), captured là quân bị ăn có
  dấu đối phương. Quân đã ngửa bị ăn luôn hiện mã.
- Khi quân úp bị ăn trước kết thúc, chỉ bên đi nước đó nhận
  captured.piece; bên mất quân và public không nhận trường này. Khi
  finished, mọi view biết các quân **đã bốc/lật/ăn**; quân chưa bốc
  vẫn ±8. Không sinh giả danh tính quân chưa bốc sau kết thúc.
- unseen là sự không biết của người xem, **không phải túi thật của Host**.
  Mỗi bên bắt đầu [2,2,2,2,2,5] theo Sĩ,Tượng,Mã,Xe,Pháo,Tốt. Trừ
  đúng loại mỗi khi người xem biết quân lật hoặc quân úp bị ăn. Quân
  đã lật rồi bị ăn không trừ lần nữa. Từng loại phải hợp lệ và tổng
  bằng ô úp còn trên bàn + quân úp mất nhưng chưa rõ.
- v2 validator tái lập **hình thức** plies từ khai cuộc công khai:
  bên đi, lật đúng lúc, loại quân có giới hạn, captured đúng nguồn,
  không lộ danh tính, board/turn/rev/unseen khớp. Không thay thuật toán B
  xác nhận luật hình học, check và danh sách legal đầy đủ.

## Host mới: xác thực trước khi chiếu

CoUpQuery::View / ViewHistory / ViewSubscribe dùng API riêng. Tham số
viewer ở request chỉ là yêu cầu, không phải quyền. Host gán Viewer theo
danh tính phiên đã xác thực và ghế, người xem ngoài ghế luôn public.
Một danh tính giữ hai ghế mặc định public. Trên một màn hình chơi hai
người **không** có nút xem riêng quân ăn; cân nhắc màn che bàn giao lượt
riêng sau này. Engine/agent và hint của một ghế chỉ được view ghế đó.

- Host giữ journal bí mật riêng; API v1 state/history/subscribe phải
  từ chối ván cờ úp. Dùng CoUpSnapshot::project(meta, resolved_viewer,
  private_resolved_plies) trong Host, tuyệt đối không serialize nguồn.
  Hàm bắt buộc nguồn chứa mã mọi quân đã bốc khi ăn, loại thông tin
  không được biết trước khi tính unseen. Không dùng tham số viewer
  từ client trực tiếp thay cho resolved_viewer được xác thực.
- view_history trả CoUpHistory từ snapshot đã lọc (history_view());
  không trả raw journal. view_subscribe gửi snapshot v2 đã lọc tại rev
  mới (có thể tối ưu delta sau khi có giao ước mới). Lượt xem lại ở vị
  trí n dựng từ plies đã lọc, không đọc bí mật. Khi finished, lần
  chiếu mới cập nhật những capture đã biết.
- Cache/lưu đệm phải khóa theo match_id, rev, viewer và principal/phiên.
  Không giữ view riêng khi chuyển public/đổi ghế/thoát ván. Không đặt
  dữ kiện bí mật trong lỗi, telemetry, log UI, biên nhận, âm thanh, tên
  ảnh hay accessibility. Không lấy cache view bên ăn cho bên mất.
- legal/check phải chỉ phụ thuộc thông tin công khai; kiểm cả Sĩ/Tượng
  đã lật theo B. Không phát hiện hoặc báo hòa/thua dựa trên một bí mật
  không thuộc view. Repetition key của variant thống nhất với B, không
  tiết lộ ánh xạ úp qua mã hash công khai.
- Undo không được phép đi qua nước lật hoặc ăn úp; mọi view trước/sau
  phải không quên điều công khai đã thấy. Undo hợp lệ ghi rev mới.

## Bốc ngẫu nhiên và lưu bền

Chọn bốc đều khi lật hoặc ăn úp, không xếp sẵn quân thật theo ô. Host
dùng nguồn ngẫu nhiên hệ thống và lấy mẫu không thiên lệch từ multiset.
Lưu kết quả bốc, state, event, receipt cùng một transaction; không trả
lời trước commit. Retry cùng request_id trả receipt cũ, không bốc lại;
crash sau commit phải replay cùng kết quả đã bốc. Lỗi trước commit không
xuất dữ liệu quân. Dữ liệu còn úp không có danh tính riêng theo ô; không
thể xem lại bản xáo chính xác chưa được bốc. File DB trên máy chung
chứa journal riêng của các quân **đã** bốc, không phải biên bảo mật trước
người có quyền đọc file. Seed tất định chỉ dùng test, không ghi seed cho
người chơi thật.

## Cổng kiểm tra

Test A crates/protocol/tests/co_up.rs và Node fixture: roundtrip ba
view, v1 vẫn từ chối v2/±8, per-type conservation, replay hình thức,
hai thế khác tên quân úp bị ăn cho red/public giống byte ở snapshot,
history, subscribe sample, receipt không lộ; viewer được phép nhận khác,
finished chỉ lộ quân đã bốc. Đây là test **projection**, không thay B
test Host thật.

B cần test auth/đổi view, replay/crash SQLite, duplicate/stale request,
mọi endpoint và log không lộ dữ kiện, legal/check bất biến theo bí mật,
phân bố lấy mẫu, luật lặp/chiếu/dừng. A sẽ làm quân úp/flip animation,
khay ăn và review từ plies khi hợp đồng và Host thật sẵn sàng. Không
cắm dữ liệu giả hoặc mở game cờ úp trước khi B hoàn thành và nghiệm thu.
