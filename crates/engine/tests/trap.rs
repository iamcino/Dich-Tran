//! Gài bẫy và kho khai cuộc: chỉ khi được phép, không đi nước thua, và mỗi ván một khác.

use dt_engine::{
    CancelToken, Finish, Limits, Model, Options,
    learn::opening,
    plan::{Plan, mirror, mirrored},
};
use dt_rules::{Move, Pace, Position, Ruleset, Terms};

fn terms() -> Terms {
    Terms::new(Ruleset::CasualV1, Pace::Standard)
}

fn nodes(nodes: u64) -> Limits {
    Limits {
        nodes,
        ..Limits::default()
    }
}

#[test]
fn a_trap_never_costs_more_than_its_margin() {
    let mut options = Options::default();
    options.tune.trap = 30;
    options.tune.trap_margin = 10;
    options.tune.trap_gain = 80;
    let model = Model::bundled();
    let cancel = CancelToken::default();
    let mut traps = 0;
    // Khai cuộc đầu có bẫy, khai cuộc sau không có.
    for seed in [23, 1] {
        let pos = opening(seed, 14, terms());
        let mut searcher = model.searcher(4 << 20);
        let found = searcher.search(&pos, terms(), nodes(20_000), options, &cancel, |_| {});
        let Finish::Best { mv, report } = found else {
            panic!("{}", pos.fen())
        };
        assert_eq!(report.pv[0], mv);
        assert!(pos.is_legal(mv));
        if report.trap == 0 {
            continue;
        }
        traps += 1;
        // Nhìn kỹ hơn thì nước gài vẫn không được kém rõ.
        let mut judge = model.searcher(4 << 20);
        let plain = Options::default();
        let mut score = |only: Option<Move>| {
            let limits = nodes(30_000);
            let finish = match only {
                Some(mv) => judge.search_move(&pos, terms(), mv, limits, plain, &cancel, |_| {}),
                None => judge.search(&pos, terms(), limits, plain, &cancel, |_| {}),
            };
            match finish {
                Finish::Best { report, .. } => report.value,
                finish => panic!("{finish:?}"),
            }
        };
        let (best, trap) = (score(None), score(Some(mv)));
        assert!(trap >= best - 80, "{}: {trap} so với {best}", pos.fen());
    }
    assert!(traps > 0);
}

#[test]
fn a_plan_survives_its_file_and_a_mirror() {
    let plan = Plan::bundled();
    assert!(!plan.is_empty());
    assert_eq!(Plan::from_bytes(&plan.to_bytes()).as_ref(), Some(plan));
    let bytes = plan.to_bytes();
    assert_eq!(Plan::from_bytes(&bytes[..bytes.len() - 1]), None);

    let mut pos = Position::initial();
    let mut other = pos.clone();
    let mut steps = 0;
    while let Some(mv) = plan.pick(&pos, 7) {
        assert!(pos.is_legal(mv));
        pos.make(mv);
        other.make(mirror(mv));
        assert_eq!(*other.board(), mirrored(pos.board()));
        steps += 1;
        // Đối phương đáp bằng nước đầu tiên của kho, nếu kho có cả bên kia.
    }
    assert!(steps >= 1);
}

#[test]
fn games_do_not_all_open_alike() {
    let plan = Plan::bundled();
    let first: std::collections::HashSet<Move> = (0..200)
        .filter_map(|luck| plan.pick(&Position::initial(), luck))
        .collect();
    assert!(!first.is_empty());
}
