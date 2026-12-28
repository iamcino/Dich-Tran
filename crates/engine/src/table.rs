//! Bảng chuyển vị có dung lượng cố định.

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
    key: u64,
    /// Lần tìm đã ghi hàng này. 0 là hàng trống.
    search: u16,
    pub score: i16,
    from: u8,
    to: u8,
    pub depth: u8,
    pub bound: Bound,
}

impl Entry {
    const EMPTY: Self = Self {
        key: 0,
        search: 0,
        score: 0,
        from: 0,
        to: 0,
        depth: 0,
        bound: Bound::Order,
    };

    /// Nước tốt nhất đã biết. Khóa có thể trùng ngẫu nhiên, nên phải kiểm tra lại.
    pub fn mv(&self) -> Option<Move> {
        (self.from != self.to)
            .then(|| Move::new(self.from, self.to))
            .flatten()
    }
}

/// Mỗi cặp hàng gồm một hàng giữ kết quả sâu nhất và một hàng luôn bị ghi đè.
/// Hàng của lần tìm trước coi như trống, nên kết quả chỉ phụ thuộc đầu vào.
pub(crate) struct Table {
    pairs: Vec<[Entry; 2]>,
    search: u16,
    /// Lần tìm đầu tiên còn được dùng lại. Bằng `search` là quên hết các lần trước.
    since: u16,
}

impl Table {
    /// Số cặp là lũy thừa của 2 lớn nhất không vượt `bytes`. 0 là tắt bảng.
    pub fn new(bytes: usize) -> Self {
        let most = bytes / size_of::<[Entry; 2]>();
        let count = if most == 0 { 0 } else { 1 << most.ilog2() };
        Self {
            pairs: vec![[Entry::EMPTY; 2]; count],
            search: 0,
            since: 0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.pairs.len() * size_of::<[Entry; 2]>()
    }

    /// `keep` là dùng tiếp kết quả của các lần tìm trước trong cùng ván.
    pub fn start_search(&mut self, keep: bool) {
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            self.pairs.fill([Entry::EMPTY; 2]);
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

    pub fn get(&self, key: u64) -> Option<Entry> {
        let pair = &self.pairs[self.slot(key)?];
        pair.iter()
            .copied()
            .find(|e| e.key == key && e.search >= self.since && e.search != 0)
    }

    pub fn put(&mut self, key: u64, depth: u8, bound: Bound, score: i16, mv: Option<Move>) {
        let Some(slot) = self.slot(key) else {
            return;
        };
        let search = self.search;
        let pair = &mut self.pairs[slot];
        let since = self.since;
        let same = |e: &Entry| e.key == key && e.search >= since && e.search != 0;
        // Nước gợi ý không được xóa một điểm còn dùng được của chính thế này.
        if bound == Bound::Order && pair.iter().any(|e| same(e) && e.bound != Bound::Order) {
            return;
        }
        let deep = &pair[0];
        let index = usize::from(!(same(deep) || deep.search != search || deep.depth <= depth));
        let old = pair.iter().find(|e| same(e)).and_then(Entry::mv);
        if index == 0 && !same(&pair[0]) {
            pair[1] = pair[0];
        }
        let (from, to) = mv.or(old).map_or((0, 0), |mv| (mv.from(), mv.to()));
        pair[index] = Entry {
            key,
            search,
            score,
            from,
            to,
            depth,
            bound,
        };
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
        let mut table = Table::new(size_of::<[Entry; 2]>());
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
