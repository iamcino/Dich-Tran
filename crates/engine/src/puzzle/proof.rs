//! Bằng chứng của lời giải và phần kiểm bằng chứng.
//!
//! Phần kiểm chỉ dùng `dt-rules`: đi lại từng nước, đòi đủ mọi nước đáp hợp lệ, và hỏi luật
//! ở từng thế. Bộ giải sai thì bằng chứng không qua được đây.

use std::{collections::BTreeMap, fmt};

use dt_rules::{Board, Color, Move, Outcome, Position, Reason, Ruleset, Terms, Winner};
use serde::{Deserialize, Serialize};

/// Một nước của bên công và mọi nước đáp hợp lệ, mỗi nước đáp kèm nước công kế tiếp.
/// Không có nước đáp nào nghĩa là đối phương đã hết nước đi.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WinNode {
    #[serde(rename = "move")]
    pub mv: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub replies: BTreeMap<String, WinNode>,
}

impl WinNode {
    pub fn new(mv: Move) -> Self {
        Self {
            mv: mv.to_string(),
            replies: BTreeMap::new(),
        }
    }
}

/// Mỗi thế mà bên giữ có thể phải trả lời (phần bàn cờ của FEN) và nước trả lời.
pub type HoldTable = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WinSummary {
    /// Số nước của bên công ở nhánh dài nhất.
    pub moves: u32,
    /// Số nước của bên công trong cả cây.
    pub nodes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProofError {
    BadMove(String),
    Illegal {
        mv: String,
        fen: String,
    },
    /// Có nước đáp hợp lệ mà bằng chứng bỏ sót, hoặc kể một nước không hợp lệ.
    Replies {
        fen: String,
    },
    /// Luật cho ván kết thúc khác với điều phải chứng minh.
    WrongEnd {
        fen: String,
        end: Outcome,
    },
    /// Bảng giữ hòa không có nước trả lời cho một thế có thể gặp.
    Missing {
        fen: String,
    },
    WrongSide,
    /// Bằng chứng giữ hòa chỉ có nghĩa với luật mà lặp mãi luôn là hòa.
    UnsupportedRules(Terms),
}

impl fmt::Display for ProofError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMove(mv) => write!(f, "nước đi sai dạng: {mv:?}"),
            Self::Illegal { mv, fen } => write!(f, "nước {mv} không hợp lệ ở {fen}"),
            Self::Replies { fen } => write!(f, "không đủ hoặc thừa nước đáp ở {fen}"),
            Self::WrongEnd { fen, end } => write!(
                f,
                "ván kết thúc {} ({}) ở {fen}",
                end.winner.as_str(),
                end.reason.as_str()
            ),
            Self::Missing { fen } => write!(f, "thiếu nước trả lời ở {fen}"),
            Self::WrongSide => f.write_str("bằng chứng không dành cho bên đến lượt"),
            Self::UnsupportedRules(terms) => write!(
                f,
                "không chứng minh giữ hòa được theo {}",
                terms.ruleset.as_str()
            ),
        }
    }
}

impl std::error::Error for ProofError {}

/// Kiểm cây thắng của bên đến lượt ở `pos`, theo đúng luật và lịch sử của ván.
pub fn verify_win(pos: &Position, terms: Terms, tree: &WinNode) -> Result<WinSummary, ProofError> {
    let side = pos.turn();
    let mut pos = pos.clone();
    let mut nodes = 0;
    let moves = win_node(&mut pos, terms, side, tree, &mut nodes)?;
    Ok(WinSummary { moves, nodes })
}

