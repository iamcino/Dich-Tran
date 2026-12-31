//! Nguồn gốc của dữ liệu và mạng. Mỗi tệp dữ liệu có một bản kê `<tệp>.nguon` ghi mã SHA-256 của
//! chính nó và của mạng đã chấm điểm nó. Lệnh luyện tính lại các mã này và từ chối tệp không có bản
//! kê, sai mã, thầy lạ, hoặc hai nguồn trộn nhau. Tên tệp không quyết định gì.

use std::{
    fmt::Write as _,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::Result;

/// Mạng `xiangqi-c07e94a5c7cb.nnue` của Fairy-Stockfish. Thầy ngoài duy nhất được dùng.
pub const TEACHER: &str = "c07e94a5c7cbeae443ed79a8fa412875d833a7f8e04333815e39729c59d52e11";

/// Ai chấm điểm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Fairy-Stockfish với mạng [`TEACHER`].
    Fairy,
    /// Engine của dự án, với một mạng của dự án.
    Own,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Fairy => "fairy",
            Kind::Own => "own",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        [Kind::Fairy, Kind::Own]
            .into_iter()
            .find(|k| k.name() == word)
    }
}

/// Ai chấm và chấm thế nào, giống nhau cho mọi tệp của một lần chạy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub kind: Kind,
    /// Tên tệp mạng đã chấm.
    pub net: String,
    pub net_sha256: String,
    /// Commit của engine đã chấm, `không rõ` khi không chứng minh được.
    pub engine: String,
    /// Số nút mỗi nước và hạt giống đầu tiên, `không rõ` khi không chứng minh được.
    pub nodes: String,
    pub seed: String,
    /// Mã các tệp gốc, khi dữ liệu được chấm lại từ thế có sẵn.
    pub from: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub label: Label,
    pub sha256: String,
    pub samples: u64,
    pub date: String,
}

impl Manifest {
    fn text(&self) -> String {
        let label = &self.label;
        let mut text = format!(
            "sha256 = {}\nso_the = {}\nloai = {}\nmang = {}\nmang_sha256 = {}\nengine = {}\nnut = {}\nhat_giong = {}\nngay = {}\n",
            self.sha256,
            self.samples,
            label.kind.name(),
            label.net,
            label.net_sha256,
            label.engine,
            label.nodes,
            label.seed,
            self.date
        );
        for from in &label.from {
            let _ = writeln!(text, "tu = {from}");
        }
        text
    }

    fn parse(text: &str) -> Result<Self> {
        let all = |name: &str| -> Vec<String> {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .filter(|(key, _)| key.trim() == name)
                .map(|(_, value)| value.trim().to_owned())
                .collect()
        };
        let one = |name: &str| match &all(name)[..] {
            [value] if !value.is_empty() => Ok(value.clone()),
            _ => Err(format!("bản kê phải có đúng một dòng {name}")),
        };
        Ok(Self {
            sha256: one("sha256")?,
            samples: one("so_the")?.parse()?,
            date: one("ngay")?,
            label: Label {
                kind: Kind::parse(&one("loai")?).ok_or("bản kê có loại lạ")?,
                net: one("mang")?,
                net_sha256: one("mang_sha256")?,
                engine: one("engine")?,
                nodes: one("nut")?,
                seed: one("hat_giong")?,
                from: all("tu"),
            },
        })
    }
}

fn beside(file: &Path) -> PathBuf {
    let mut path = file.as_os_str().to_owned();
    path.push(".nguon");
    path.into()
}

/// Ghi bản kê cho một tệp vừa làm xong.
pub fn record(file: &Path, label: &Label) -> Result<Manifest> {
    record_on(file, label, &today())
}

/// Như [`record`], cho tệp làm từ ngày khác. Không ghi đè bản kê đã có.
pub fn record_on(file: &Path, label: &Label, date: &str) -> Result<Manifest> {
    allowed(label)?;
    let size = fs::metadata(file)?.len();
    if !size.is_multiple_of(crate::BYTES as u64) {
        return Err(format!("{} không phải tệp dữ liệu", file.display()).into());
    }
    let manifest = Manifest {
        label: label.clone(),
        sha256: hash(file)?,
        samples: size / crate::BYTES as u64,
        date: date.to_owned(),
    };
    let mut out = File::create_new(beside(file))?;
    std::io::Write::write_all(&mut out, manifest.text().as_bytes())?;
    Ok(manifest)
}

fn allowed(label: &Label) -> Result<()> {
    let hex = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    match label.kind {
        Kind::Fairy if label.net_sha256 != TEACHER => {
            Err("mạng thầy không phải mạng được phép dùng".into())
        }
        Kind::Own if label.net_sha256 == TEACHER => {
            Err("mạng của thầy ngoài không phải mạng của dự án".into())
        }
        _ if !hex(&label.net_sha256) => Err("thiếu mã SHA-256 của mạng đã chấm điểm".into()),
        _ => Ok(()),
    }
}

