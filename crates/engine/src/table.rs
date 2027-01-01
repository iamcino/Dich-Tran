//! Bảng chuyển vị có dung lượng cố định, nhiều luồng dùng chung được mà không cần khóa.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use dt_rules::Move;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Bound {
    /// Chỉ có nước gợi ý thứ tự, điểm không dùng lại được.
    Order,
    Exact,
    /// Điểm thật ít nhất bằng số này.
    Lower,
    /// Điểm thật nhiều nhất bằng số này.
    Upper,
}

#[derive(Clone, Copy)]
pub(crate) struct Entry {
    /// Lần tìm đã ghi hàng này. 0 là hàng trống.
    search: u16,
    pub score: i16,
    from: u8,
    to: u8,
    pub depth: u8,
    pub bound: Bound,
    /// Thế này từng nằm trên nhánh chính.
    pub main: bool,
}

impl Entry {
    /// Nước tốt nhất đã biết. Khóa có thể trùng ngẫu nhiên, nên phải kiểm tra lại.
    pub fn mv(&self) -> Option<Move> {
        (self.from != self.to)
            .then(|| Move::new(self.from, self.to))
            .flatten()
    }

    fn pack(self) -> u64 {
        u64::from(self.search)
            | u64::from(self.score as u16) << 16
            | u64::from(self.from) << 32
            | u64::from(self.to) << 40
            | u64::from(self.depth) << 48
            | (self.bound as u64) << 56
            | u64::from(self.main) << 58
    }

    fn unpack(data: u64) -> Self {
        Self {
            search: data as u16,
            score: (data >> 16) as i16,
            from: (data >> 32) as u8,
            to: (data >> 40) as u8,
            depth: (data >> 48) as u8,
            main: data >> 58 & 1 == 1,
            bound: match data >> 56 & 3 {
                0 => Bound::Order,
                1 => Bound::Exact,
                2 => Bound::Lower,
                _ => Bound::Upper,
            },
        }
    }
}

/// Hai luồng có thể ghi một hàng cùng lúc và để lại nửa này nửa kia. Khóa được trộn với dữ liệu,
/// nên hàng như thế không khớp khóa nào và coi như trống.
#[derive(Default)]
struct Slot {
    mixed: AtomicU64,
    data: AtomicU64,
}

impl Slot {
    /// Khóa và nội dung.
    fn load(&self) -> (u64, Entry) {
        let data = self.data.load(Relaxed);
        (self.mixed.load(Relaxed) ^ data, Entry::unpack(data))
    }

    fn store(&self, key: u64, entry: Entry) {
        let data = entry.pack();
        self.mixed.store(key ^ data, Relaxed);
        self.data.store(data, Relaxed);
    }
}

/// Mỗi cặp hàng gồm một hàng giữ kết quả sâu nhất và một hàng luôn bị ghi đè.
/// Hàng của lần tìm trước coi như trống, nên kết quả chỉ phụ thuộc đầu vào.
pub(crate) struct Table {
    pairs: Vec<[Slot; 2]>,
    search: u16,
    /// Lần tìm đầu tiên còn được dùng lại. Bằng `search` là quên hết các lần trước.
    since: u16,
    /// Điểm cũ của chính thế này sâu hơn từ chừng này lượt thì giữ, chỉ đổi nước gợi ý. 0 là luôn ghi
    /// điểm mới.
    pub keep_deep: u8,
}

impl Table {
    /// Số cặp là lũy thừa của 2 lớn nhất không vượt `bytes`. 0 là tắt bảng.
    pub fn new(bytes: usize) -> Self {
        let most = bytes / size_of::<[Slot; 2]>();
        let count = if most == 0 { 0 } else { 1 << most.ilog2() };
        Self {
            pairs: (0..count).map(|_| Default::default()).collect(),
            search: 0,
            since: 0,
            keep_deep: 0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.pairs.len() * size_of::<[Slot; 2]>()
    }

    /// `keep` là dùng tiếp kết quả của các lần tìm trước trong cùng ván.
    pub fn start_search(&mut self, keep: bool) {
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            self.pairs.fill_with(Default::default);
            self.search = 1;
            self.since = 1;
        }
        if !keep {
            self.since = self.search;
        }
    }

    fn slot(&self, key: u64) -> Option<usize> {
        (!self.pairs.is_empty()).then(|| key as usize & (self.pairs.len() - 1))
    }

