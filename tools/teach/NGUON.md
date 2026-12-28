# Nguồn của mạng kèm ứng dụng

Mạng kèm ứng dụng hiện là `net-0db257f4c20e6cae`. Trang này ghi từng bước tạo ra nó, bước nào đã chứng minh và bằng cách nào. Mã đều là SHA-256.

| Bước | Tệp | Mã |
|---|---|---|
| Mạng thầy | `xiangqi-c07e94a5c7cb.nnue` | `c07e94a5c7cbeae443ed79a8fa412875d833a7f8e04333815e39729c59d52e11` |
| Thế do thầy chấm, 22.798.369 thế | 12 tệp ở nhánh `cino/du-lieu-luyen-fairy` | `SHA256SUMS` ở nhánh đó |
| Mạng học thầy | `net-87026d7258111258`, kèm ứng dụng từ PR 42 | `87026d72581112581ae546d2dcdafbbc7106e87aeb5e3bc6b68aed02a27c9972` |
| Thế tự đấu, 5.544.453 thế | 4 tệp `own-7000000000-0` tới `-3` | xem dưới |
| Mạng tự học | `net-0db257f4c20e6cae`, kèm ứng dụng từ PR 47 | `0db257f4c20e6caed3c4a4b8c4b301357c8c7c114caa0a9b0ce2c6e5fe380f92` |

## Đã chứng minh

- **Tệp mạng thầy** trên máy luyện khớp mã ở bảng. Tác giả ghi các mạng họ luyện cho Fairy-Stockfish là CC0, xem [README của họ](https://github.com/official-pikafish/Networks/blob/a238f8da2df269c28fec0e2bd2ca0ffd241f83fe/README.md) và [commit phát hành](https://github.com/fairy-stockfish/Fairy-Stockfish-NNUE/commit/5fbbb9e15fd882cec18a2a5c3d4bfa25dc07169b).
- **Từ 12 tệp thế của thầy ra mạng học thầy.** Ngày 2026-12-29 luyện lại từ đầu bằng mã ở commit `d89872055b`, ra đúng từng byte. Thứ tự tệp có ảnh hưởng: xếp theo tên, riêng `b-5000000-3` để cuối. Lệnh: `dt-teach fit ra.net 6 0.002 1 <12 tệp>`, 4 luồng.
- **Từ mạng học thầy và 4 tệp tự đấu ra mạng tự học.** Cũng luyện lại và ra đúng từng byte: `dt-teach tune <net-87026d…> ra.net 4 0.0001 0.8 <4 tệp>`, 4 luồng.
- Vì vậy không có tệp thế nào khác góp vào hai mạng này.

- **Thế tự đấu do chính engine này chơi.** Chạy lại lệnh `dt-teach own - 1200 800 7000000000` ở commit `0d1578b` trong 4 giây đầu ra 12.865 thế, cả 12.865 có trong 4 tệp trên, đúng cả điểm và kết quả. Phần còn lại chưa chạy lại.

Mã của 4 tệp tự đấu, bản kê đủ của cả 16 tệp ở `nguon/`. Bốn tệp này nặng 520 MB và tạo lại được bằng lệnh trên, nên không đưa lên repo:

```
a8dc8a2e4a37720088f49f66fbbfb0a21298c3f5b86adf9aebff5bcbffc8350d  own-7000000000-0
0da7ed1f8e112444004464b9e632a24c21598cf7bd9be4a98d6953de11be61f7  own-7000000000-1
8614c926a585033fd17c6121c74a225bbea1b77daf5b204792c8591d611252e0  own-7000000000-2
33d3754b8b73753ee5fed1507f3715720f0a239025eb8d5ee17b745c5a2ab315  own-7000000000-3
```

## Chưa chứng minh

- **12 tệp thế của thầy do đúng mạng thầy ở bảng chấm.** Đây là lời ghi của lần luyện trước: engine `9d543b42`, 60 tới 200 nút mỗi nước. Chạy lại cùng hạt giống thì thế mở đầu khớp, nhưng nước đi và điểm không lặp lại được, vì engine thầy giữ bộ nhớ từ ván trước. Từ nay bản kê được ghi ngay lúc tạo dữ liệu nên không còn chỗ hở này.
- CC0 là lời của tác giả mạng thầy. Nó không bảo đảm quyền của người thứ ba, nên trước khi phát hành thương mại cần xác nhận pháp lý về quyền với mạng học từ điểm của mạng khác.
- 7,6 triệu thế do thầy có giấy phép hạn chế chấm, nhắc ở `README.md`, không có trên máy luyện này và không góp vào hai mạng trên. Trang này không kiểm được chúng đã được cất hay xóa ở máy khác.