/// Kiểm mọi tệp trước khi luyện. Trả bản kê theo đúng thứ tự.
pub fn check(files: &[&str], kind: Kind) -> Result<Vec<Manifest>> {
    let manifests = known(files)?;
    for (file, manifest) in files.iter().zip(&manifests) {
        if manifest.label.kind != kind {
            let (is, want) = (manifest.label.kind.name(), kind.name());
            return Err(format!("{file} là dữ liệu {is}, lệnh này chỉ nhận {want}").into());
        }
    }
    Ok(manifests)
}

/// Như [`check`], cho cả hai loại. Dùng khi chỉ lấy thế để chấm lại.
pub fn known(files: &[&str]) -> Result<Vec<Manifest>> {
    let mut manifests = Vec::new();
    for file in files {
        let path = Path::new(file);
        let text = fs::read_to_string(beside(path))
            .map_err(|_| format!("{file} không có bản kê nguồn gốc"))?;
        let manifest = Manifest::parse(&text).map_err(|e| format!("{file}: {e}"))?;
        allowed(&manifest.label).map_err(|e| format!("{file}: {e}"))?;
        if hash(path)? != manifest.sha256 {
            return Err(format!("{file} không khớp mã trong bản kê").into());
        }
        manifests.push(manifest);
    }
    Ok(manifests)
}

/// Ghi gốc gác của mạng vừa luyện: mạng mẹ và mã từng tệp dữ liệu, để lần ngược được cả chuỗi.
pub fn record_net(net: &Path, parent: Option<&[u8]>, data: &[Manifest]) -> Result<()> {
    let mut text = format!(
        "sha256 = {}\nme_sha256 = {}\n",
        hash(net)?,
        parent.map_or("không có".to_owned(), hash_bytes)
    );
    for manifest in data {
        let label = &manifest.label;
        let _ = writeln!(
            text,
            "du_lieu = {} {} {} {}",
            manifest.sha256,
            manifest.samples,
            label.kind.name(),
            label.net_sha256
        );
    }
    Ok(fs::write(beside(net), text)?)
}

/// Commit của kho chứa `path`, có `+` khi mã đã bị sửa. `không rõ` khi không phải kho git.
pub fn commit(path: &Path) -> String {
    let git = |args: &[&str]| {
        let dir = path.parent()?;
        let done = Command::new("git").arg("-C").arg(dir).args(args).output();
        let done = done.ok().filter(|done| done.status.success())?;
        Some(String::from_utf8_lossy(&done.stdout).trim().to_owned())
    };
    match git(&["rev-parse", "HEAD"]) {
        None => "không rõ".into(),
        Some(head) => {
            let clean = git(&["status", "--porcelain", "--untracked-files=no"]);
            head + if clean.is_some_and(|c| c.is_empty()) {
                ""
            } else {
                "+"
            }
        }
    }
}

/// Ngày UTC, dạng 2026-12-31.
pub fn today() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs());
    // Đổi số ngày thành ngày tháng theo lịch Gregory, tính năm bắt đầu từ tháng 3.
    let days = (secs / 86_400) as i64 + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn hash(file: &Path) -> Result<String> {
    let mut file = File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut sha = Sha256::default();
    let mut buffer = vec![0; 1 << 20];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(sha.finish()),
            n => sha.update(&buffer[..n]),
        }
    }
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut sha = Sha256::default();
    sha.update(bytes);
    sha.finish()
}

/// SHA-256 theo FIPS 180-4, tự viết để không thêm thư viện.
struct Sha256 {
    state: [u32; 8],
    block: Vec<u8>,
    length: u64,
}

const ROUNDS: [u32; 64] = constants();

/// 32 bit đầu phần lẻ của căn bậc ba 64 số nguyên tố đầu tiên.
const fn constants() -> [u32; 64] {
    let mut out = [0; 64];
    let (mut n, mut found) = (2u64, 0);
    while found < 64 {
        let (mut d, mut prime) = (2, true);
        while d * d <= n {
            if n % d == 0 {
                prime = false;
            }
            d += 1;
        }
        if prime {
            out[found] = root(n, 3);
            found += 1;
        }
        n += 1;
    }
    out
}

/// 32 bit đầu phần lẻ của căn bậc `power` của `n`, tìm bằng chia đôi trên số nguyên.
const fn root(n: u64, power: u32) -> u32 {
    let goal = (n as u128) << (32 * power);
    let (mut low, mut high) = (0u128, 1u128 << 37);
    while high - low > 1 {
        let mid = (low + high) / 2;
        let value = if power == 3 {
            mid * mid * mid
        } else {
            mid * mid
        };
        if value <= goal {
            low = mid;
        } else {
            high = mid;
        }
    }
    low as u32
}

impl Default for Sha256 {
    fn default() -> Self {
        Self {
            state: [2, 3, 5, 7, 11, 13, 17, 19].map(|n| root(n, 2)),
            block: Vec::with_capacity(64),
            length: 0,
        }
    }
}