fn win_node(
    pos: &mut Position,
    terms: Terms,
    side: Color,
    node: &WinNode,
    nodes: &mut usize,
) -> Result<u32, ProofError> {
    if let Some(end) = pos.outcome_under(terms) {
        return Err(wrong_end(pos, end));
    }
    play(pos, &node.mv)?;
    *nodes += 1;
    let longest = match pos.outcome_under(terms) {
        Some(end) if out_of_moves(end, side) => {
            if !node.replies.is_empty() {
                return Err(ProofError::Replies { fen: pos.fen() });
            }
            0
        }
        Some(end) => return Err(wrong_end(pos, end)),
        None => {
            let legal = pos.legal_moves();
            let all = legal.len() == node.replies.len()
                && legal
                    .iter()
                    .all(|mv| node.replies.contains_key(&mv.to_string()));
            if !all {
                return Err(ProofError::Replies { fen: pos.fen() });
            }
            let mut longest = 0;
            for (reply, next) in &node.replies {
                play(pos, reply)?;
                longest = longest.max(win_node(pos, terms, side, next, nodes)?);
                pos.unmake();
            }
            longest
        }
    };
    pos.unmake();
    Ok(longest + 1)
}

/// Thay cho nước đi trong cây thắng theo luật thi đấu: thế này đã gặp trên cùng nhánh, bên công cứ đi lại
/// như lần đó. [`verify_win`] không nhận, nên cây như vậy không bao giờ lọt vào luật thường.
pub const AGAIN: &str = "=";

/// Cây có nhánh thắng nhờ bên thủ phạm luật lặp không.
pub fn needs_ruling(tree: &WinNode) -> bool {
    tree.mv == AGAIN || tree.replies.values().any(needs_ruling)
}

/// Kiểm cây thắng của bên đến lượt, kể cả cây có [`AGAIN`], bằng cách đánh thật tới khi trọng tài xử xong
/// theo `terms`: bên công đi theo cây, bên thủ thử mọi nước, gặp [`AGAIN`] thì đi tiếp từ chỗ thế đó xuất
/// hiện trước. Trả về số ván đã đánh, hoặc `None` khi quá `most` nước.
pub fn verify_by_playing(
    pos: &Position,
    terms: Terms,
    tree: &WinNode,
    most: usize,
) -> Result<Option<usize>, ProofError> {
    let mut left = most;
    let mut games = 0;
    let mut line = Vec::new();
    let done = play_out(
        &mut pos.clone(),
        terms,
        tree,
        &mut line,
        &mut left,
        &mut games,
    )?;
    Ok(done.then_some(games))
}

/// `line` là các thế bên công đã đến lượt trong ván này cùng nhánh cây của chúng.
fn play_out<'a>(
    pos: &mut Position,
    terms: Terms,
    node: &'a WinNode,
    line: &mut Vec<(u64, &'a WinNode)>,
    left: &mut usize,
    games: &mut usize,
) -> Result<bool, ProofError> {
    let side = pos.turn();
    let won = |end: &Outcome| {
        end.winner
            == if side == Color::Red {
                Winner::Red
            } else {
                Winner::Black
            }
    };
    if let Some(end) = pos.outcome_under(terms) {
        *games += 1;
        return if won(&end) {
            Ok(true)
        } else {
            Err(wrong_end(pos, end))
        };
    }
    let node = match node.mv.as_str() {
        AGAIN => {
            let before = line.iter().rev().find(|(key, _)| *key == pos.key());
            before
                .ok_or_else(|| ProofError::Missing { fen: pos.fen() })?
                .1
        }
        _ => node,
    };
    if *left == 0 {
        return Ok(false);
    }
    *left -= 1;
    line.push((pos.key(), node));
    play(pos, &node.mv)?;
    let mut done = true;
    if let Some(end) = pos.outcome_under(terms) {
        *games += 1;
        if !won(&end) {
            return Err(wrong_end(pos, end));
        }
    } else {
        for mv in pos.legal_moves() {
            let next = node.replies.get(&mv.to_string());
            let next = next.ok_or_else(|| ProofError::Replies { fen: pos.fen() })?;
            pos.make(mv);
            done = play_out(pos, terms, next, line, left, games)?;
            pos.unmake();
            if !done {
                break;
            }
        }
    }
    pos.unmake();
    line.pop();
    Ok(done)
}

