//! Kho khai cuộc của riêng engine: ở mỗi thế đầu ván, những nước dẫn đối thủ vào chỗ dễ sai.
//!
//! Kho do `dt-teach plan` dựng từ chính các lần tìm của engine này, không chép từ sách hay kho ván
//! nào. Mỗi nước có một phần, máy bốc theo phần đó nên các ván không giống nhau.
//!
//! Tệp gồm nhiều thế nối nhau, xếp theo mã thế tăng dần: mã thế 8 byte, số nước 1 byte, rồi mỗi
//! nước 3 byte là ô đi, ô đến và phần. Số nhiều byte viết từ byte thấp.

use std::sync::OnceLock;

use dt_rules::{Board, Move, Position};

/// Nước đi kèm phần của nó.
pub type Choices = Vec<(Move, u8)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    spots: Vec<(u64, Choices)>,
}

impl Plan {
    pub fn new(mut spots: Vec<(u64, Choices)>) -> Self {
        spots.sort_unstable_by_key(|spot| spot.0);
        spots.dedup_by_key(|spot| spot.0);
        Self { spots }
    }

    /// Kho kèm ứng dụng. Cách dựng lại ở `models/plan.json`.
    pub fn bundled() -> &'static Self {
        static PLAN: OnceLock<Plan> = OnceLock::new();
        PLAN.get_or_init(|| {
            Plan::from_bytes(include_bytes!("../models/plan.bin")).unwrap_or_default()
        })
    }

    pub fn len(&self) -> usize {
        self.spots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spots.is_empty()
    }

    pub fn from_bytes(mut bytes: &[u8]) -> Option<Self> {
        let mut spots = Vec::new();
        while !bytes.is_empty() {
            let (key, rest) = bytes.split_first_chunk::<8>()?;
            let (&count, rest) = rest.split_first()?;
            let (moves, rest) = rest.split_at_checked(usize::from(count) * 3)?;
            let moves = moves
                .chunks_exact(3)
                .map(|mv| Some((Move::new(mv[0], mv[1])?, mv[2])))
                .collect::<Option<Choices>>()?;
            spots.push((u64::from_le_bytes(*key), moves));
            bytes = rest;
        }
        spots
            .is_sorted_by(|a, b| a.0 < b.0)
            .then_some(Self { spots })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (key, moves) in &self.spots {
            bytes.extend(key.to_le_bytes());
            bytes.push(moves.len() as u8);
            for (mv, share) in moves {
                bytes.extend([mv.from(), mv.to(), *share]);
            }
        }
        bytes
    }

    fn at(&self, key: u64) -> Option<&Choices> {
        let index = self.spots.binary_search_by_key(&key, |spot| spot.0).ok()?;
        Some(&self.spots[index].1)
    }

    /// Nước bốc được ở `pos` với số ngẫu nhiên `luck`. Soi gương trái phải cũng tính là một thế.
    pub fn pick(&self, pos: &Position, luck: u64) -> Option<Move> {
        let draw = |choices: &Choices| {
            let total: u64 = choices.iter().map(|(_, share)| u64::from(*share)).sum();
            let mut left = luck.checked_rem(total)?;
            choices.iter().find_map(|&(mv, share)| {
                let here = left < u64::from(share);
                left = left.saturating_sub(u64::from(share));
                here.then_some(mv)
            })
        };
        let mv = match self.at(pos.key()) {
            Some(choices) => draw(choices),
            None => {
                let other = Position::from_board(mirrored(pos.board()), pos.turn()).ok()?;
                draw(self.at(other.key())?).map(mirror)
            }
        };
        mv.filter(|&mv| pos.is_legal(mv))
    }
}

/// Nước ở phía bên kia bàn.
pub fn mirror(mv: Move) -> Move {
    let flip = |sq: u8| sq / 9 * 9 + 8 - sq % 9;
    Move::new(flip(mv.from()), flip(mv.to())).unwrap_or(mv)
}

/// Bàn cờ nhìn trong gương.
pub fn mirrored(board: &Board) -> Board {
    let mut other = *board;
    for row in other.chunks_exact_mut(9) {
        row.reverse();
    }
    other
}