impl Sha256 {
    fn update(&mut self, mut bytes: &[u8]) {
        self.length += bytes.len() as u64;
        while !bytes.is_empty() {
            let take = bytes.len().min(64 - self.block.len());
            self.block.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            if self.block.len() == 64 {
                self.mix();
            }
        }
    }

    fn mix(&mut self) {
        let mut w = [0u32; 64];
        for (word, bytes) in w.iter_mut().zip(self.block.chunks_exact(4)) {
            *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let small = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let large = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            w[i] = w[i - 16]
                .wrapping_add(small)
                .wrapping_add(w[i - 7])
                .wrapping_add(large);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (k, w) in ROUNDS.iter().zip(w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(*k)
                .wrapping_add(w);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e) = (g, f, e, d.wrapping_add(t1));
            (d, c, b, a) = (c, b, a, t1.wrapping_add(t2));
        }
        for (old, new) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *old = old.wrapping_add(new);
        }
        self.block.clear();
    }

    fn finish(mut self) -> String {
        let bits = self.length * 8;
        self.update(&[0x80]);
        while self.block.len() != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        self.state
            .iter()
            .map(|word| format!("{word:08x}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("dt-nguon-{}-{n}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn data(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, vec![7; crate::BYTES * 3]).unwrap();
            path
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn label(kind: Kind, net_sha256: &str) -> Label {
        Label {
            kind,
            net: "mang".into(),
            net_sha256: net_sha256.into(),
            engine: "abc".into(),
            nodes: "800".into(),
            seed: "5".into(),
            from: Vec::new(),
        }
    }

    #[test]
    fn hashes_like_the_standard() {
        let of = |text: &str| hash_bytes(text.as_bytes());
        assert_eq!(
            of(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            of("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            of("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hash_bytes(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn trains_only_on_files_whose_source_is_proven() {
        let dir = Dir::new();
        // Tên nói gì cũng không quan trọng.
        let named = dir.data("fairy-không-có-bản-kê");
        assert!(check(&[named.to_str().unwrap()], Kind::Fairy).is_err());

        let good = dir.data("a");
        let done = record(&good, &label(Kind::Fairy, TEACHER)).unwrap();
        let good = good.to_str().unwrap();
        assert_eq!(done.samples, 3);
        assert_eq!(check(&[good], Kind::Fairy).unwrap(), [done]);

        // Hai nguồn trộn nhau, hoặc dữ liệu nhầm loại.
        let own = dir.data("b");
        record(&own, &label(Kind::Own, &"1".repeat(64))).unwrap();
        let own = own.to_str().unwrap();
        assert!(check(&[good, own], Kind::Fairy).is_err());
        assert!(check(&[good, own], Kind::Own).is_err());
        assert!(check(&[own], Kind::Own).is_ok());

        // Tệp đổi một byte sau khi có bản kê.
        let mut bytes = fs::read(good).unwrap();
        bytes[10] = 1;
        fs::write(good, bytes).unwrap();
        assert!(check(&[good], Kind::Fairy).is_err());
    }

    #[test]
    fn refuses_any_other_teacher_even_when_the_manifest_is_edited() {
        let dir = Dir::new();
        let file = dir.data("fairy-1");
        let other = "0".repeat(64);
        assert!(record(&file, &label(Kind::Fairy, &other)).is_err());
        assert!(record(&file, &label(Kind::Own, TEACHER)).is_err());
        assert!(record(&file, &label(Kind::Own, "")).is_err());
        record(&file, &label(Kind::Fairy, TEACHER)).unwrap();
        // Không ghi đè được bản kê đã có.
        assert!(record(&file, &label(Kind::Fairy, TEACHER)).is_err());
        let path = beside(&file);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace(TEACHER, &other)).unwrap();
        assert!(check(&[file.to_str().unwrap()], Kind::Fairy).is_err());
        fs::write(&path, text.replace("loai = fairy", "loai = pikafish")).unwrap();
        assert!(check(&[file.to_str().unwrap()], Kind::Fairy).is_err());
    }

    #[test]
    fn a_network_names_its_parent_and_data() {
        let dir = Dir::new();
        let file = dir.data("a");
        let data = record(&file, &label(Kind::Fairy, TEACHER)).unwrap();
        let net = dir.0.join("m.net");
        fs::write(&net, b"mang con").unwrap();
        record_net(&net, Some(b"mang me"), std::slice::from_ref(&data)).unwrap();
        let text = fs::read_to_string(beside(&net)).unwrap();
        for part in [
            &hash_bytes(b"mang con"),
            &hash_bytes(b"mang me"),
            &data.sha256,
            TEACHER,
        ] {
            assert!(text.contains(part));
        }
    }

    #[test]
    fn today_is_a_date() {
        let today = today();
        assert_eq!(today.len(), 10);
        assert!(today.as_str() > "2026-01-01" && today.as_str() < "2100-01-01");
    }
}
