//! Bện các kỹ năng lại: một bức tranh chung về ván, và một chỗ quyết định chung.
//!
//! Trước đây mỗi kỹ năng tự đổi nước đi, với phần được phép kém của riêng nó. Ở đây mọi kỹ năng cùng
//! chấm một danh sách nước, tính bằng cùng một đơn vị là điểm mong được thêm, và cùng tiêu một ngân
//! sách. Mỗi kỹ năng vừa đọc vừa ghi [`Mood`]:
//!
//! - **Biết địch** ghi đối phương mất bao nhiêu điểm và khi nào. Nó định mọi kỹ năng khác được liều
//!   tới đâu, được dùng bao nhiêu thời gian, và ghét hòa tới đâu. Đầu ván coi đối phương là người
//!   chắc tay, chỉ liều dần khi thật sự thấy họ sai.
//! - **Gài** tính bằng lợi khi họ mắc, nhân tỉ lệ họ đã mắc trong ván này.
//! - **Nhịp độ** thích nhịp mà đối phương này hay sai, dồn dập hay khoan thai.
//! - **Đòn kết liễu** thấy gần ra đòn thì báo cho gài và nhịp độ dồn thêm.
//! - **Điểm yếu** là một bảng chung theo ô cờ: kỹ năng nào thấy chỗ yếu của đối phương thì ghi vào,
//!   mọi kỹ năng cùng đọc để dồn quân tới đó. Bảng còn qua nhiều nước, phai dần nếu không ai thấy
//!   lại. Cách tìm chính vẫn quyết định sau cùng: nước nào kém quá ngân sách thì không được chọn.
//! - **Bỏ phiếu**: mỗi kỹ năng chấm riêng, không thấy điểm của nhau, rồi mới so. Chỗ yếu do một kỹ
//!   năng thấy chỉ là lời báo, có kỹ năng khác thấy theo cách riêng của nó thì mới được dùng. Đổi
//!   nước chỉ khi đủ phiếu thuận và không ai phủ quyết; không đủ thì đi nước của cách tìm chính.
//!   Lá phiếu nặng nhẹ theo số lần kỹ năng đó đã đúng trong ván.
//! - **Nhẫn**: lùi một bước biển rộng trời cao. Chưa có đòn thì khuyên đưa quân đứng xấu nhất ra chỗ
//!   thoáng hơn, để đòn cho lúc chín. Có đòn rồi thì thôi lên tiếng, nên không thành thụ động.
//! - **Ngũ hành** (`weave` là 5) định ai đang dẫn: Mộc ra quân, Hỏa tấn công và gài, Thổ giữ chắc,
//!   Kim dứt điểm, Thủy đọc đối thủ và đổi nhịp. Hành đang dẫn nặng nhất, sinh thì chuyền sức cho
//!   hành sau, khắc thì ghìm bớt chứ không gạt bỏ, nên không lá phiếu nào mất hẳn.
//! - **Ghế đối phương** (`weave` là 6): nhường thử một lượt để thấy đường thắng của họ, ghi các ô
//!   trên đường đó cho mọi kỹ năng cùng thấy. Gài thì chờ ngay trên đường, thủ thì chặn đường. Rồi
//!   ngồi hẳn vào ghế họ, đếm xem bao nhiêu nước nhìn ổn mà thua sau mỗi nước của mình.
//! - **Khó đoán** chỉ chọn giữa những nước gần ngang nhau.

use dt_rules::{Move, Position};

use crate::attack::wins;
use crate::search::{MATE_BOUND, Options, Report, Run};
use crate::trap::{Foe, GLANCES, LOSING, scatter};

/// Kém đi ít hơn chừng này thì chỉ là hai lần tính lệch nhau, không phải lỗi.
const NOISE: i32 = 30;
/// Một nước chỉ tính mất nhiều nhất chừng này.
const SLIP: i32 = 120;
/// Mất trung bình chừng này mỗi nước là người hay sai.
const CARELESS: i32 = 15;
/// Một nước của đối phương đếm bằng chừng này, để phai dần mà không mất phần lẻ.
const UNIT: i32 = 64;
/// Đòn thí thấy hơn cách tìm thường chừng này thì coi như gần ra đòn.
const NEAR: i32 = 100;
/// Một ô yếu nhiều nhất chừng này.
const SURE: i32 = 100;
/// Dồn thêm quân vào các ô yếu thì được tính nhiều nhất chừng này điểm.
const PRESS: i32 = 12;

