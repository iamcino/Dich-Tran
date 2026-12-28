# dt-web-public

Nhận kỳ phổ đóng góp tự nguyện từ bản web Dịch Trận, phát lại bằng
`dt-rules` cùng commit, lưu SQLite riêng ở trạng thái `quarantine`.
Crate độc lập, không vào workspace desktop, `Cargo.lock` riêng.
Binary một file Linux x86_64, HTTP bằng `std::net::TcpListener`,
không framework, không cookie, không CORS.

## Endpoint

- `POST /api/v1/submissions`: giao ước `dt-public-game-v1` hoặc `dt-public-game-v2`, header
  `Idempotency-Key` là mã biên nhận ngẫu nhiên >= 128 bit do client sinh.
  201 accepted; retry cùng khóa cùng payload 200; trùng ván khác khóa
  200 `already_exists`; dùng lại khóa khác payload 409; 400 cấu trúc;
  403 origin/policy; 413 body quá 32 KiB; 422 phát lại không hợp lệ;
  429 quota; 503 quá tải hoặc DB lỗi.
- `POST /api/v1/withdraw`: body JSON `{"receipt":"<mã biên nhận>"}`,
  xóa record và tạo tombstone theo game_hash (kể cả chưa export).
  Retry receipt đã rút trả 409; cùng kỳ phổ bằng khóa khác trả
  200 already_exists như duplicate, không hồi sinh record.
- `GET /healthz`: chỉ loopback, Caddy không proxy ra public.

Kiểm `Origin` đúng domain cấu hình, cùng origin. Body tối đa 32 KiB,
không nén, unknown/duplicate key bị từ chối, mã trả chung không phản
chiếu dữ liệu.

## Giao ước v2: nguồn từng ghế tự khai

v1 vẫn nhận nguyên payload cũ (schema `dt-public-game-v1`, consent_version
`2026-12-v1`, không có hai trường bên dưới); **không suy diễn** v1 là người
thật hay agent dù có `human_side`. Canonical payload và idempotency của v1
không đổi. Khi mở SQLite lần đầu, migration thêm game_hash nullable
vào bảng revocations, không thay bảng records.

v2 giữ mọi trường v1, đổi version và thêm hai trường bắt buộc:

```json
{
  "schema": "dt-public-game-v2",
  "consent_version": "2026-12-v2",
  "consent": true,
  "actors": {
    "red": "agent",
    "black": "native_engine"
  }
}
```

Đây chỉ là phần thay đổi payload, không phải body hoàn chỉnh.
`consent` phải bằng true và hai ghế phải khai rõ; UI phải xin đồng ý
cho v2, không tái dùng consent v1. Enum hữu hạn:

- `human`: tự khai do người chơi thực hiện.
- `agent`: tự khai do agent ngoài Dịch Trận thực hiện.
- `assisted`: tự khai người chơi có hỗ trợ agent/công cụ.
- `native_engine`: engine tích hợp của Dịch Trận.

`mode=machine`: `human_side` giữ nghĩa wire tương thích là phía đối
diện native engine (không nhất thiết là người), actor của phía đó
không được `native_engine`; phía kia phải đúng `native_engine`.
`machine_level` phải thuộc easy, medium, hard. `mode=local`:
human_side và machine_level null, cả hai actors không được native_engine.
Hai người/agent cùng chơi phải có quyền đóng góp từ cả hai phía.
Không có actor ID, tên agent/model bên ngoài, tài khoản, URL hay text tự do.
Backend chỉ kiểm enum/sự nhất quán, **không xác minh ai thực sự đi nước**.
Ván hợp lệ vẫn chỉ là quarantine. Hash kỳ phổ không đổi giữa v1/v2:
đóng góp trùng ván không sửa provenance đã lưu, không nhân trọng số hay
cấp receipt mới. Bên nhập liệu phải lọc metadata tự khai và kiểm ván
offline; không dùng auto-upgrade trực tuyến.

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
không receipt/IP/UA/giờ chính xác). `meta.actor_provenance` là
`unknown` cho v1 và `self_declared` cho v2; actors v2 nằm trong payload.
`export.manifest.json` schema `dt-public-export-v2` liệt kê cả hai
submission schemas, SHA256, danh sách `revoked_game_hashes` và số
`legacy_unmappable_revocations`. Mỗi dòng NDJSON kèm `meta.game_hash`
(sha256 kỳ phổ chuẩn: ruleset + NUL + edition + NUL + start + NUL +
các nước cách nhau đúng một dấu cách). B dùng khóa này để xóa bản đã
rút consent khỏi staging/QA/training candidate; phải giữ tombstone ở
bên B và áp dụng khi nhận mọi batch sau, kiểm trước mọi lần train.
Không export receipt hay hash receipt. Nếu legacy_unmappable_revocations
> 0, các revocation được tạo bởi binary v1 cũ không thể ghép lại với
ván đã bị xóa; báo blocker, dừng sử dụng các export legacy bị ảnh hưởng
cho huấn luyện (không suy đoán mapping từ metadata khác). B phải cập
nhật trình nhận manifest v2 trước khi nhập; không đánh giá tác nhân
như sự thật đã xác minh. Purge xóa record và revocation quá 90 ngày;
đặt timer hằng ngày và đồng bộ tombstone tới B trước khi hết hạn.

## Rollback

Binary không giữ trạng thái ngoài SQLite. V1 cũ không biết v2 và
không tôn trọng tombstone game_hash; không bật nhận hay export bằng
binary cũ sau v2 migration (nó từng xuất receipt hash). Nếu phải rollback,
tắt ingestion/export, giữ DB để khôi phục bằng binary v2 đã kiểm thử.
Rollback web tĩnh về bản cũ vẫn nhận v1 bằng binary mới.
Tạm dừng nhận đóng góp thông thường: tắt `DT_WEB_PUBLIC_INTAKE` ở Full
và chặn riêng `/api/v1/submissions` tại reverse proxy. Cờ trên Full chỉ
ẩn chức năng gửi, không chặn API riêng. Giữ `/api/v1/withdraw` và validator
v2 khỏe mạnh trên cùng DB, để người đã đóng góp vẫn rút được kỳ phổ.
Nếu validator lỗi, dừng submissions/export, giữ nguyên DB và khôi phục
validator v2 đã kiểm thử để mở lại quyền rút; không hạ xuống v1 hoặc
khôi phục bản DB cũ bỏ mất tombstone. Ván cờ vẫn chơi bình thường.
