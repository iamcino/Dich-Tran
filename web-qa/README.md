# Dịch Trận — bản kiểm thử web

Bản browser QA độc lập với desktop, chia sẻ đúng các crate Rust `dt-rules`, `dt-protocol`, `dt-engine`, `dt-render` và tài nguyên của dự án. Không viết lại luật, không dùng nước đi giả. Rust biên dịch thành WASI/WebAssembly, máy chơi ở Worker riêng, chỉ nhận/ghi nước hợp lệ trong phiên web.

## Chạy tại chỗ

Cài Rust 1.95.0, Node.js; tại thư mục gốc repo:

```text
rustup target add wasm32-wasip1 --toolchain 1.95.0
node web-qa/build.mjs
node web-qa/test.mjs
node web-qa/serve.mjs
```

Bản này dựng với lệnh SIMD của WebAssembly, cần Chrome 91, Firefox 89 hay Safari 16.4 trở lên. Đặt `DT_WEB_SIMD=0` khi dựng thì mở được trên trình duyệt cũ hơn, đổi lại máy chơi nghĩ chậm hơn hai lần.

Mở http://127.0.0.1:4173/. Lần đầu cần tải dependency Rust. Để thử trên điện thoại, triển khai thư mục `web-qa/dist` trên một static host được phép; không phải mở công khai dữ liệu native. Browser QA không cần backend.

## Phạm vi

- Hai người hoặc đấu máy bằng model kèm sẵn ở ba mức; luật Phổ thông/WXF/CXA trong ván không tính giờ, đổi bên và góc nhìn, đi lại ở Phổ thông, kỳ phổ.
- 4 chất bàn × 4 chất quân, cùng renderer gỗ/sơn mài/giấy/khảm và khay quân đã bắt. Chuột hoặc chạm; dùng phím mũi tên/Enter.
- Chơi nhanh nhớ thiết lập máy gần nhất trong localStorage; không có thông tin hồ sơ giả.
- Chưa nối native Host/SQLite, Cờ úp, kho giải thế, hồ sơ/chấm điểm, đồng hồ, tự học, âm thanh/chuyển động nâng cao. Không dùng bản này để duyệt hành vi desktop chưa có. Không tải dữ liệu ván lên mạng; chỉ ghi thiết lập trình duyệt.

Bản thử web riêng tư được triển khai từ phiên QA 0bcf9c6. Bản desktop tiếp tục theo PR 31.
