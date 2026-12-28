# Giao cho đội triển khai — Dịch Trận Web Test (Full)
**Không tự cập nhật cotuong.cino.work từ agent này.** Đội VPS nhận gói cùng manifest SHA-256 và chốt chính sách trước triển khai. Bản này dành cho kiểm thử công khai, chưa tuyên bố SLA production.

## Cách chạy
- Linux x86_64, Node.js 24. Binary trong gói được build trên Linux; nếu hệ thống thiếu phiên bản glibc tương thích, build lại trên VPS từ **đúng commit trong release.json**, không lấy bản main khác.
- Đặt release riêng, giữ bản cũ để rollback frontend. Chạy hai tiến trình bằng tài khoản dịch vụ không có quyền root, đường dẫn dữ liệu tách khỏi release và thư mục web.
- Gói có `bin/cino-host`, `bin/dt-web-public`, `web-full/dist` cùng gateway và script ví dụ agent. `web-qa/dist` là bản tĩnh nhẹ nếu cần rollback về kiểm thử cũ; chọn **Full** để có Cờ úp, Cờ thế/hồ sơ và API cho agent.
- Kiểm `sha256sum -c SHA256SUMS` ở thư mục gói. Dùng hai root DB mới cho pilot hoặc sao lưu và kiểm migration DB hiện có; không chép DB thử từ gói.
- Full: `DT_WEB_ORIGIN=https://cotuong.cino.work DT_WEB_PORT=4174 DT_WEB_PUBLIC_INTAKE=0 node web-full/gateway.mjs "$PWD/bin/cino-host" /var/lib/dich-tran/guests "$PWD/web-full/dist"`
- Intake: cấu hình `DT_PUBLIC_BIND=127.0.0.1:8787`, `DT_PUBLIC_DB=/var/lib/dich-tran/intake.sqlite`, `DT_PUBLIC_ORIGIN=https://cotuong.cino.work`, `DT_PUBLIC_BUILDS=HEAD,WASM_SHA256,2` (HEAD/WASM lấy từ **đúng** `web-full/dist/build.json`); chạy `bin/dt-web-public serve`. Có thể thêm tuple bản tĩnh nếu được deploy cùng. Không mở cả hai port trực tiếp ra Internet.
- Reverse proxy HTTPS hiện có: `/api/v1/submissions` và `/api/v1/withdraw` tới intake 8787, còn static và `/api/session`, `/api/host` tới Full 4174. Không proxy health nội bộ ra public; strip Cookie/Authorization trước intake, giữ Origin. Rate limit per IP/burst ở proxy, giới hạn body 32 KiB, giới hạn tiến trình, quota disk và theo dõi 429/503. Chỉ bật `DT_WEB_PUBLIC_INTAKE=1` sau khi xác nhận validator v2, consent/withdraw, backup và allowlist mới chạy. Static QA v2 cần backend v2 trước khi bật nút gửi.
- Guest DB mặc định 30 ngày không hoạt động; giữ dữ liệu hết hạn (không xóa tự động) và có cap storage. Chỉ bật purge khi Cino chốt retention/notice/backup; xem README. Intake riêng tự nguyện, không nhận toàn bộ DB guest.
- Backend v2 migrate thêm game-hash tombstones; **không rollback về validator v1** sau migrate. Có thể rollback frontend cũ với backend v2. Nếu v2 lỗi, tắt intake, vẫn chơi bình thường; xem `deploy/web-public/README.md`.

## Người thật và agent cùng một kỳ đài
- Người thường dùng UI: Chơi nhanh/Đấu máy/Đấu tại chỗ/Cờ úp/Cờ thế. Máy server thực thi luật, engine, đồng hồ, rev. Agent có thể chơi qua UI (tab hiện sẵn) hoặc Full API: `POST /api/session` lấy cookie riêng; `POST /api/host` create/get_state/move/engine_move/history. `snapshot.legal` là danh sách nước hợp lệ; gửi `expected_rev`, `request_id` mới theo mỗi lệnh, không tự đẩy state; retry key cũ cho cùng lệnh.
- Ví dụ `node web-full/agent-play.mjs https://cotuong.cino.work` (không gửi dữ liệu). Có `--both` để agent lựa hai bên cùng thiết bị, không phải đấu mạng đa người. `--contribute --consent` chỉ dùng khi chủ phiên **đã chọn đồng ý**; khi `--both` cần cả `--consent-both`. Đây là policy mẫu random, thay chooseMove bằng agent thật. Không chạy flood test trên site công khai; không né 429/503.
- Chỉ kỳ phổ ván thường, khai cuộc chuẩn, pace standard, kết thúc tự nhiên, luật hợp lệ được đóng góp. Không thu quân úp, hồ sơ, DB, cookie, tên, thời gian/đồng hồ hay lời giải. Hai người tại chỗ phải đồng ý cả hai.
- v2 khai báo từng bên: `human`, `agent`, `assisted`, `native_engine`. Đây là **tự khai**, không phải xác minh người thật. Native engine đúng ghế; v1 cũ giữ provenance unknown, đừng gán human. Một ván trùng không nhận biên nhận mới. Kỳ phổ do agent chơi không làm tăng rank người thật giả tạo.
- Bộ dữ liệu cho B: export v2, quarantine, kiểm lại replay + version và nguồn; `meta.game_hash` để xử lý trùng/thu hồi, khóa nguồn self_declared vs unknown, dùng `revoked_game_hashes` trước nhập và giữ tombstones. Nếu manifest báo legacy revocations không ánh xạ được, cách ly export cũ bị ảnh hưởng, không đoán/xem là hợp lệ. Không tự train/promote model trên VPS. Đội B quyết định tỷ trọng human/assisted/agent, đánh giá held-out trước promote.

## Gate trước chuyển traffic
1. Smoke cả trang và API từ loopback; từ domain HTTPS kiểm session riêng, consent mặc định tắt, actual audio sau gesture, mobile 320/390.
2. Agent chơi tới ván kết thúc, thử nguồn agent; người thường chơi, thử nguồn human, hai bên consent; xác nhận v2 chỉ xuất khi explicit consent. Verify duplicate, revoke, không có cookie trong intake.
3. Test load nhỏ 8 guest/4 Host, quan sát 503/cap/idle recycle; benchmark VPS của đội với giới hạn phù hợp, không giả năng lực production từ máy phát triển.
4. Giữ rollback release và kiểm CI theo SHA chính xác; không tự merge owner.