/// Những người bỏ phiếu. Cách tìm chính, với mạng làm nền, có tiếng nói qua cái giá của mỗi nước.
/// Theo thứ tự: gài, nhịp độ, điểm yếu, người xem lại bằng engine gốc, luật, đòn kết liễu, nhẫn, ghế đối
/// phương, chặn đường thắng của họ.
const VOTERS: usize = 9;
const SECOND: usize = 3;
const RULES: usize = 4;
const SEAT: usize = 7;
/// Một phiếu thuận hết mức. Phiếu chống cùng cỡ, mang dấu trừ.
const VOTE: i32 = 1024;
/// Mong được thêm ít nhất chừng này điểm thì mới đổi nước.
const LEAST: i32 = 3;
/// Từ chừng này trở lên thì mới tính là thuận.
const FOR: i32 = VOTE / 4;

/// Ai thấy chỗ yếu. Hai người thấy theo hai cách thì mới tin.
const BY_TAKING: u8 = 1;
const BY_STRIKE: u8 = 2;
const BY_TRAP: u8 = 4;
const BY_GUARDS: u8 = 8;
const BY_SEARCH: u8 = 16;

/// Năm hành theo vòng tương sinh: Mộc, Hỏa, Thổ, Kim, Thủy. Mỗi hành sinh hành kế, khắc hành cách
/// một.
const WOOD: usize = 0;
const FIRE: usize = 1;
const EARTH: usize = 2;
const METAL: usize = 3;
const WATER: usize = 4;
/// Mỗi người bỏ phiếu thuộc hành nào.
const ELEMENT: [usize; VOTERS] = [FIRE, WATER, FIRE, EARTH, EARTH, METAL, WOOD, WATER, EARTH];
/// Sức của hành đang dẫn, hành nó sinh, hành nó khắc, hành khắc nó, hành sinh ra nó, phần 1024.
const CYCLE: [i32; 5] = [1536, 1229, 512, 768, 1024];

/// Hành nào dẫn ở thế này: ra quân thì Mộc, gần ra đòn hay cờ tàn thì Kim, đang hơn thì Thổ giữ
/// thành quả, đối phương hay sai thì Hỏa đánh, còn lại thì Thủy đọc và lái thế.
fn leader(pos: &Position, value: i32, mood: &Mood) -> usize {
    let strong = pos
        .board()
        .iter()
        .filter(|cell| matches!(cell.abs(), 4..=6));
    let strong = strong.count();
    if mood.heat > 0 || strong <= 5 {
        METAL
    } else if value >= 150 {
        EARTH
    } else if pos.ply() < 20 && strong == 12 {
        WOOD
    } else if mood.careless() >= 400 {
        FIRE
    } else {
        WATER
    }
}

/// Sức của hành `element` khi `lead` đang dẫn.
fn strength(lead: usize, element: usize) -> i32 {
    CYCLE[(element + 5 - lead) % 5]
}

/// Điều các kỹ năng cùng biết về ván này. Hết ván là quên.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mood {
    /// Số nước của đối phương sau nước khoan thai và nước dồn dập của mình, và số điểm họ mất.
    asked: [i32; 2],
    lost: [i32; 2],
    baits: i32,
    bitten: i32,
    /// Nước vừa rồi của mình: có gài không, có dồn không.
    baited: bool,
    pressed: bool,
    /// Còn mấy nước nữa thì thôi coi là gần ra đòn.
    heat: i32,
    /// Điểm của mình ở lượt trước.
    value: i32,
    guess: i32,
    /// Đã xem đối phương đi mấy nước, và sau mấy nước thì thôi đoán theo `guess`. 0 là đoán mãi.
    watched: i32,
    doubt: i32,
    /// Chắc tới đâu rằng ô này là chỗ yếu của đối phương.
    weak: [i32; 90],
    /// Những ai đã thấy chỗ yếu đó.
    seen_by: [u8; 90],
    /// Chỉ tin chỗ yếu có hai người thấy.
    checked: bool,
    /// Mỗi người đã thuận cho nước được đi mấy lần, và mấy lần trong đó mình không kém đi.
    voted: [i32; VOTERS],
    right: [i32; VOTERS],
    /// Những người vừa thuận cho nước vừa đi.
    backers: [bool; VOTERS],
    /// Nước mà lối dám thí muốn đi.
    daring: Option<Move>,
}

