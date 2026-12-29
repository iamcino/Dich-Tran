//! Engine với cấu hình chơi thật: nước luôn hợp lệ, dừng đúng lúc, không đi khi hết ván.

mod common;

use std::time::{Duration, Instant};

use common::{Rng, game, quiet_game, small_positions};
use dt_engine::{
    CancelToken, Finish, Level, Limits, Options, Report, Searcher, evaluate, mate_distance,
};
use dt_protocol::Score;
use dt_rules::{Color, Move, Pace, Position, Reason, Ruleset, Terms, Winner};

const CASUAL: Terms = Terms {
    ruleset: Ruleset::CasualV1,
    pace: Pace::Standard,
    edition: Terms::EDITION,
};

fn nodes(nodes: u64) -> Limits {
    Limits {
        nodes,
        ..Limits::default()
    }
}

fn search(searcher: &mut Searcher, pos: &Position, terms: Terms, limits: Limits) -> Finish {
    let cancel = CancelToken::default();
    searcher.search(pos, terms, limits, Options::default(), &cancel, |_| {})
}

fn best(pos: &Position, terms: Terms, limits: Limits) -> (Move, Report) {
    match search(&mut Searcher::new(1 << 20), pos, terms, limits) {
        Finish::Best { mv, report } => (mv, report),
        finish => panic!("{}: {finish:?}", pos.fen()),
    }
}

/// Nước hợp lệ, và cả biến chính đi lại được bằng luật mà không đi qua thế đã hết ván.
fn check(pos: &Position, terms: Terms, mv: Move, report: &Report) {
    assert!(pos.is_legal(mv), "{}: {mv}", pos.fen());
    assert!(report.pv.first().is_none_or(|&first| first == mv));
    let mut line = pos.clone();
    for &mv in &report.pv {
        assert_eq!(
            line.outcome_under(terms),
            None,
            "{} {:?}",
            pos.fen(),
            report.pv
        );
        line.try_make(mv)
            .unwrap_or_else(|e| panic!("{} {:?}: {e}", pos.fen(), report.pv));
    }
}

/// Nghìn thế lấy từ ván ngẫu nhiên, có đủ lịch sử, xoay vòng ba bộ luật.
#[test]
fn a_thousand_positions_never_give_an_illegal_move() {
    let mut rng = Rng(0x2026_1227);
    let mut searcher = Searcher::new(1 << 20);
    let rulesets = [Ruleset::CasualV1, Ruleset::Wxf2018, Ruleset::Cxa2020];
    let (mut checked, mut checks, mut fallbacks, mut openings) = (0, 0, 0, 0);
    while checked < 1_000 {
        let terms = Terms::new(rulesets[openings % 3], Pace::Standard);
        openings += 1;
        let mut pos = Position::initial();
        for ply in 0..160 {
            if pos.outcome_under(terms).is_some() {
                break;
            }
            if ply % 4 == 3 && checked < 1_000 {
                // Có lần không đủ nút cho vòng đầu, để đường dự phòng cũng được thử.
                let budget = [5, 400, 2_000][checked % 3];
                let Finish::Best { mv, report } = search(&mut searcher, &pos, terms, nodes(budget))
                else {
                    panic!("ván chưa hết mà không có nước: {}", pos.fen());
                };
                check(&pos, terms, mv, &report);
                assert!(report.nodes <= budget);
                checked += 1;
                checks += usize::from(pos.in_check());
                fallbacks += usize::from(report.depth == 0);
            }
            let moves = pos.legal_moves();
            pos.make(moves[rng.below(moves.len())]);
        }
    }
    assert!(checks > 10 && fallbacks > 100, "{checks} {fallbacks}");
}

