//! Draft setup belongs to the client; Host remains the source of legal positions.
use dt_host::Start;
use dt_protocol::{Move, Side};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Standard,
    Pieces,
    Moves,
    Fen,
}

#[derive(Clone, Debug)]
pub struct StartDraft {
    pub mode: Mode,
    pub giver: Side,
    pub first: Option<Side>,
    pub pieces: String,
    pub moves: String,
    pub fen: String,
}
impl Default for StartDraft {
    fn default() -> Self {
        Self {
            mode: Mode::Standard,
            giver: Side::Red,
            first: None,
            pieces: "b0".into(),
            moves: "h2e2 h0g2".into(),
            fen: "4k4/R8/1R7/9/9/9/9/9/9/3K5 w".into(),
        }
    }
}
impl StartDraft {
    pub fn label(&self) -> &'static str {
        match self.mode {
            Mode::Standard => "Khai cuộc chuẩn",
            Mode::Pieces => "Chấp quân",
            Mode::Moves => "Chấp nước",
            Mode::Fen => "Cờ thế · FEN",
        }
    }

    pub fn field(&self) -> &str {
        match self.mode {
            Mode::Standard => "",
            Mode::Pieces => &self.pieces,
            Mode::Moves => &self.moves,
            Mode::Fen => &self.fen,
        }
    }

    pub fn field_mut(&mut self) -> Option<&mut String> {
        match self.mode {
            Mode::Standard => None,
            Mode::Pieces => Some(&mut self.pieces),
            Mode::Moves => Some(&mut self.moves),
            Mode::Fen => Some(&mut self.fen),
        }
    }

    pub fn set_giver(&mut self, giver: Side) {
        if self.giver != giver {
            self.pieces.clear();
            self.giver = giver;
        }
    }

    pub fn append(&mut self, s: &str) {
        if let Some(value) = self.field_mut() {
            for c in s.chars() {
                if value.len() >= 256 {
                    break;
                }
                if c.is_ascii_graphic() || c == ' ' {
                    value.push(c);
                } else if c.is_ascii_whitespace() {
                    value.push(' ');
                }
            }
        }
    }

    pub fn start(&self) -> Result<Option<Start>, String> {
        let fields = |s: &str| {
            s.split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        };
        Ok(match self.mode {
            Mode::Standard => None,
            Mode::Pieces => Some(Start::PieceOdds {
                giver: self.giver,
                remove: fields(&self.pieces),
                first: self.first,
            }),
            Mode::Moves => Some(Start::MoveOdds {
                moves: fields(&self.moves)
                    .iter()
                    .map(|s| s.parse::<Move>().map_err(|_| format!("Nước sai dạng: {s}")))
                    .collect::<Result<Vec<_>, _>>()?,
            }),
            Mode::Fen => Some(Start::Fen {
                fen: self.fen.trim().to_owned(),
            }),
        })
    }
}