impl Default for Mood {
    fn default() -> Self {
        Self {
            asked: [0; 2],
            lost: [0; 2],
            baits: 0,
            bitten: 0,
            baited: false,
            pressed: false,
            heat: 0,
            value: 0,
            guess: 0,
            watched: 0,
            doubt: 0,
            weak: [0; 90],
            seen_by: [0; 90],
            checked: false,
            voted: [0; VOTERS],
            right: [0; VOTERS],
            backers: [false; VOTERS],
            daring: None,
        }
    }
}

impl Mood {
    /// Ghi nước đối phương vừa đi, theo điểm của mình trước và sau nước đó.
    pub(crate) fn watch(&mut self, before: i32, value: i32, bite: i32) {
        self.value = value;
        self.heat = (self.heat - 1).max(0);
        let baited = std::mem::take(&mut self.baited);
        let backers = std::mem::take(&mut self.backers);
        if before.abs() >= MATE_BOUND || value.abs() >= MATE_BOUND {
            return;
        }
        for (index, _) in backers.iter().enumerate().filter(|(_, backed)| **backed) {
            self.voted[index] += 1;
            self.right[index] += i32::from(value >= before - NOISE / 2);
        }
        self.watched += 1;
        // Nước gần đây nặng hơn, để đối phương đổi sức giữa ván là thấy ngay.
        for number in self.asked.iter_mut().chain(&mut self.lost) {
            *number -= *number / 12;
        }
        let pace = usize::from(self.pressed);
        self.asked[pace] += UNIT;
        self.lost[pace] += UNIT * (value - before - NOISE).clamp(0, SLIP);
        self.baits += i32::from(baited);
        self.bitten += i32::from(baited && value - before >= bite);
    }

    /// Đối phương hay sai tới đâu, từ 0 là chắc tay tới 1024. Chưa thấy gì thì theo `guess`.
    fn careless(&self) -> i32 {
        let (asked, lost) = (
            self.asked.iter().sum::<i32>(),
            self.lost.iter().sum::<i32>(),
        );
        // Lời đoán ban đầu nhạt dần, nếu không thì người không sai nước nào vẫn bị coi là hay sai.
        let prior = if self.doubt > 0 {
            8 * UNIT * (self.doubt - self.watched).max(0) / self.doubt
        } else {
            8 * UNIT
        };
        let shown = (lost / CARELESS * 1024 + prior * self.guess) / (asked + prior).max(1);
        let shown = shown.min(1024);
        // Sai những chỗ rẻ mà cứ né được bẫy thì có khi là giả heo ăn thịt hổ, đừng liều theo.
        (shown * (8 * self.bitten + 8) / (self.baits + 8)).min(1024)
    }

    /// Một số, giảm còn một phần tư khi gặp người chắc tay.
    fn scaled(&self, most: i32) -> i32 {
        most * (256 + self.careless() * 3 / 4) / 1024
    }

    /// Phần 1024 số lần họ mắc khi mình gài. Chưa gài đủ thì đoán theo mức hay sai của họ.
    fn bite(&self) -> i32 {
        let guess = 64 + self.careless() * 3 / 4;
        (self.bitten * 1024 + 4 * guess) / (self.baits + 4)
    }

    /// Đối phương mất thêm bao nhiêu điểm mỗi nước khi mình đi theo nhịp này.
    fn tempo(&self, pressing: bool) -> i32 {
        let all = self.lost.iter().sum::<i32>() / (self.asked.iter().sum::<i32>() + 8 * UNIT);
        let pace = usize::from(pressing);
        (self.lost[pace] + 6 * UNIT * all) / (self.asked[pace] + 6 * UNIT) - all
    }

    /// Các con số cho lần tìm này. Gặp người chắc tay thì dành gần hết sức cho cách tìm chính; đang
    /// hơn thì mới ghét hòa, đang kém thì hòa là tốt.
    pub(crate) fn tuned(&self, mut options: Options, ripe: bool) -> Options {
        let tune = &mut options.tune;
        if self.doubt > 0 {
            // Người không sai thì gài chỉ tốn thời gian: trả gần hết lại cho cách tìm chính.
            let careless = self.careless();
            tune.trap = tune.trap * (64 + careless * 15 / 16) / 1024;
            tune.strike = tune.strike * (512 + careless / 2) / 1024;
        } else {
            tune.trap = self.scaled(tune.trap);
        }
        tune.trap = tune.trap.max(2);
        tune.strike = if ripe { tune.strike } else { 0 };
        tune.dislike_draw = match self.value {
            ..=-50 => 0,
            50.. => tune.dislike_draw,
            _ => self.scaled(tune.dislike_draw),
        };
        options
    }