#[test]
fn evaluation_flips_with_the_colors() {
    for (name, pos) in small_positions() {
        let mut board = [0i8; 90];
        let mut mirror = [0i8; 90];
        for (sq, &cell) in pos.board().iter().enumerate() {
            board[(9 - sq / 9) * 9 + sq % 9] = -cell;
            mirror[sq / 9 * 9 + 8 - sq % 9] = cell;
        }
        let flipped = Position::from_board(board, pos.turn().opposite()).unwrap();
        let mirrored = Position::from_board(mirror, pos.turn()).unwrap();
        assert_eq!(evaluate(&pos), evaluate(&flipped), "{name}");
        assert_eq!(evaluate(&pos), evaluate(&mirrored), "{name}");
        // Điểm trên dây luôn nghiêng Đỏ, nên đổi màu thì đổi dấu.
        let limits = nodes(3_000);
        let (_, here) = best(&pos, CASUAL, limits);
        let (_, there) = best(&flipped, CASUAL, limits);
        if here.depth == there.depth && here.depth <= 2 {
            assert_eq!(here.value, there.value, "{name}");
        }
    }
}

#[test]
fn finds_short_mates_and_reports_the_distance() {
    // Đỏ có hai Xe, chiếu hết ngay.
    let pos = game("4k4/R8/1R7/9/9/9/9/9/9/3K5 w", &[]);
    let (mv, report) = best(&pos, CASUAL, nodes(20_000));
    assert_eq!(mate_distance(report.value), Some(1));
    assert_eq!(report.score(Color::Red), Score::Mate(1));
    let mut end = pos.clone();
    end.make(mv);
    assert_eq!(end.outcome_under(CASUAL).unwrap().winner, Winner::Red);
    // Cùng thế nhưng Đen đi: Đen thua sau hai lượt, dấu vẫn nghiêng Đỏ.
    let pos = game("4k4/R8/1R7/8p/9/9/9/9/9/3K5 w", &["d0d1"]);
    let (_, report) = best(&pos, CASUAL, nodes(20_000));
    assert_eq!(report.score(Color::Black), Score::Mate(2));
}

/// Đang hơn quân thì không đi vào thế lặp lần ba, đang kém quân thì đi vào.
#[test]
fn repetition_is_avoided_when_winning_and_taken_when_losing() {
    let shuffle = ["i1i2", "d9d8", "i2i1", "d8d9", "i1i2", "d9d8", "i2i1"];
    let won = game("3k5/9/9/9/9/4p4/9/9/8R/4K4 w", &shuffle);
    // Đen đi d8d9 thì lặp lần ba, và đó là lối thoát duy nhất khỏi thế thua.
    let (mv, report) = best(&won, CASUAL, nodes(30_000));
    assert_eq!((mv.to_string().as_str(), report.value), ("d8d9", 0));

    let mut two = won.clone();
    two.unmake();
    let (mv, report) = best(&two, CASUAL, nodes(30_000));
    assert_ne!(mv.to_string(), "i2i1");
    assert!(report.value > 300);
}

/// Kém quân nhưng chiếu mãi được: hòa trong luật thường, bị cấm trong luật thi đấu.
#[test]
fn perpetual_check_saves_only_a_casual_game() {
    let pos = game("4k4/R8/8b/9/6b2/9/9/p1p1p1p2/6p2/5K3 w", &[]);
    let value = |ruleset| {
        best(&pos, Terms::new(ruleset, Pace::Standard), nodes(60_000))
            .1
            .value
    };
    assert_eq!(value(Ruleset::CasualV1), 0);
    assert!(value(Ruleset::Wxf2018) < -100);
    assert!(value(Ruleset::Cxa2020) < -100);
}

#[test]
fn a_finished_game_gives_no_move() {
    let mated = game("3aka3/9/9/9/9/9/9/9/9/3K5 w", &[]);
    let wxf = Terms::new(Ruleset::Wxf2018, Pace::Standard);
    let finish = search(&mut Searcher::new(0), &mated, wxf, nodes(100));
    let Finish::Over(end) = finish else {
        panic!("{finish:?}");
    };
    assert_eq!(end.reason, Reason::NoWinningChance);
    let quiet = quiet_game(120);
    assert!(matches!(
        search(&mut Searcher::new(0), &quiet, CASUAL, nodes(100)),
        Finish::Over(_)
    ));
}

