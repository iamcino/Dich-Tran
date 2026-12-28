# dt-web-public

Nhận kỳ phổ đóng góp tự nguyện từ bản web Dịch Trận, phát lại bằng
`dt-rules` cùng commit, lưu SQLite riêng ở trạng thái `quarantine`.
Crate độc lập, không vào workspace desktop, `Cargo.lock` riêng.
Binary một file Linux x86_64, HTTP bằng `std::net::TcpListener`,
không framework, không cookie, không CORS.

## Endpoint

- `POST /api/v1/submissions`: giao ước `dt-public-game-v1`, header
  `Idempotency-Key` là mã biên nhận ngẫu nhiên >= 128 bit do client sinh.
  201 accepted; retry cùng khóa cùng payload 200; trùng ván khác khóa
  200 `already_exists`; dùng lại khóa khác payload 409; 400 cấu trúc;
  403 origin/policy; 413 body quá 32 KiB; 422 phát lại không hợp lệ;
  429 quota; 503 quá tải hoặc DB lỗi.
- `POST /api/v1/withdraw`: body JSON `{"receipt":"<mã biên nhận>"}`,
  xóa record; đã export thì ghi revoke hash.
- `GET /healthz`: chỉ loopback, Caddy không proxy ra public.

Kiểm `Origin` đúng domain cấu hình, cùng origin. Body tối đa 32 KiB,
không nén, unknown/duplicate key bị từ chối, mã trả chung không phản
chiếu dữ liệu.

## Bảo mật dữ liệu

Chỉ lưu payload kỳ phổ đã đồng ý, `reason`, bản validator, ngày UTC.
Không IP, User-Agent, referrer, cookie hay giờ chính xác trong DB/log.
Biên nhận chỉ lưu hash. Reject chỉ tăng counter theo mã.
Giới hạn: token bucket toàn cục 60/phút burst 20, trần 5.000/ngày,
DB 250 MB, tối đa 2 replay song song, hàng chờ 16.
Giữ tối đa 90 ngày.

## Chạy

```sh
cp .env.example .env   # điền giá trị thật trên máy chủ, không commit
set -a; . ./.env; set +a
./dt-web-public serve
```

Biến môi trường:

- `DT_PUBLIC_BIND`: mặc định `127.0.0.1:8787` (sau Caddy).
- `DT_PUBLIC_DB`: đường dẫn SQLite riêng.
- `DT_PUBLIC_ORIGIN`: origin duy nhất được nhận, ví dụ
  `https://cotuong.cino.work`.
- `DT_PUBLIC_BUILDS`: allowlist tuple cách nhau `;`, mỗi tuple
  `head,wasm_sha256,rules_edition` lấy từ `build.json` của bản web
  đang phục vụ. Ngoài allowlist bị từ chối 403. Khi deploy bản web mới,
  thêm tuple mới trước, giữ tuple cũ một thời gian rồi mới gỡ.

## Export và purge (timer trên máy chủ)

```sh
./dt-web-public export --out /var/lib/dt-public/export.ndjson
./dt-web-public purge
```

Export ghi NDJSON (payload + meta reason/validator/ngày/trạng thái,
không receipt/IP/UA/giờ chính xác) và `export.manifest.json` kèm
SHA256 cùng danh sách revoke hash. Purge xóa record và revocation
quá 90 ngày; đặt timer hằng ngày.

## Rollback

Binary không giữ trạng thái ngoài SQLite: rollback là chạy lại binary
cũ với cùng env và DB. Schema chỉ thêm bảng, bản cũ đọc được DB mới.
Muốn dừng nhận đóng góp ngay: gỡ route `/api/v1/*` khỏi Caddy hoặc
dừng service; trang web vẫn chơi bình thường, nút gửi báo lỗi chung.