    /// Đòn kết liễu chưa ra, nhưng `found` là điểm mà lối dám thí thấy được.
    pub(crate) fn near_miss(&mut self, found: &Report, value: i32) {
        self.daring = found.pv.first().copied();
        if found.value - value < NEAR {
            return;
        }
        self.heat = 3;
        for mv in found.pv.iter().step_by(2).take(4) {
            self.expose(mv.to(), 30, BY_STRIKE);
        }
    }

    /// Sức nặng lá phiếu của người thứ `index`, theo số lần đã đúng.
    fn trust(&self, index: usize) -> i32 {
        (self.right[index] + 4) * 1024 / (self.voted[index] + 5)
    }

    /// Chỗ yếu đã được kiểm chéo, nếu đang đòi kiểm.
    fn weakness(&self, sq: usize) -> i32 {
        if self.checked && self.seen_by[sq].count_ones() < 2 {
            0
        } else {
            self.weak[sq]
        }
    }

    fn expose(&mut self, sq: u8, sure: i32, by: u8) {
        self.seen_by[usize::from(sq)] |= by;
        let weak = &mut self.weak[usize::from(sq)];
        *weak = (*weak + sure).min(SURE);
    }

    /// Xem lại bảng ở thế mới: phai dần, bỏ chỗ không còn quân, rồi ghi những chỗ thấy ngay được.
    fn look_over(&mut self, pos: &Position) {
        let (board, sign) = (pos.board(), pos.turn().sign());
        let guards = board
            .iter()
            .filter(|&&cell| matches!(cell * sign, -3..=-2))
            .count();
        for (sq, weak) in self.weak.iter_mut().enumerate() {
            let palace = matches!(sq % 9, 3..=5) && (sq / 9 <= 2 || sq / 9 >= 7);
            *weak = if board[sq] * sign < 0 || palace {
                *weak * 3 / 4
            } else {
                0
            };
            if board[sq] * sign == -1 {
                // Tướng thiếu Sĩ Tượng thì càng thiếu càng yếu.
                *weak = (*weak + 8 * (4 - guards.min(4)) as i32).min(SURE);
                if guards < 4 {
                    self.seen_by[sq] |= BY_GUARDS;
                }
            }
            if *weak == 0 {
                self.seen_by[sq] = 0;
            }
        }
        for mv in pos.legal_moves() {
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            if board[to] != 0 && wins(board, from, to, 200) {
                self.expose(mv.to(), 15, BY_TAKING);
            }
        }
    }

    /// Quân của bên đến lượt đang nhắm vào các ô yếu nhiều tới đâu.
    fn aim(&self, pos: &Position) -> i32 {
        let mut seen = [0i32; 90];
        let targets = pos.legal_moves();
        targets
            .iter()
            .for_each(|mv| seen[usize::from(mv.to())] += 1);
        let pairs = seen.iter().enumerate();
        pairs
            .map(|(sq, seen)| self.weakness(sq) * seen.min(&2))
            .sum()
    }
}

/// Bên đến lượt có thoáng quân không: quân mạnh đứng bí nhất tính nặng gấp ba. Nhiều nhất chừng
/// mười hai điểm.
fn room(pos: &Position) -> i32 {
    let mut free = [0i32; 90];
    let moves = pos.legal_moves();
    moves
        .iter()
        .for_each(|mv| free[usize::from(mv.from())] += 1);
    let (board, sign) = (pos.board(), pos.turn().sign());
    let strong = (0..90).filter(|&sq| matches!(board[sq] * sign, 4..=6));
    let each: Vec<i32> = strong.map(|sq| free[sq].min(8)).collect();
    let worst = each.iter().min().copied().unwrap_or(0);
    (3 * worst + each.iter().sum::<i32>()) / 6
}

/// Mình đang giữ được bao nhiêu ô trên đường thắng của đối phương, mỗi ô ba điểm. `next` là thế sau
/// nước của mình, `again` là thế đó nhưng tới lượt mình. Nước họ muốn mà không đi được nữa thì tính
/// như ba ô.
fn bars(next: &Position, again: &Position, plan: &[Move]) -> i32 {
    let Some(first) = plan.first() else { return 0 };
    let mut held = 0;
    if !next.legal_moves().contains(first) {
        held += 3;
    }
    let reach = again.legal_moves();
    for step in plan {
        held += i32::from(reach.iter().any(|mv| mv.to() == step.to()));
    }
    3 * held
}

