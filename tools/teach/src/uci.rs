//! Nói chuyện với một engine ngoài qua UCI.

use std::{
    error::Error,
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use dt_rules::Move;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Teacher {
    Fairy,
    Pikafish,
    /// Engine của dự án, bản dựng nào cũng được, qua `cino-uci`. Không bao giờ là thầy.
    Cino,
}

impl Teacher {
    /// Tên này đứng đầu mọi tệp dữ liệu, để hai nguồn không bao giờ lẫn vào nhau.
    pub fn name(self) -> &'static str {
        match self {
            Teacher::Fairy => "fairy",
            Teacher::Pikafish => "pikafish",
            Teacher::Cino => "cino",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        [Teacher::Fairy, Teacher::Pikafish]
            .into_iter()
            .find(|t| t.name() == word)
    }
}

pub struct Answer {
    pub mv: Move,
    /// Điểm nhìn từ bên đến lượt.
    pub score: i32,
    pub mate: bool,
    /// Độ sâu engine báo ở dòng cuối.
    pub depth: u32,
}

pub struct Uci {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    teacher: Teacher,
}

impl Uci {
    /// Mạng của engine phải nằm cùng thư mục với tệp chạy.
    pub fn start(teacher: Teacher, path: &Path) -> Result<Self, Box<dyn Error>> {
        Self::start_with(teacher, path, 8)
    }

    /// Như [`Uci::start`], với bảng nhớ `hash` MiB.
    pub fn start_with(teacher: Teacher, path: &Path, hash: usize) -> Result<Self, Box<dyn Error>> {
        let path = path.canonicalize()?;
        let dir = path.parent().ok_or("thiếu thư mục engine")?;
        // Thiếu mạng thì Fairy-Stockfish lặng lẽ dùng cách chấm cũ, yếu hơn nhiều.
        let net = match teacher {
            Teacher::Fairy => Some(network(dir)?),
            Teacher::Pikafish | Teacher::Cino => None,
        };
        let mut child = Command::new(&path)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().ok_or("không ghi được vào engine")?;
        let output = BufReader::new(child.stdout.take().ok_or("không đọc được engine")?);
        let mut uci = Self {
            child,
            input,
            output,
            teacher,
        };
        uci.say("uci")?;
        uci.wait("uciok")?;
        if let Some(net) = net {
            uci.say(&format!("setoption name EvalFile value {net}"))?;
            uci.say("setoption name UCI_Variant value xiangqi")?;
        }
        uci.say(&format!("setoption name Hash value {hash}"))?;
        uci.say("setoption name Threads value 1")?;
        uci.say("isready")?;
        uci.wait("readyok")?;
        Ok(uci)
    }

    /// Quên ván cũ, và đợi xong hẳn để việc dọn bảng không ăn vào giờ của nước đầu.
    pub fn new_game(&mut self) -> Result<(), Box<dyn Error>> {
        self.say("ucinewgame")?;
        self.say("isready")?;
        self.wait("readyok")
    }

    pub fn say(&mut self, line: &str) -> std::io::Result<()> {
        writeln!(self.input, "{line}")
    }

    fn line(&mut self) -> Result<String, Box<dyn Error>> {
        let mut line = String::new();
        if self.output.read_line(&mut line)? == 0 {
            return Err("engine ngoài đã dừng".into());
        }
        Ok(line)
    }

    fn wait(&mut self, word: &str) -> Result<(), Box<dyn Error>> {
        while !self.line()?.starts_with(word) {}
        Ok(())
    }

    /// `limit` là phần sau chữ `go`, như `nodes 100`.
    pub fn think(
        &mut self,
        fen: &str,
        moves: &[Move],
        limit: &str,
    ) -> Result<Answer, Box<dyn Error>> {
        let moves: Vec<String> = moves.iter().map(|mv| self.write(*mv)).collect();
        self.say(&format!("position fen {fen} moves {}", moves.join(" ")))?;
        self.say(&format!("go {limit}"))?;
        let (mut score, mut mate, mut sure, mut depth) = (0, false, false, 0);
        loop {
            let line = self.line()?;
            let words: Vec<&str> = line.split_whitespace().collect();
            if let ["bestmove", mv, ..] = words[..] {
                let mv = self.read(mv)?;
                return Ok(Answer {
                    mv,
                    score,
                    mate,
                    depth,
                });
            }
            if let ["info", "depth", now, ..] = words[..] {
                depth = now.parse()?;
            }
            // Hết nút giữa chừng thì dòng cuối chỉ là cận trên hay cận dưới, có thể lệch rất xa.
            let bound = words.iter().any(|w| w.ends_with("bound"));
            if bound && sure {
                continue;
            }
            if let Some(at) = words.iter().position(|&w| w == "score")
                && let [kind, value, ..] = words[at + 1..]
            {
                let value: i32 = value.parse()?;
                sure = !bound;
                mate = kind == "mate";
                score = if mate { 3_000 * value.signum() } else { value };
            }
        }
    }

    /// Fairy-Stockfish đếm hàng từ 1, dự án và Pikafish đếm từ 0.
    pub fn write(&self, mv: Move) -> String {
        let text = mv.to_string();
        if self.teacher != Teacher::Fairy {
            return text;
        }
        let square = |s: &str| format!("{}{}", &s[..1], s[1..].parse::<u8>().unwrap_or(0) + 1);
        square(&text[..2]) + &square(&text[2..])
    }

    fn read(&self, text: &str) -> Result<Move, Box<dyn Error>> {
        if self.teacher != Teacher::Fairy {
            return text.parse().map_err(|_| format!("nước lạ: {text}").into());
        }
        let split = text[1..]
            .find(|c: char| c.is_ascii_alphabetic())
            .ok_or_else(|| format!("nước lạ: {text}"))?;
        let mut plain = String::new();
        for square in [&text[..=split], &text[split + 1..]] {
            let rank: u8 = square[1..].parse()?;
            plain += &format!("{}{}", &square[..1], rank - 1);
        }
        plain.parse().map_err(|_| format!("nước lạ: {text}").into())
    }
}

/// Tên tệp mạng cờ tướng nằm trong `dir`.
pub fn network(dir: &Path) -> Result<String, Box<dyn Error>> {
    let names = fs::read_dir(dir)?.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    names
        .into_iter()
        .find(|name| name.starts_with("xiangqi-") && name.ends_with(".nnue"))
        .ok_or_else(|| "thiếu mạng xiangqi-*.nnue cạnh Fairy-Stockfish".into())
}

impl Drop for Uci {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
