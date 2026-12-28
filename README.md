# Dữ liệu luyện engine Dịch Trận, bộ Fairy

22,8 triệu thế cờ tướng do Fairy-Stockfish tự đấu và chấm điểm, bằng mạng `xiangqi-c07e94a5c7cb.nnue` (nhóm Pikafish luyện, ghi là CC0). Không có dữ liệu của người chơi, không có dữ liệu do Pikafish chấm.

Nhánh này chỉ chứa dữ liệu, không ghép vào `main`.

```sh
sha256sum -c SHA256SUMS
xz -dk fairy/*.xz
```

Mỗi thế 94 byte. Dạng tệp và cách luyện: `tools/teach` trong mã nguồn của dự án. Tệp `b-5000000-3` chỉ dùng để đo sai số.