#[test]
fn the_same_budget_gives_the_same_answer() {
    let mut reused = Searcher::new(1 << 20);
    for (_, pos) in small_positions().iter().take(10) {
        let limits = nodes(20_000);
        let (mv, first) = best(pos, CASUAL, limits);
        // Bảng còn đầy dữ liệu của lần tìm trước cũng không được làm đổi kết quả.
        let Finish::Best { mv: again, report } = search(&mut reused, pos, CASUAL, limits) else {
            panic!();
        };
        assert_eq!(mv, again);
        assert_eq!(
            (first.value, &first.pv, first.depth, first.nodes),
            (report.value, &report.pv, report.depth, report.nodes)
        );
    }
}

#[test]
fn stops_on_time_and_on_cancel() {
    let pos = Position::initial();
    let limits = Limits {
        time: Some(Duration::from_millis(80)),
        ..Limits::default()
    };
    let started = Instant::now();
    let (mv, report) = best(&pos, CASUAL, limits);
    assert!(started.elapsed() < Duration::from_millis(600));
    check(&pos, CASUAL, mv, &report);

    let cancel = CancelToken::default();
    let mut depths = Vec::new();
    // Hủy ngay giữa lần tìm: không trả nước, dù đã có vòng tìm xong.
    let finish = Searcher::new(1 << 20).search(
        &pos,
        CASUAL,
        Limits::default(),
        Options::default(),
        &cancel,
        |report| {
            depths.push(report.depth);
            if report.depth == 3 {
                cancel.cancel();
            }
        },
    );
    assert_eq!(finish, Finish::Cancelled);
    assert_eq!(depths, [1, 2, 3]);
}

/// Thế đã lặp nhiều trong luật Trung Quốc là lúc phân xử chậm nhất.
#[test]
fn slow_tournament_rulings_do_not_break_the_time_limit() {
    let terms = Terms::new(Ruleset::Cxa2020, Pace::Standard);
    let line = [
        "h2e2", "h9g7", "h0g2", "i9h9", "i0h0", "b9c7", "h0h6", "c6c5", "h6g6", "g7e8", "g6h6",
        "e8g7", "h6g6", "g7e8", "g6h6", "e8g7",
    ];
    let pos = game(&Position::initial().fen(), &line);
    let limits = Limits {
        time: Some(Duration::from_millis(100)),
        ..Limits::default()
    };
    let started = Instant::now();
    let (mv, report) = best(&pos, terms, limits);
    check(&pos, terms, mv, &report);
    // Rộng hơn nhiều so với lúc chạy thật, vì đây là bản debug và máy CI có thể bận.
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn levels_grow_in_strength() {
    let [easy, medium, hard, ..] = Level::ALL.map(|level| level.limits());
    assert!(easy.nodes < medium.nodes && medium.nodes < hard.nodes);
    assert!(easy.time < medium.time && medium.time < hard.time);
    let names = ["easy", "medium", "hard", "auto", "master"];
    for (level, name) in Level::ALL.into_iter().zip(names) {
        assert_eq!(serde_json::to_value(level).unwrap(), name);
        assert_eq!(level.as_str(), name);
    }
    // Người chơi được phần nhiều ở Dễ, ngang tay ở Khó, và Kiện tướng không giữ tỉ lệ nào.
    let wanted = |level: Level, points| level.wanted(points).unwrap();
    for points in [0, 600, 1_500, 3_000] {
        assert!(wanted(Level::Easy, points) > wanted(Level::Medium, points));
        assert!(wanted(Level::Medium, points) > 50 && wanted(Level::Hard, points) <= 50);
        assert!((52..=66).contains(&wanted(Level::Auto, points)));
        assert_eq!(Level::Master.wanted(points), None);
    }
    assert!(wanted(Level::Auto, 400) > wanted(Level::Auto, 1_800));
    // Dễ vẫn phải tìm xong ít nhất một vòng ở khai cuộc.
    let (_, report) = best(&Position::initial(), CASUAL, nodes(easy.nodes));
    assert!(report.depth >= 1);
}