impl Run<'_> {
    /// Mọi kỹ năng cùng chấm các nước không kém quá ngân sách chung, rồi đổi `report` sang nước
    /// được nhiều nhất.
    pub(crate) fn weave(&mut self, foe: &mut Option<Box<Foe>>, report: &mut Report) {
        let tune = self.options().tune;
        let (best, value, depth) = (report.pv[0], report.value, report.depth as i32);
        let foe = foe.get_or_insert_with(|| Box::new(Foe::new()));
        foe.watch(self.position(), self.terms(), value, tune.trap_gain);
        foe.mood.guess = tune.guess;
        foe.mood.doubt = tune.doubt;
        if value.abs() >= MATE_BOUND || depth < 8 {
            return;
        }
        let shared = tune.weave > 1;
        let voting = tune.weave > 2;
        if shared {
            foe.mood.checked = voting;
            foe.mood.look_over(self.position());
            for mv in report.pv.iter().step_by(2).skip(1).take(3) {
                foe.mood.expose(mv.to(), 15, BY_SEARCH);
            }
        }
        let mood = foe.mood;
        let aim = mood.aim(self.position());
        let small = mood.scaled(tune.vary);
        let mut budget = small + tune.trap_bold * mood.careless() / 1024;
        if value < LOSING {
            // Đằng nào cũng đang thua thì càng thua càng liều.
            budget += (LOSING - value).min(tune.trap_desperate);
        } else {
            // Chưa thua thì liều gì cũng không được rơi xuống thế thua.
            budget = budget.min(value - LOSING);
        }
        let floor = value - budget;
        if voting {
            return self.vote(foe, report, floor, small);
        }
        let (ply, luck) = (self.position().ply() as u64, u64::from(tune.luck as u32));
        // Mỗi đoạn năm nước, lúc dồn lúc thả, không theo quy luật nào nhìn ra được.
        let wave = scatter(luck, ply / 10).is_multiple_of(2);
        let mut chosen = (0, 0u32, best, self.forcing(best));
        let mut plain = chosen;
        let (mut first, mut lure) = (true, 0);
        let mut moves = self.position().legal_moves();
        moves.retain(|&mv| mv != best);
        moves.insert(0, best);
        for mv in moves {
            if self.out_of_time() {
                break;
            }
            if mv != best && !self.reaches(&[mv], depth - 5, floor) {
                continue;
            }
            let mut next = self.position().clone();
            next.make(mv);
            if next.outcome_under(self.terms()).is_some() {
                continue;
            }
            let pressing = self.forcing(mv);
            let (hope, fooled, lured) = self.bait(foe, mv, &next, value, depth);
            let mut worth = hope * mood.bite() / 1024;
            if shared {
                // Nhử được quân về đúng chỗ đang yếu thì bẫy đáng hơn.
                worth += worth * mood.weakness(usize::from(lured)) / (2 * SURE);
                let mut again = next.clone();
                again.pass();
                worth += ((mood.aim(&again) - aim) / 8).clamp(-PRESS, PRESS);
            }
            worth += mood.tempo(pressing);
            if mood.heat > 0 && pressing {
                worth += worth / 4 + 5;
            }
            if pressing == wave {
                worth += small / 2;
            }
            worth += (scatter(luck ^ ply, u64::from(mv.from()) << 8 | u64::from(mv.to()))
                % (small as u64 / 2 + 1)) as i32;
            if !first && worth <= chosen.0 {
                continue;
            }
            let price = match mv == best {
                true => Some(0),
                false => self.price(mv, depth - 1, value, floor),
            };
            if let Some(price) = price
                && (first || worth - price > chosen.0)
            {
                chosen = (worth - price, fooled, mv, pressing);
                lure = lured;
            }
            if mv == best {
                plain = chosen;
                // Hơn chút xíu thì chỉ là hai lần tính lệch nhau, chưa đáng đổi nước.
                chosen.0 += LEAST;
            }
            first = false;
        }
        if !self.confirmed(chosen.2, report, floor) {
            chosen = plain;
            lure = 0;
        }
        report.trap = chosen.1;
        foe.mood.baited = chosen.1 > 0;
        foe.mood.pressed = chosen.3;
        if chosen.1 > 0 {
            foe.mood.expose(lure, 20, BY_TRAP);
        }
        self.settle(chosen.2, report, floor);
    }

    /// Đổi `report` sang `mv`.
    fn settle(&self, mv: Move, report: &mut Report, floor: i32) {
        if mv != report.pv[0] {
            report.pv = vec![mv];
            report.value = floor;
        }
    }

    /// Nước được chọn trong nhiều nước thì dễ là nước được tính lầm cao lên, nên xem lại một lần
    /// nữa cho sâu bằng nước của cách tìm chính.
    fn confirmed(&mut self, mv: Move, report: &Report, floor: i32) -> bool {
        mv == report.pv[0] || self.reaches(&[mv], report.depth as i32 + 1, floor)
    }

    /// Mỗi kỹ năng chấm riêng từng nước, so với nước của cách tìm chính, rồi bỏ phiếu. Chiếu hết đã
    /// chứng minh thì đi luôn từ trước, không tới đây.
    fn vote(&mut self, foe: &mut Foe, report: &mut Report, floor: i32, small: i32) {
        let tune = self.options().tune;
        let (best, value, depth) = (report.pv[0], report.value, report.depth as i32);
        let mood = foe.mood;
        let aim = mood.aim(self.position());
        let (ply, luck) = (self.position().ply() as u64, u64::from(tune.luck as u32));
        let wave = scatter(luck, ply / 10).is_multiple_of(2);
        let mut moves = self.position().legal_moves();
        moves.retain(|&mv| mv != best);
        moves.insert(0, best);
        // Điểm của nước hay nhất dưới mắt từng người, để so các nước khác với nó.
        let mut base = None;
        let mut chosen = (LEAST, 0u32, best, self.forcing(best), [false; VOTERS]);
        let mut plain_choice = chosen;
        let patient = tune.weave > 3 && mood.heat == 0 && value.abs() < 300;
        let mut lure = 0;
        // Ở ghế đối phương, sau nước của cách tìm chính.
        let mut seat = None;
        let lead = (tune.weave > 4).then(|| match tune.lead {
            1..=5 => tune.lead as usize - 1,
            _ => leader(self.position(), value, &mood),
        });
        let plan = match tune.weave > 5 {
            true => self.their_plan(depth - 4),
            false => None,
        };
        // Đường của họ chỉ đáng lo khi nó làm mình kém đi thật.
        let plan = plan.map_or(Vec::new(), |(line, score)| match score < value - NOISE {
            true => line.into_iter().step_by(2).take(3).collect(),
            false => Vec::new(),
        });
        for mv in moves {
            if self.out_of_time() {
                break;
            }
            if mv != best && !self.reaches(&[mv], depth - 5, floor) {
                continue;
            }
            let mut next = self.position().clone();
            next.make(mv);
            if next.outcome_under(self.terms()).is_some() {
                continue;
            }
            let pressing = self.forcing(mv);
            let (hope, fooled, lured) = self.bait(foe, mv, &next, value, depth);
            // Bẫy nằm ngay trên đường họ muốn đi thì dễ mắc hơn.
            let waiting = plan.iter().any(|step| step.to() == lured);
            let hope = if waiting { hope * 3 / 2 } else { hope };
            let mut again = next.clone();
            again.pass();
            let tempo = mood.tempo(pressing) + if pressing == wave { small / 2 } else { 0 };
            let tempo = tempo + if mood.heat > 0 && pressing { 5 } else { 0 };
            let own = [
                hope * mood.bite() / 1024,
                tempo,
                (mood.aim(&again) - aim) / 8,
                0,
                // Lặp lại thế cũ khi đang hơn là để đối phương thoát.
                if value > 0 && next.repetitions() > 1 {
                    -value
                } else {
                    0
                },
                if mood.daring == Some(mv) { 20 } else { 0 },
                if patient && !pressing {
                    room(&again)
                } else {
                    0
                },
                0,
                bars(&next, &again, &plan),
            ];
            let Some((mark, plain)) = base else {
                base = Some((own, None));
                (chosen.1, lure) = (fooled, lured);
                plain_choice = chosen;
                continue;
            };
            let mut looked: Option<i32> = plain;
            // Mỗi người một cỡ điểm, nên đưa hết về phiếu.
            const SIZE: [i32; VOTERS] = [30, 8, 10, 60, 30, 20, 6, 20, 8];
            let mut votes: [i32; VOTERS] =
                std::array::from_fn(|i| ((own[i] - mark[i]) * VOTE / SIZE[i]).clamp(-VOTE, VOTE));
            // Được thêm bao nhiêu điểm, theo từng người và theo số lần họ đã đúng.
            let hoped: i32 = (0..VOTERS)
                .map(|i| {
                    let more = (own[i] - mark[i]).clamp(-60, 200) * mood.trust(i) / 1024;
                    // Sinh: hành đứng trước cũng thấy hay thì đỡ thêm một phần tư.
                    let fed = lead.is_some()
                        && (0..VOTERS)
                            .any(|j| (ELEMENT[j] + 1) % 5 == ELEMENT[i] && votes[j] >= FOR);
                    let more = if fed && more > 0 { more * 5 / 4 } else { more };
                    more * lead.map_or(1024, |lead| strength(lead, ELEMENT[i])) / 1024
                })
                .sum();
            // Ngồi sang ghế đối phương tốn thời gian, nên chỉ khi nước này gần được chọn.
            let hoped = match tune.seat > 0 && hoped > chosen.0 - SIZE[SEAT] {
                true => {
                    let known = match seat {
                        Some(known) => known,
                        None => self.their_seat(best, &plan, value, depth),
                    };
                    seat = Some(known);
                    let more = self.their_seat(mv, &plan, value, depth) - known;
                    let more = more * (256 + mood.careless() * 3 / 4) / 1024;
                    votes[SEAT] = (more * VOTE / SIZE[SEAT]).clamp(-VOTE, VOTE);
                    let turn = lead.map_or(1024, |lead| strength(lead, ELEMENT[SEAT]));
                    hoped + more.clamp(-60, 60) * mood.trust(SEAT) / 1024 * turn / 1024
                }
                false => hoped,
            };
            if hoped <= chosen.0 {
                continue;
            }
            // Người thứ hai xem lại bằng cách khác hẳn, chỉ khi nước này có cơ được chọn.
            if looked.is_none() {
                let mut plain = self.position().clone();
                plain.make(best);
                looked = foe.second_look(&plain, self.terms()).map(|v| -v);
            }
            base = Some((mark, looked));
            let second = foe.second_look(&next, self.terms()).map(|v| -v);
            if let (Some(second), Some(plain)) = (second, looked) {
                votes[SECOND] = ((second - plain) * VOTE / SIZE[SECOND]).clamp(-VOTE, VOTE);
            }
            let agreed = votes.iter().filter(|vote| **vote >= FOR).count();
            if agreed < 2 || votes[SECOND] <= -VOTE || votes[RULES] <= -VOTE {
                continue;
            }
            let Some(price) = self.price(mv, depth - 1, value, floor) else {
                continue;
            };
            let worth = hoped - price;
            if worth > chosen.0 {
                let backers = votes.map(|vote| vote >= FOR);
                chosen = (worth, fooled, mv, pressing, backers);
                lure = lured;
            }
        }
        if !self.confirmed(chosen.2, report, floor) {
            chosen = plain_choice;
            lure = 0;
        }
        report.trap = chosen.1;
        foe.mood.baited = chosen.1 > 0;
        foe.mood.pressed = chosen.3;
        foe.mood.backers = chosen.4;
        if chosen.1 > 0 {
            foe.mood.expose(lure, 20, BY_TRAP);
        }
        self.settle(chosen.2, report, floor);
    }

    /// Ngồi vào ghế đối phương sau `mv`: trong các nước đáp nhìn ổn, có bao nhiêu nước thật ra thua,
    /// và mỗi nước như vậy cho mình thêm bao nhiêu. Nước nằm trên đường họ muốn đi, nước bắt quân
    /// và nước tiến là những nước tay người hay đi, nên nặng hơn.
    fn their_seat(&mut self, mv: Move, plan: &[Move], value: i32, depth: i32) -> i32 {
        let least = self.options().tune.trap_gain;
        let mut next = self.position().clone();
        next.make(mv);
        let ahead = next.turn().sign();
        let mut replies: Vec<(i32, Move)> = next
            .legal_moves()
            .iter()
            .map(|&reply| {
                let (from, to) = (i32::from(reply.from()) / 9, i32::from(reply.to()) / 9);
                let wanted = plan.contains(&reply);
                let forward = (from - to) * i32::from(ahead) > 0;
                let takes = next.board()[usize::from(reply.to())] != 0;
                let weight = 1 + 3 * i32::from(wanted) + 2 * i32::from(takes) + i32::from(forward);
                (weight, reply)
            })
            .collect();
        replies.sort_by_key(|(weight, _)| -weight);
        let (mut fine, mut won) = (0, 0);
        let mut seen = 0;
        for (weight, reply) in replies {
            // Nhìn hai lượt đã thấy hỏng thì chẳng ai đi.
            if seen >= self.options().tune.seat || self.gain(&[mv, reply], 4, value, least) > 0 {
                continue;
            }
            seen += 1;
            fine += weight;
            won += weight
                * self
                    .gain(&[mv, reply], (depth - 4).max(6), value, least)
                    .min(200);
            if self.out_of_time() {
                return 0;
            }
        }
        won / fine.max(1)
    }

    /// Lợi trung bình khi đối phương trả lời như người nghĩ nông, số độ sâu cùng mắc, và ô mà nước
    /// mắc bẫy đi tới.
    fn bait(
        &mut self,
        foe: &mut Foe,
        mv: Move,
        next: &Position,
        value: i32,
        depth: i32,
    ) -> (i32, u32, u8) {
        let least = self.options().tune.trap_gain;
        let (mut hope, mut fooled, mut lured) = (0, 0u32, 0);
        let mut known: Vec<(Move, i32)> = Vec::new();
        for (index, reply) in foe.glances(next, self.terms()).into_iter().enumerate() {
            let Some(reply) = reply else { continue };
            let gain = match known.iter().find(|(mv, _)| *mv == reply) {
                Some(&(_, gain)) => gain,
                None => {
                    let gain = self.gain(&[mv, reply], depth - 3, value, least);
                    known.push((reply, gain));
                    gain
                }
            };
            hope += gain * foe.share(index);
            if gain > 0 {
                fooled += 1;
                lured = reply.to();
            }
        }
        let total: i32 = (0..GLANCES).map(|index| foe.share(index)).sum();
        (hope / total.max(1024), fooled, lured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Đối phương đi `moves` nước, mất `loss` điểm ở mỗi nước.
    fn after(mood: &mut Mood, moves: usize, loss: i32) {
        for _ in 0..moves {
            mood.watch(0, loss, 80);
        }
    }

    #[test]
    fn boldness_follows_what_the_opponent_shows() {
        let mut mood = Mood::default();
        assert_eq!(mood.careless(), 0);
        after(&mut mood, 10, 20);
        assert_eq!(mood.careless(), 0, "chênh nhỏ chỉ là sai số");
        after(&mut mood, 10, 100);
        let bold = mood.careless();
        assert!(bold > 500, "{bold}");
        // Giả yếu lúc đầu rồi đánh chắc thì sự liều phải nguội đi.
        after(&mut mood, 20, 0);
        assert!(mood.careless() < bold / 2);
    }

    #[test]
    fn dodged_baits_make_cheap_mistakes_suspect() {
        let (mut honest, mut sly) = (Mood::default(), Mood::default());
        for (mood, step) in [(&mut honest, 100), (&mut sly, 50)] {
            for turn in 0..16 {
                mood.baited = turn % 2 == 0;
                mood.watch(0, step, 80);
            }
        }
        assert!(honest.bite() > sly.bite());
        assert!(honest.careless() > 2 * sly.careless());
    }

    #[test]
    fn a_weak_point_needs_two_witnesses() {
        let mut mood = Mood {
            checked: true,
            ..Mood::default()
        };
        mood.expose(4, 30, BY_TAKING);
        assert_eq!(mood.weakness(4), 0);
        mood.expose(4, 30, BY_TAKING);
        assert_eq!(
            mood.weakness(4),
            0,
            "cùng một người thấy hai lần thì vẫn là một"
        );
        mood.expose(4, 30, BY_STRIKE);
        assert_eq!(mood.weakness(4), 90);
    }

    #[test]
    fn every_element_keeps_a_voice() {
        for lead in 0..5 {
            assert!((0..5).all(|element| strength(lead, element) >= 512));
            // Hành được sinh thì mạnh, hành bị khắc thì ghìm.
            assert!(strength(lead, (lead + 1) % 5) > strength(lead, (lead + 2) % 5));
        }
        // Thủy khắc Hỏa, và Kim sinh Thủy.
        assert_eq!(strength(WATER, FIRE), 512);
        assert_eq!(strength(METAL, WATER), 1229);
        let mood = Mood::default();
        assert_eq!(leader(&Position::initial(), 0, &mood), WOOD);
        assert_eq!(leader(&Position::initial(), 200, &mood), EARTH);
    }

    #[test]
    fn draws_are_welcome_when_worse() {
        let options = Options {
            tune: crate::Tune::default().cunning(),
            ..Options::default()
        };
        let at = |value| {
            let mood = Mood {
                value,
                ..Mood::default()
            };
            mood.tuned(options, false).tune
        };
        assert_eq!(at(-200).dislike_draw, 0);
        assert!(at(0).dislike_draw < at(100).dislike_draw);
        assert_eq!(at(0).strike, 0);
    }
}
