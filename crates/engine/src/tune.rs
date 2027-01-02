//! Các con số của cách tìm, để chỉnh nhiều số cùng lúc và để so hai bộ số trong một bản dựng.
//! Số 0 là tắt hẳn phần đó, nên [`Tune::OFF`] trả lại đúng cách tìm cũ.

macro_rules! tune {
    ($($(#[$about:meta])* $name:ident = $now:expr, $low:expr, $high:expr;)*) => {
        /// Xem từng số ở đầu tệp nguồn.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Tune {
            $($(#[$about])* pub $name: i32,)*
        }

        impl Tune {
            pub const OFF: Self = Self { $($name: 0,)* };
            /// Bộ số đang dùng.
            pub const BEST: Self = Self { $($name: $now,)* };
            /// Tên, số nhỏ nhất và số lớn nhất nên thử.
            pub const RANGES: &'static [(&'static str, i32, i32)] =
                &[$((stringify!($name), $low, $high),)*];

            /// Số có tên `name`, để công cụ luyện đổi được.
            pub fn named(&mut self, name: &str) -> Option<&mut i32> {
                match name {
                    $(stringify!($name) => Some(&mut self.$name),)*
                    _ => None,
                }
            }
        }
    };
}

tune! {
    /// Luật thi đấu: thấy trước vòng lặp nào là đuổi dai thì thua, thay vì coi là hòa.
    chase = 0, 0, 1;
    /// Bù điểm tĩnh theo cấu trúc Tốt, phần 1024.
    fix_soldiers = 39, 0, 2048;
    /// Bù điểm tĩnh theo quân của từng bên.
    fix_sides = 603, 0, 2048;
    /// Bù điểm tĩnh theo nước vừa đi.
    fix_follow = 497, 0, 2048;
    /// Bù điểm tĩnh theo chỗ đứng của Sĩ và Tượng hai bên.
    fix_guards = 44, 0, 2048;
    /// Bù điểm tĩnh theo nước vừa đi cùng nước ngay trước nó.
    fix_pair = 1_107, 0, 2048;
    /// Bù điểm tĩnh theo nước vừa đi cùng nước trước đó ba lượt.
    fix_pair_far = 882, 0, 2048;
    /// 1 là nút kém cửa sổ thì học phần bù dù nước khá nhất là nước bắt quân.
    fix_low = 1, 0, 1;
    /// 1 là nước bị bỏ vì điểm tĩnh kém vẫn nâng điểm của nút tới mức nó có thể đạt, để bảng không ghi điểm
    /// thấp quá sự thật. 2 là cả nước bị bỏ vì xếp sau.
    honest = 0, 0, 2;
    /// Học phần bù nhanh chậm, nhân với điểm lệch và độ sâu.
    fix_rate = 7, 1, 20;
    /// Thay điểm tĩnh bằng điểm trong bảng khi điểm đó chắc hơn.
    table_score = 1, 0, 1;
    /// Dùng bảng cả ở bước xét bắt quân.
    table_deep = 1, 0, 1;
    /// Tính cả chuỗi đổi quân thay vì chỉ xem ô có được giữ.
    swaps = 1, 0, 1;
    /// Điểm lịch sử của nước bắt quân, phần 1024.
    taken = 1_435, 0, 2048;
    /// Bỏ nước bắt lỗ hơn chừng này mỗi độ sâu.
    swap_take = 254, 0, 400;
    /// Bỏ nước yên tĩnh để mất hơn chừng này, nhân bình phương độ sâu.
    swap_quiet = 23, 0, 120;
    /// Bảng chưa có nước thì tìm nông hơn một lượt, từ độ sâu này.
    no_hint = 6, 0, 10;
    /// Nước đầu tiên ở nút chờ bị cắt mà bảng không gợi ý thì tìm nông hơn một lượt, từ độ sâu này.
    first_less = 2, 2, 8;
    /// Kéo dài nước hay hơn hẳn các nước khác, từ độ sâu này.
    single = 5, 0, 12;
    /// Cách điểm trong bảng chừng này mỗi độ sâu, phần 16.
    single_gap = 35, 8, 96;
    /// Kéo dài thêm một lượt nữa khi cách hơn chừng này.
    single_twice = 24, 0, 120;
    /// Cách hơn nữa chừng này thì kéo dài ba lượt. 0 là không.
    single_thrice = 122, 0, 300;
    /// Có nước hơn hẳn thì cả nút cũng được tìm sâu thêm chừng này lượt.
    single_node = 1, 0, 1;
    /// 1 là bỏ nước trong bảng đi mà vẫn vượt cửa sổ thì cắt luôn.
    single_cut = 0, 0, 1;
    /// Nước trong bảng không hơn hẳn mà vượt cửa sổ thì tìm nông đi chừng này lượt.
    single_less = 0, 0, 3;
    /// 1 là ở nút chờ bị cắt thì cũng tìm nông đi như vậy.
    single_less_cut = 0, 0, 1;
    /// 1 là từ độ sâu 5 chỉ bỏ sớm khi bảng không có nước yên tĩnh nào hay ở đây.
    margin_hint = 1, 0, 1;
    /// 1 là ở độ sâu nhỏ, chỉ dùng điểm trong bảng khi nó hợp với điều nút này đang chờ.
    table_side = 0, 0, 1;
    /// Như `late_history`, dùng khi `prune_reduced`.
    prune_history = 18_282, 1_000, 40_000;
    /// Bảng giảm độ sâu mới: phần cố định, phần 1024.
    late_base = 1_605, 0, 2048;
    /// Bảng giảm độ sâu mới: hệ số của log nhân log, phần 1024. 0 là dùng bảng cũ.
    late_slope = 76, 0, 1024;
    /// Giảm thêm khi thế không khá lên.
    late_worse = 886, 0, 2048;
    /// Giảm bớt ở nhánh chính.
    late_main = 1_470, 0, 2048;
    /// Giảm thêm ở nút chờ bị cắt.
    late_cut = 1_516, 0, 3072;
    /// Giảm thêm khi nước trong bảng là nước bắt quân.
    late_take = 158, 0, 2048;
    /// Điểm lịch sử ứng với một lượt.
    late_history = 14_134, 3000, 30000;
    /// Giảm cả nước bắt quân, phần 1024 của mức giảm nước yên tĩnh.
    late_captures = 598, 0, 1024;
    /// Biên bỏ sớm mỗi độ sâu. 0 là 80 như cũ.
    margin = 118, 30, 160;
    /// Độ sâu nhất được bỏ sớm.
    margin_depth = 13, 4, 20;
    /// Bớt biên khi thế đang khá lên.
    margin_better = 48, 0, 120;
    /// Biên bỏ nước yên tĩnh: phần cố định và phần theo độ sâu.
    quiet_base = 161, 40, 300;
    quiet_slope = 105, 40, 200;
    /// Độ sâu nhất được bỏ nước yên tĩnh.
    quiet_depth = 11, 4, 12;
    /// Số nước yên tĩnh được thử, phần 16 của bình phương độ sâu.
    quiet_count = 38, 6, 40;
    /// Bỏ nước yên tĩnh có lịch sử xấu hơn chừng này mỗi độ sâu.
    quiet_bad = 4_660, 0, 8000;
    /// Thế quá kém thì xét bắt quân rồi thôi, biên mỗi độ sâu.
    razor = 498, 0, 500;
    /// Thử nước bắt quân với cửa sổ cao hơn chừng này, từ độ sâu 5.
    probe = 275, 0, 400;
    /// Nhường lượt: phần cố định, phần chia độ sâu và phần chia điểm hơn.
    pass_base = 2, 1, 6;
    pass_slope = 3, 2, 8;
    pass_score = 74, 60, 400;
    /// Biên của bước xét bắt quân. 0 là 150 như cũ.
    take_margin = 125, 40, 300;
    /// Thưởng lịch sử: hệ số theo độ sâu và mức nhiều nhất. 0 là cách cũ.
    praise = 384, 60, 400;
    praise_most = 2_462, 600, 4000;
    /// Chỉ kéo dài khi bị chiếu nếu độ sâu còn dưới số này. 0 là luôn kéo dài.
    check_depth = 17, 1, 20;
    /// Thưởng nước vừa đi khi không nước nào gỡ được, phần 1024 của mức thưởng thường.
    blame = 1_406, 0, 2048;
    /// Cắt cả ở nhánh chính.
    prune_main = 0, 0, 1;
    /// Cắt theo độ sâu đã giảm thay vì độ sâu của nút.
    prune_reduced = 1, 0, 1;
    /// Chỉ ghi nước hay vào bảng khi nó thật sự vượt cửa sổ.
    hint_low = 1, 0, 1;
    /// Thưởng nước trong bảng khi nó gây cắt ngay, phần 1024.
    praise_known = 0, 0, 1024;
    /// Giảm độ sâu ngay từ nước thứ hai và độ sâu 2.
    late_first = 1, 0, 1;
    /// Giảm thêm khi các nước trước đều bị gỡ.
    late_hopeless = 1_206, 0, 2048;
    /// Số nước đỡ chiếu được thử ở bước xét bắt quân. 0 là thử hết.
    evade = 0, 0, 10;
    /// Ghi điểm vào bảng cả khi nhánh có thế lặp, trừ chính điểm hòa vì lặp.
    trust = 1, 0, 1;
    /// Ngay khi hết độ sâu thì thử cả nước yên tĩnh có chiếu và không mất quân.
    checks = 0, 0, 1;
    /// Nửa cửa sổ lúc bắt đầu mỗi vòng. 0 là 30 như cũ.
    window = 14, 8, 60;
    /// Vòng vượt cửa sổ trên thì tìm lại nông hơn một lượt.
    window_less = 0, 0, 1;
    /// Độ sâu nông nhất được nhường lượt. 0 là 3 như cũ.
    pass_depth = 0, 1, 4;
    /// Phần của từng nước trước khi nhớ nước nào hay đi sau nước nào: một, hai, ba và sáu lượt trước.
    follow_one = 989, 0, 2048;
    follow_two = 212, 0, 2048;
    follow_three = 33, 0, 2048;
    follow_six = 542, 0, 2048;
    /// Nhớ nước hay cả theo nước đi trước đó bốn lượt, phần 1024.
    follow_far = 4, 0, 1024;
    /// Nước giảm phải tìm lại thì thưởng hoặc phạt lịch sử theo kết quả, phần 1024.
    praise_late = 495, 0, 2048;
    /// Thưởng nước yên tĩnh vừa đi theo mức điểm tĩnh khá lên, phần 16.
    praise_gain = 53, 0, 200;
    /// Thử nước trong bảng trước khi sinh các nước còn lại.
    hint_first = 1, 0, 1;
    /// Chỉ xếp hạng nước yên tĩnh khi đã thử hết nước bắt quân có lời.
    quiet_late = 1, 0, 1;
    /// Tìm lại sâu hơn một lượt khi nước giảm hóa ra hơn hẳn.
    deeper = 19, 0, 150;
    /// Bảng có cận dưới hơn cửa sổ chừng này, nông hơn nhiều nhất bốn lượt, thì cắt luôn.
    near_sure = 580, 0, 600;
    /// Nút bị tìm nông đi từ chừng này lượt mà đối phương không khá lên thì tìm sâu lại một lượt.
    back_deep = 1, 0, 5;
    /// Nút bị tìm nông mà nước trước làm đối phương kém đi quá chừng này thì bớt thêm một lượt.
    back_less = 0, 0, 500;
    /// Bỏ nước bắt quân khi cộng cả quân bắt được vẫn kém cửa sổ hơn chừng này mỗi độ sâu.
    take_gap = 171, 0, 300;
    /// Bớt giảm độ sâu khi điểm tĩnh ở đây hay sai, phần 1024 của một lượt cho mỗi 64 điểm bù.
    late_unsure = 197, 0, 2048;
    /// Ở nhánh chính, có nước vượt cửa sổ rồi thì các nước sau tìm nông đi chừng này.
    raise_less = 0, 0, 3;
    /// Bảng giữ điểm cũ của cùng thế khi nó sâu hơn từ chừng này lượt, chỉ đổi nước gợi ý.
    table_keep = 0, 0, 12;
    /// Bớt giảm độ sâu ở thế từng nằm trên nhánh chính, phần 1024 của một lượt.
    near_main = 1_217, 0, 3072;
    /// Thế từng nằm trên nhánh chính thì không cắt chỉ vì điểm tĩnh cao.
    near_main_keep = 0, 0, 1;
    /// Nhớ nước yên tĩnh hay theo cả ô đi lẫn ô đến, cộng phần 1024 này vào thứ hạng.
    origin = 243, 0, 3072;
    /// Như `origin`, và phân biệt ô đi, ô đến có đang bị đối phương ngó tới không.
    danger = 1_527, 0, 3072;
    /// Điểm thưởng của nước hay bớt đi chừng này, để nút sát lá gần như không được lên tiếng.
    praise_less = 129, 0, 1000;
    /// Nhìn ô nào đang bị quân rẻ hơn ngó tới thay vì tính đổi quân từng ô: nhanh hơn, thô hơn.
    glance = 1, 0, 1;
    /// Nước vừa gây cắt ở nút bên cạnh, hay từng đáp lại đúng nước này, chỉ được cộng chừng này vào thứ
    /// hạng thay vì luôn đứng trước mọi nước yên tĩnh khác. 0 là luôn đứng trước.
    killer = 31_107, 0, 40000;
    /// Nước xếp sau mà nhìn hay thì được tìm sâu hơn nhiều nhất chừng này lượt, thay vì chỉ không bị giảm.
    late_more = 0, 0, 2;
    /// Nút chắc không nước nào vượt cửa sổ thì giảm thêm phần này, phần 1024, nút càng nông càng nhiều.
    late_all = 671, 0, 2048;
    /// Giảm thêm chừng này cho mỗi điểm mà điểm tĩnh còn kém cửa sổ, phần 1024 của một lượt.
    late_far = 10, 0, 16;
    /// Nút vượt cửa sổ thì kéo điểm về gần cửa sổ, nút càng nông càng kéo mạnh.
    soften = 1, 0, 1;
    /// Cắt vì điểm tĩnh cao thì chỉ nhận phần này của khoảng vượt, phần 1024. 0 là nhận cả.
    margin_soft = 724, 0, 1024;
    /// Hết độ sâu mà điểm tĩnh đã vượt cửa sổ thì cũng chỉ nhận phần này của khoảng vượt.
    stand_soft = 200, 0, 1024;
    /// Điểm tĩnh nhạt dần khi lâu không bắt quân: mất hẳn sau chừng này lượt. 0 là không.
    stale = 0, 100, 1000;
    /// Nước giảm độ sâu vượt cửa sổ mà chỉ hơn nước đang giữ chưa tới chừng này thì tìm lại nông hơn một lượt.
    shallower = 0, 0, 60;
    /// Gài: phần trăm thời gian dành để tìm nước gài, sau khi đã tìm xong nước hay nhất. 0 là không
    /// gài. Xem `trap.rs`.
    trap = 0, 0, 40;
    /// Phần trăm thời gian dành để tìm đòn kết liễu theo lối của bộ giải cờ thế, khi thế đã chín.
    strike = 0, 0, 40;
    /// Nước gài được kém nước hay nhất nhiều nhất chừng này, kể cả khi đối phương trả lời đúng.
    trap_margin = 0, 0, 60;
    /// Được kém thêm nhiều nhất chừng này khi đối phương trong ván này hay mất điểm.
    trap_bold = 0, 0, 100;
    /// 1 là cân bẫy bằng cái giá thật và tỉ lệ đối phương mắc bẫy trong ván, thay vì trừ cả
    /// phần được phép kém.
    trap_price = 0, 0, 1;
    /// 1 là mọi kỹ năng cùng chấm một danh sách nước và cùng tiêu một ngân sách, 2 là thêm bảng
    /// điểm yếu chung, 3 là các kỹ năng kiểm chéo nhau rồi bỏ phiếu, 4 là thêm
    /// người khuyên nhẫn, 5 là lá phiếu nặng nhẹ theo vòng ngũ hành, 6 là thêm hai người ngồi sang
    /// ghế đối phương. Xem `weave.rs`.
    weave = 0, 0, 6;
    /// Hành nào dẫn suốt ván, để đo từng lối đánh: 1 tới 5 là Mộc, Hỏa, Thổ, Kim, Thủy. 0 là tự chọn theo
    /// thế.
    lead = 0, 0, 5;
    /// Ngồi ghế đối phương thì xem chừng này nước đáp của họ sau mỗi nước. 0 là chỉ xem đường thắng
    /// của họ.
    seat = 0, 0, 16;
    /// Phần trăm thời gian dành để đi thử thật xa rồi ngồi ghế bên thua mà sửa đường. Xem `path.rs`.
    path = 0, 0, 60;
    /// Nước đáng đi thử được kém nước hay nhất nhiều nhất chừng này.
    path_margin = 25, 5, 100;
    /// Đường đi xa phải hơn chừng này mới đổi nước.
    path_least = 40, 5, 200;
    /// Mỗi lượt trên đường nhìn sâu chừng này.
    path_depth = 4, 1, 10;
    /// Đi thử xa nhất chừng này lượt.
    path_far = 40, 10, 60;
    /// Phần trăm số nút dành để đi ngược từ cuối đường đang tính về thế trên bàn, mỗi chặng ngồi ở ghế
    /// của bên tới lượt.
    back = 0, 0, 60;
    /// Đi ngược thì nhìn sâu hơn cách tìm xuôi chừng này lượt.
    back_more = 2, 1, 8;
    /// Đi xuôi xa nhất chừng này lượt rồi mới quay lại.
    back_far = 24, 2, 60;
    /// Điểm lệch từng này trở lên thì coi như đường đang tính đã sai ở chỗ đó.
    back_doubt = 40, 10, 200;
    /// Khác 0 thì đi ngược dừng ở chỗ hai ghế liền nhau đều thấy đúng như đã tưởng.
    back_calm = 1, 0, 1;
    /// Nút trên đường chính dùng luôn điểm trong bảng khi điểm đó nhìn sâu hơn chừng này lượt. 0 là không.
    back_cut = 0, 0, 8;
    /// Khác 0 thì những gì học được về thứ tự nước lúc đi ngược không mang về cách tìm xuôi.
    back_apart = 0, 0, 1;
    /// 1 là tra kho thế đã biết chắc thắng ở mỗi nút, xem `known.rs`.
    known = 0, 0, 1;
    /// Dùng bao nhiêu phần bảng nhóm quân học từ ván của mình, 64 là đủ. Xem `shapes.rs`.
    shape = 0, 0, 128;
    /// Hệ số nhóm quân không vượt quá chừng này; 64 là chỉ bớt điểm chứ không thêm.
    shape_most = 64, 64, 96;
    /// Chỉ dùng bảng khi hai bên còn nhiều nhất chừng này Xe, Mã, Pháo.
    shape_heavy = 4, 0, 12;
    /// Chưa thấy gì về đối phương thì đoán họ hay sai tới đâu, từ 0 là chắc tay tới 1024.
    guess = 0, 0, 1024;
    /// Sau chừng này nước của đối phương thì chỉ tin những gì họ đã đi, thôi đoán theo `guess`. 0 là
    /// đoán mãi.
    doubt = 0, 0, 40;
    /// Nước yên tĩnh lùi về phía mình thì giảm độ sâu ít hơn, tính bằng phần 1024 của một lượt.
    retreat = 0, 0, 2048;
    /// Được kém thêm nhiều nhất chừng này khi mình đang thua.
    trap_desperate = 0, 0, 200;
    /// Đối phương mắc bẫy thì mình phải hơn thêm ít nhất chừng này.
    trap_gain = 0, 50, 500;
    /// Bên bị chiếu còn nhiều nhất chừng này nước đáp thì nhìn sâu thêm một lượt. 0 là tắt.
    few_replies = 0, 0, 4;
    /// Trước khi cắt theo điểm tĩnh thì xem có đang bị dọa chiếu bí không. Tốn thời gian ở mọi nút,
    /// nên 1 (mọi luồng) chỉ để giải cờ thế, còn 2 là giao cho một luồng phụ khi chơi cờ.
    mate_look = 0, 0, 2;
    /// Được kém nhiều nhất chừng này để đổi nhịp giữa nước dồn dập và nước khoan thai.
    vary = 0, 0, 60;
    /// Số ngẫu nhiên của ván, để hai ván giống nhau không đổi nhịp giống nhau.
    luck = 0, 0, 1000000;
    /// Bên đang tính coi ván hòa là thua chừng này điểm, nên chịu đánh tiếp để tìm thắng.
    dislike_draw = 0, 0, 300;
    /// Mỗi quân mạnh đổi đi thì bên ở gốc kém chừng này điểm, để tránh đổi quân cho hết cờ.
    tension = 0, 0, 100;
    /// Nhớ nước hay theo cả chỗ đứng của Tốt, phần 1024.
    soil = 176, 0, 2048;
    /// Quân đang bị dọa ăn thì nước chạy được thử sớm hơn, theo mỗi điểm sẽ mất.
    flee = 34, 0, 60;
    /// Nước yên tĩnh dọa bắt thêm quân thì thử sớm hơn, theo mỗi điểm sẽ được.
    press = 21, 0, 60;
    /// Nước dọa bắt thêm quân thì giảm độ sâu ít hơn, tính bằng phần 1024 của một lượt.
    press_deep = 0, 0, 2048;
    /// 1 là không bỏ nước dọa bắt thêm quân ở độ sâu thấp.
    press_keep = 0, 0, 1;
    /// Nước yên tĩnh đi vào chỗ mất quân thì thử muộn hơn chừng này.
    enter = 1_673, 0, 30000;
    /// Nước yên tĩnh có thể chiếu thì thử sớm hơn chừng này.
    give = 4_502, 0, 30000;
}

impl Tune {
    /// Phần của các nước trước, theo thứ tự một, hai, ba, bốn và sáu lượt.
    pub(crate) const fn follow(self) -> [i32; 5] {
        [
            self.follow_one,
            self.follow_two,
            self.follow_three,
            self.follow_far,
            self.follow_six,
        ]
    }

    /// Thêm phần gài bẫy, cho lúc ngồi đánh với người.
    pub const fn cunning(self) -> Self {
        Self {
            weave: 5,
            guess: 1024,
            trap: 25,
            trap_margin: 0,
            trap_gain: 80,
            trap_bold: 60,
            trap_desperate: 120,
            strike: 8,
            vary: 10,
            dislike_draw: 30,
            mate_look: 2,
            ..self
        }
    }
}

impl Tune {
    /// Có bù điểm tĩnh không.
    pub(crate) fn fixing(&self) -> bool {
        self.fix_soldiers > 0 || self.fix_sides > 0 || self.fix_follow > 0
    }
}

impl Default for Tune {
    fn default() -> Self {
        Self::BEST
    }
}