    /// Hàng còn dùng được trong lần tìm này.
    fn live(&self, entry: &Entry) -> bool {
        entry.search >= self.since && entry.search != 0
    }

    /// Báo CPU nạp sẵn hàng của `key`, để lúc đọc khỏi phải chờ bộ nhớ.
    #[allow(unsafe_code)]
    pub fn prefetch(&self, key: u64) {
        #[cfg(target_arch = "x86_64")]
        if let Some(slot) = self.slot(key) {
            use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            // SAFETY: lệnh này chỉ là gợi ý, không đọc ghi gì, và `slot` nằm trong bảng.
            unsafe { _mm_prefetch::<_MM_HINT_T0>((&raw const self.pairs[slot]).cast()) };
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = key;
    }

    pub fn get(&self, key: u64) -> Option<Entry> {
        let pair = &self.pairs[self.slot(key)?];
        pair.iter()
            .map(Slot::load)
            .find(|(k, e)| *k == key && self.live(e))
            .map(|(_, e)| e)
    }

    pub fn put(&self, key: u64, depth: u8, bound: Bound, score: i16, mv: Option<Move>) {
        self.put_near(key, depth, bound, score, mv, false);
    }

    /// Như [`Self::put`], và ghi luôn thế này có từng nằm trên nhánh chính không.
    pub fn put_near(
        &self,
        key: u64,
        depth: u8,
        bound: Bound,
        score: i16,
        mv: Option<Move>,
        main: bool,
    ) {
        let Some(slot) = self.slot(key) else {
            return;
        };
        let search = self.search;
        let pair = &self.pairs[slot];
        let known = [pair[0].load(), pair[1].load()];
        let same = |(k, e): &(u64, Entry)| *k == key && self.live(e);
        // Nước gợi ý không được xóa một điểm còn dùng được của chính thế này.
        if bound == Bound::Order && known.iter().any(|e| same(e) && e.1.bound != Bound::Order) {
            return;
        }
        if self.keep_deep > 0
            && bound != Bound::Exact
            && let Some(at) = known.iter().position(same)
            && known[at].1.bound != Bound::Order
            && known[at].1.depth >= depth.saturating_add(self.keep_deep)
        {
            let mut entry = known[at].1;
            if let Some(mv) = mv {
                (entry.from, entry.to) = (mv.from(), mv.to());
            }
            entry.search = search;
            pair[at].store(key, entry);
            return;
        }
        let deep = &known[0];
        let index = usize::from(!(same(deep) || deep.1.search != search || deep.1.depth <= depth));
        let old = known.iter().find(|e| same(e)).and_then(|e| e.1.mv());
        if index == 0 && !same(deep) {
            pair[1].store(deep.0, deep.1);
        }
        let (from, to) = mv.or(old).map_or((0, 0), |mv| (mv.from(), mv.to()));
        pair[index].store(
            key,
            Entry {
                search,
                score,
                from,
                to,
                depth,
                bound,
                main,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_within_the_memory_limit() {
        for bytes in [0, 1, 47, 1 << 20, (64 << 20) - 1, 64 << 20] {
            let table = Table::new(bytes);
            assert!(table.bytes() <= bytes);
            assert!(bytes < 1024 || table.bytes() > bytes / 2);
        }
        let mut off = Table::new(0);
        off.start_search(false);
        off.put(1, 1, Bound::Exact, 5, None);
        assert!(off.get(1).is_none());
    }

    #[test]
    fn keeps_the_deepest_and_forgets_the_previous_search() {
        let mut table = Table::new(size_of::<[Slot; 2]>());
        table.start_search(false);
        let mv = "h2e2".parse().ok();
        table.put(1, 9, Bound::Exact, 50, mv);
        table.put(2, 3, Bound::Lower, 20, None);
        table.put(3, 2, Bound::Upper, -7, None);
        let deep = table.get(1).unwrap();
        assert_eq!((deep.score, deep.depth, deep.mv()), (50, 9, mv));
        assert!(table.get(2).is_none());
        assert_eq!(table.get(3).unwrap().bound, Bound::Upper);
        table.put(1, 0, Bound::Order, 0, None);
        assert_eq!(table.get(1).unwrap().score, 50);
        table.start_search(false);
        assert!(table.get(1).is_none());
    }
}
