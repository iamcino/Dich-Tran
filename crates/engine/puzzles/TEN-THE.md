# Tên hiển thị cờ thế

- Giữ tên Hán Việt của cổ phổ làm tên chính, viết hoa chữ đầu và tên riêng. Khi hiểu được nghĩa, thêm lời Việt tự nhiên trong ngoặc đơn. Không dùng dấu gạch ngang dài để nối tên.
- `title-vi.tsv` chứa mã thế, chữ Hán đúng theo bản chép trong kho, tên Hán Việt hiển thị, nghĩa tiếng Việt. Đây là lớp biên tập giao diện, không phải lời giải, không dịch từ nước đi. Dấu `-` là chưa đủ căn cứ để diễn nghĩa: giữ tên Hán Việt, không đoán. Nếu chữ Hán thay đổi khi hiệu đính bản chép, tự trở về tên nguồn; sửa bảng sau khi kiểm tra.
- 268 tên sách đang phát hành (ba thế soạn tay và 265 thế đóng gói), thêm 14 tên đã có trong dữ liệu nháp PR 54 để lần nhập tiếp theo không cần đổi bảng. Bảng không nhập thế mới hoặc lời giải. Các thế tự đấu không phải cổ phổ, dùng tên `Thế luyện tập 0001` theo số hiện có, không đặt tên cổ giả. Mã theo bàn cờ, thứ tự cũ giữ nguyên.
- Không đổi `catalog_version`, `solution_version`, ID, FEN, người tới lượt, luật, mục tiêu, độ khó, quyền, điểm hay bằng chứng. Tên nguồn vẫn nằm ở Entry; lớp hiển thị chỉ đổi `PuzzlePublic.title` của kho đóng gói để Windows và Web dùng cùng dữ liệu. Không thêm trường JSON hoặc sửa giao ước.
- Các nghĩa là biên tập mới theo tên chữ Hán trong bản chép, không phải bản dịch được học giả duyệt. 25 tên còn mơ hồ để trống nghĩa (chẳng hạn 計羅並照, 頭輛輿輪, 鳶飛淚天, 屈突徙柴); chưa đối chiếu toàn bộ ảnh sách gốc. Không tự sửa chữ Hán dị bản.

## Ví dụ về sát nghĩa

- 兵貴拙速 Binh quý chuyết tốc (Quý tốc chiến hơn cầu toàn) giữ chữ 拙, không đổi thành 兵貴神速. [Tôn Tử, thiên Tác chiến](https://ctext.org/art-of-war/waging-war/zh); [Tam quốc chí, Quách Gia truyện](https://ctext.org/text.pl?if=en&node=602579&show=parallel).
- 四面楚歌 Tứ diện Sở ca (Bốn bề vang tiếng Sở).
- Tệ mã phó đồ (Ngựa gục giữa đường): bản chép kho ghi 斃馬僕途, trong [bản cổ phổ số hóa, quyển 7](https://www.shidianguji.com/book/CADAL02095147/chapter/1lb2p1g8nihhr) ghi 毙马仆途. Giữ âm phó của tên đã lưu, không tự sửa chữ nguồn.
- Âm hiếm 蠅 dăng, 莘 sằn giữ như nguồn; xem [蠅](https://hvdic.thivien.net/whv/%E8%A0%85), [莘](https://hvdic.thivien.net/whv/%E8%8E%98).
