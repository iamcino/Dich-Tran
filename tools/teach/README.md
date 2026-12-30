# Luyện engine theo thầy, và giải tiếp các thế sách

Dành cho người làm tiếp mà chưa đọc gì trước đó. `dt-teach` là công cụ của người phát triển, nằm ngoài workspace nên ứng dụng không bao giờ kèm nó.

**Đích của Cino:** đánh thắng Pikafish. Đang ở 1 thắng, 30 hòa, 19 thua (32%) khi mỗi bên có 0,1 giây một nước, một luồng. Phải trên 50% mới là hơn.

**Việc cần làm, theo thứ tự:**

1. Tìm nước tốt hơn. Đây là chỗ thua nhiều nhất, xem "Đã biết gì".
2. Giải 141 thế sách còn lại.
3. Thử nhánh học Pikafish. Cino dặn: không hơn nhiều thì cứ dùng như cũ.

## Quy tắc

- Ứng dụng không chứa và không gọi engine ngoài. Engine ngoài chỉ để luyện và đo.
- Hai nguồn dữ liệu tách hẳn nhau, không trộn tệp, điểm chấm hay mạng. `dt-teach` chỉ nhận tệp có bản kê đúng, xem "Khóa nguồn". `make` và `fit` nay chỉ dùng thầy fairy.
  - **fairy**, nhánh đang dùng. Mạng do nhóm Pikafish luyện, họ ghi là CC0. Dùng được cả khi ứng dụng thu tiền.
  - **pikafish**, nhánh thử. [Giấy phép](https://github.com/official-pikafish/Networks): chỉ dùng hợp pháp, và "No commercial use without permission", áp cho cả mạng "further derived". Giấy phép không nói rõ về mạng chỉ học điểm chấm, dự án coi như có áp. Ứng dụng hiện chưa thu tiền, tương lai chưa biết. Nếu đưa mạng này vào repo thì ghi nguồn và điều kiện ngay cạnh tệp mạng.
- Fairy-Stockfish và Pikafish theo GPLv3. Không chép mã của họ, chỉ dùng kỹ thuật đã công bố rộng rãi.
- Không đưa lời giải của sách hay của engine ngoài vào kho thế hoặc dữ liệu học. Chỉ bằng chứng do bộ giải của dự án tìm ra mới tính.
- Không đổi `Options::FIRST` và `eval.rs`. Thang điểm, độ khó thế và các ván cũ ở mức Dễ, Vừa đo bằng chúng. Các mức của ván mới ở `gentle.rs`.
- Không thêm thư viện. Chỉ Cino merge PR.

## Chuẩn bị

```sh
git clone https://github.com/fairy-stockfish/Fairy-Stockfish && git clone https://github.com/fairy-stockfish/fairy-stockfish-nnue
git clone https://github.com/official-pikafish/Pikafish
cargo +1.95.0 build --release --manifest-path tools/teach/Cargo.toml
cargo +1.95.0 build --release -p dt-engine      # có cino-trainer
```

| Engine | Commit đã dùng | Bản dựng | Mạng, đặt cùng thư mục với tệp chạy |
|---|---|---|---|
| Fairy-Stockfish | `9d543b42` | `x86-64-bmi2`, bật bàn lớn | `xiangqi-c07e94a5c7cb.nnue`, lấy trong repo `fairy-stockfish-nnue` |
| Pikafish | `7a595d4f` | `x86-64-avx512icl` | `pikafish.nnue`, `make net` tự tải, sha256 bắt đầu bằng `071aefc0730e` |

Lệnh dựng xem `make help` trong `src` của từng repo. Fairy-Stockfish phải có `largeboards=yes`, thiếu thì nó không biết cờ tướng. Máy khác loại CPU thì Pikafish nhanh chậm khác nhau, nên đo lại mốc trước khi so.

## Khóa nguồn

Tên thư mục không nói lên nguồn của dữ liệu, nên mỗi tệp dữ liệu có một bản kê cạnh nó, tên tệp cộng `.nguon`: loại nguồn, mã SHA-256 của tệp, tên và mã SHA-256 đủ 64 chữ số của mạng chấm điểm, commit của engine chấm, số nút, hạt giống và ngày. `make`, `own` và `relabel` tự ghi bản kê. Mạng luyện xong cũng có bản kê, ghi mã các tệp dữ liệu và mạng cha.

Lệnh luyện dừng ngay khi thiếu bản kê, tệp không khớp mã, mạng thầy không phải `c07e94a5…52e11`, hoặc hai loại nguồn nằm chung một lần luyện. `fit` chỉ nhận dữ liệu của thầy, `tune` chỉ nhận dữ liệu tự đấu.

Dữ liệu có từ trước khi có bản kê thì ghi tay một lần, sau khi đối chiếu mã với `SHA256SUMS` ở nhánh dữ liệu:

```sh
$T source fairy <tệp mạng thầy> <commit engine> <nút> <hạt giống> <ngày> <tệp…>
$T source own <tệp mạng của mình> <commit repo> <nút> <hạt giống> <ngày> <tệp…>
```

Bản kê ghi tay chỉ là lời khai về số nút, hạt giống và ngày. Mã của tệp và của mạng thầy thì do công cụ tự tính. Chuỗi nguồn của mạng kèm ứng dụng, phần nào chứng minh được và phần nào chưa, ở [NGUON.md](NGUON.md).

## Luyện, chia chặng dưới 2 giờ

Dưới đây `T=tools/teach/target/release/dt-teach`. Mọi lệnh dùng hết các nhân CPU.

**1. Tạo thế.** Thầy tự đấu và tự chấm. Trên 4 nhân được khoảng 5.000 thế mỗi giây.

```sh
$T make <đường dẫn Fairy-Stockfish> 6000 100 <hạt giống> data/fairy
```

Lệnh in ra hạt giống tiếp theo. Dùng số đó cho chặng sau thì không trùng ván. Tệp mang hạt giống trong tên và không bao giờ bị ghi đè. Đã dùng tới 60.300.000 cho fairy và 201.000.000 cho pikafish, nên bắt đầu từ 100.000.000 và 300.000.000. Dừng giữa chừng thì các ván đã ghi vẫn đọc được, vì phần dở ở cuối tệp nằm sau mọi thế trọn vẹn.

**2. Luyện.** 22,8 triệu thế, 6 vòng mất khoảng 6 phút và 4 GB RAM. 37 triệu thế, 8 vòng khoảng 15 phút khi máy rảnh.

```sh
$T fit mới.net 6 0.002 1 $(ls data/fairy/* | grep -v -e '\.xz$' -e '\.nguon$')
```

Luôn học từ đầu một mạch, không dừng giữa chừng được, nên giữ mỗi lần dưới 2 giờ. Số thứ tư là hệ số điểm: hai thầy chấm theo thang khác nhau. Lệnh in độ lệch theo từng thang. Với pikafish, chọn hệ số sao cho thang lệch ít nhất trùng với fairy (khoảng 450 tới 500).

**3. So hai mạng** cùng cách tìm. 300 cặp cho sai số khoảng 20 điểm Elo. Chỉ nhận khi `low` lớn hơn 0,5.

```sh
target/release/cino-trainer match mới.net crates/engine/models/bundled.net 300 12000
```

**4. Đo với Pikafish.** 50 ván, đúng cách đo của mọi số ở trên. Để máy rảnh, không chạy gì khác. 50 ván có thể lệch cỡ 7 điểm phần trăm, muốn chắc thì đánh 200 cặp.

```sh
$T duel mới.net pikafish <đường dẫn Pikafish> 100ms 25 51
```

**5. Đưa vào ứng dụng.** Chép mạng vào `crates/engine/models/bundled.net`, sửa `bundled.json`: mã mạng, mạng trước, số thế, cách luyện, và kết quả 200 cặp ở 20.000 nút với bản kèm trước. Test `the_bundled_model_passed_the_gate` kiểm các mục này. Đổi `HIDDEN` hay dạng tệp trong `net.rs` thì mạng cũ không đọc được, phải so bằng mã cũ.

## Dữ liệu đã có

Bộ chính 22,8 triệu thế (131 MB) ở nhánh riêng, không ghép vào `main`:

```sh
git clone --depth 1 --single-branch -b cino/du-lieu-luyen-fairy https://github.com/iamcino/Dich-Tran du-lieu
cd du-lieu && sha256sum -c SHA256SUMS && xz -dk fairy/*.xz
```

Chỉ đưa tệp đã giải nén cho `fit`, không đưa tệp `.xz`. Hai bộ còn lại không công bố, chỉ có ở thư mục chung của project, `/mnt/project-files/doi-b/du-lieu-luyen/`.

| Thư mục | Tệp | Số thế | Ghi chú |
|---|---|---:|---|
| `fairy/` | `a-*`, `b-*`, `d-*` | 22,8 triệu | Bộ đã luyện ra bản kèm ứng dụng. Riêng `b-5000000-3` chỉ dùng để đo sai số |
| `fairy/` | `e-*` | 14,4 triệu | Thêm vào thì không thấy mạnh hơn |
| `pikafish/` | `p-*` | 7,6 triệu | Chưa luyện. Đủ để so với cùng số thế của fairy |

Tạo lại được bằng bước 1, bộ fairy mất khoảng một tới hai giờ trên 4 nhân. Mỗi thế 94 byte, dạng ghi ở đầu `src/main.rs`.

## Đã biết gì

Hai bên cùng 0,1 giây mỗi nước, 50 ván:

| Bản | Thắng | Hòa | Thua |
|---|---:|---:|---:|
| Học 8 triệu thế, 256 nút ẩn, gặp Pikafish | 0 | 19 | 31 |
| Học 22,8 triệu, 256 nút ẩn | 0 | 20 | 30 |
| Học 22,8 triệu, 512 nút ẩn | 0 | 24 | 26 |
| Thêm: dùng hết giờ nghĩ | 0 | 27 | 23 |
| Thêm: nhớ kết quả của nước trước (bản đang kèm) | 1 | 30 | 19 |
| Gặp Fairy-Stockfish, bản dùng hết giờ nghĩ | 0 | 23 | 27 |

**Thua ở phần tìm nước nhiều hơn phần đánh giá.** Cùng số nút với Fairy-Stockfish, 100 ván mỗi mức: 300 nút kém khoảng 100 Elo, 3.000 nút kém 205, 30.000 nút kém 230. Càng tìm sâu càng thua xa. Trong 0,1 giây, Pikafish xem 57.000 nút mà sâu 14, mình xem khoảng 80.000 nút mà chỉ sâu 12.

**Có lợi, đang dùng:** cắt nước yên tĩnh xếp cuối (+142 Elo so với tắt), điểm lịch sử có trừ (+55), cửa sổ hẹp ở gốc (+33), biên cắt sớm 80 mỗi độ sâu (+33), dùng hết giờ (+35), nhớ sang nước sau (+92).

**Đã thử mà không lợi** (200 ván mỗi cách, sai số khoảng 30 Elo, nên lợi nhỏ có thể đã bị bỏ sót):

- Giảm độ sâu mạnh tay hơn; cắt theo độ sâu đã giảm; cắt nước có lịch sử xấu; giảm từ nước thứ ba; giảm cả nước bắt lỗ.
- Ghi bảng ở bước xét bắt quân (-22), tìm riêng nước hay nhất để kéo dài (-23), giảm khi bảng chưa có nước (-7), bù điểm tĩnh theo Tốt (-19), giảm thêm ở nút chờ cắt (-5).
- Nhường một lượt chưa chứng tỏ là có lợi ở số nút thấp.
- Đầu vào mạng theo quân bị tấn công hoặc theo ô Tướng: sai số cao hơn, khi đó mới có 2,8 triệu thế.
- Trộn kết quả ván vào mục tiêu học: học vẹt.
- Tăng từ 22,8 lên 37 triệu thế: sai số giảm từ 0,00466 xuống 0,00417 nhưng chỉ +5 ± 33 Elo.
- Chấm 60 tới 200 nút tốt ngang 500 nút nếu tính theo thời gian CPU.

**Chưa thử:** chỉnh nhiều số cùng lúc bằng SPSA, vì chỉnh từng số với 200 ván không thấy được lợi nhỏ; so 1.000 ván trở lên cho mỗi thay đổi; học từ ván đã thua Pikafish; nhiều luồng; tính mạng bằng lệnh SIMD.

**Vòng tự học trong ứng dụng:** sau khi sửa, bản tự học thêm một đợt được 48,4% trước bản kèm, nên không được nhận. Muốn vòng này có ích phải có nhiều ván hoặc điểm chấm sâu hơn 3.000 nút.

## Giải 141 thế sách còn lại

Danh sách ở `open-puzzles.tsv`: số thế trong sách, tên, Pikafish nhìn thấy gì trong 1,5 triệu nút, thế cờ. Có 47 thế nó thấy chiếu hết, 101 thế nó cho Đỏ hơn, 13 thế nó không thấy Đỏ hơn và có thể bị chép sai. Cột này chỉ để chọn thế làm trước.

```sh
target/release/cino-trainer run giai 1      # thử mọi thế còn mở, rồi mới tự đấu
target/release/cino-trainer solved giai     # in các thế đã giải kèm bằng chứng
```

- Phần giải mất khoảng 15 phút trên 4 nhân. Khi hiện "tự đấu" là giải xong, dừng được. Dừng lúc nào cũng được, chạy lại thì đi tiếp.
- Bản engine hoặc số nút đổi thì nó thử lại mọi thế. Muốn tìm sâu hơn thì tăng `puzzle_nodes` trong `src/bin/trainer.rs`.
- Đưa vào kho: thêm dòng `số thế<tab>tên Việt<tab>tên gốc<tab>dòng của lệnh solved` vào `crates/engine/puzzles/book-solved.txt` theo thứ tự số, rồi xóa thế đó khỏi `book-open.txt` và `open-puzzles.tsv`. Sửa các con số trong `crates/engine/puzzles/README.md`.
- Số thế trong kho được ghi cứng ở vài test của desktop và `web-full`. Tìm `1_321` và `1321`.
- Lần trước bộ giải bỏ cuộc khi Đỏ chỉ có một nước đi. Sửa xong thì từ 6 lên 30 thế, nên khi kẹt hãy xem bộ giải (`src/puzzle/guided.rs`) trước khi đổ cho sức engine.

## Trước khi mở PR

```sh
cargo +1.95.0 fmt --all --check
cargo +1.95.0 clippy --locked --workspace --all-targets -- -D warnings
cargo +1.95.0 test --locked --workspace
node contracts/check.mjs
python3 tools/assert_main_authors.py origin/main..HEAD
```

Tiêu đề commit theo dạng `Cino/<Mảng>: <mô tả tiếng Anh>`, tác giả dùng email ẩn của GitHub.