/// Kiểm bảng giữ: theo bảng này thì `side` không bao giờ hết nước đi, đối phương đi gì cũng vậy.
/// Trả số thế trong bảng thật sự gặp.
///
/// Chỉ nhận `casual-v1`. Ở đó ván không ai hết nước thì chắc chắn hòa (lặp ba lần hoặc 120
/// lượt không bắt quân), nên không thua mãi nghĩa là hòa trở lên. Hai bộ luật thi đấu còn xử
/// chiếu dai và đuổi dai, bảng này không đủ để kết luận.
pub fn verify_hold(
    pos: &Position,
    terms: Terms,
    side: Color,
    table: &HoldTable,
) -> Result<usize, ProofError> {
    if terms.ruleset != Ruleset::CasualV1 {
        return Err(ProofError::UnsupportedRules(terms));
    }
    let start =
        Position::from_board(*pos.board(), pos.turn()).expect("thế đang có luôn dựng lại được");
    let mut waiting = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    if start.turn() == side {
        waiting.push(start);
    } else {
        after_replies(&start, &mut waiting);
    }
    while let Some(mut pos) = waiting.pop() {
        let text = board_text(pos.board());
        if seen.contains(&text) {
            continue;
        }
        if !pos.has_legal_move() {
            return Err(ProofError::WrongEnd {
                fen: pos.fen(),
                end: pos.outcome_under(terms).expect("hết nước là hết ván"),
            });
        }
        let mv = table
            .get(&text)
            .ok_or_else(|| ProofError::Missing { fen: pos.fen() })?;
        play(&mut pos, mv)?;
        after_replies(&pos, &mut waiting);
        seen.insert(text);
    }
    Ok(seen.len())
}

/// Mọi thế sau một nước của bên đến lượt, bỏ lịch sử. Rỗng khi bên đó hết nước.
fn after_replies(pos: &Position, out: &mut Vec<Position>) {
    for mv in pos.legal_moves() {
        let mut next = pos.clone();
        next.make(mv);
        out.push(
            Position::from_board(*next.board(), next.turn()).expect("nước hợp lệ cho thế hợp lệ"),
        );
    }
}

fn play(pos: &mut Position, mv: &str) -> Result<(), ProofError> {
    let parsed: Move = mv.parse().map_err(|_| ProofError::BadMove(mv.to_owned()))?;
    pos.try_make(parsed).map_err(|_| ProofError::Illegal {
        mv: mv.to_owned(),
        fen: pos.fen(),
    })
}

fn wrong_end(pos: &Position, end: Outcome) -> ProofError {
    ProofError::WrongEnd {
        fen: pos.fen(),
        end,
    }
}

/// `side` thắng vì đối phương hết nước đi, không phải vì đối phương phạm luật lặp.
fn out_of_moves(end: Outcome, side: Color) -> bool {
    let winner = match side {
        Color::Red => Winner::Red,
        Color::Black => Winner::Black,
    };
    end.winner == winner && matches!(end.reason, Reason::Checkmate | Reason::NoMoves)
}

/// Phần bàn cờ của FEN, đủ để phân biệt các thế cùng bên đến lượt.
pub(super) fn board_text(board: &Board) -> String {
    let mut text = String::with_capacity(40);
    for (i, row) in board.chunks(9).enumerate() {
        if i > 0 {
            text.push('/');
        }
        let mut empty = 0;
        for &cell in row {
            if cell == 0 {
                empty += 1;
                continue;
            }
            if empty > 0 {
                text.push_str(&empty.to_string());
                empty = 0;
            }
            let letter = char::from(b"kabnrcp"[usize::from(cell.unsigned_abs()) - 1]);
            text.push(if cell > 0 {
                letter.to_ascii_uppercase()
            } else {
                letter
            });
        }
        if empty > 0 {
            text.push_str(&empty.to_string());
        }
    }
    text
}
