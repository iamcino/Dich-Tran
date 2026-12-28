//! Bảng chuyển vị có dung lượng cố định, hỗ trợ đọc/ghi song song không cần khóa (lockless XOR).

use std::sync::atomic::{AtomicU64, Ordering};

use dt_rules::Move;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Bound {
    /// Chỉ có nước gợi ý thứ tự, điểm không dùng lại được.
    Order = 0,
    Exact = 1,
    /// Điểm thật ít nhất bằng số này.
    Lower = 2,
    /// Điểm thật nhiều nhất bằng số này.
    Upper = 3,
}

impl Bound {
    #[inline]
    fn from_u8(v: u8) -> Self {
        match v & 3 {
            1 => Self::Exact,
            2 => Self::Lower,
            3 => Self::Upper,
            _ => Self::Order,
        }
    }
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
    #[inline]
    fn pack_data(&self) -> u64 {
        u64::from(self.search)
            | (u64::from(self.score as u16) << 16)
            | (u64::from(self.from) << 32)
            | (u64::from(self.to) << 40)
            | (u64::from(self.depth) << 48)
            | (u64::from(self.bound as u8) << 56)
    }

    #[inline]
    fn unpack(key: u64, data: u64) -> Self {
        Self {
            key,
            search: data as u16,
            score: (data >> 16) as u16 as i16,
            from: (data >> 32) as u8,
            to: (data >> 40) as u8,
            depth: (data >> 48) as u8,
            bound: Bound::from_u8((data >> 56) as u8),
        }
    }

    /// Nước tốt nhất đã biết. Khóa có thể trùng ngẫu nhiên, nên phải kiểm tra lại.
    pub fn mv(&self) -> Option<Move> {
        (self.from != self.to)
            .then(|| Move::new(self.from, self.to))
            .flatten()
    }
}

/// Một ô nguyên tử 16 byte lưu `(key ^ data, data)` để nhiều luồng Lazy SMP đọc/ghi an toàn
/// không bị rách dữ liệu (lockless hashing).
struct AtomicEntry {
    key_xor: AtomicU64,
    data: AtomicU64,
}

impl AtomicEntry {
    fn new_empty() -> Self {
        Self {
            key_xor: AtomicU64::new(0),
            data: AtomicU64::new(0),
        }
    }

    #[inline]
    fn load(&self) -> Entry {
        let data = self.data.load(Ordering::Relaxed);
        let key_xor = self.key_xor.load(Ordering::Relaxed);
        Entry::unpack(key_xor ^ data, data)
    }

    #[inline]
    fn store(&self, entry: Entry) {
        let data = entry.pack_data();
        self.key_xor.store(entry.key ^ data, Ordering::Relaxed);
        self.data.store(data, Ordering::Relaxed);
    }

    #[inline]
    fn clear(&self) {
        self.key_xor.store(0, Ordering::Relaxed);
        self.data.store(0, Ordering::Relaxed);
    }
}

/// Mỗi cặp hàng gồm một hàng giữ kết quả sâu nhất và một hàng luôn bị ghi đè.
/// Hàng của lần tìm trước coi như trống, nên kết quả chỉ phụ thuộc đầu vào.
pub(crate) struct Table {
    pairs: Vec<[AtomicEntry; 2]>,
    search: u16,
    /// Lần tìm đầu tiên còn được dùng lại. Bằng `search` là quên hết các lần trước.
    since: u16,
}

impl Table {
    /// Số cặp là lũy thừa của 2 lớn nhất không vượt `bytes`. 0 là tắt bảng.
    pub fn new(bytes: usize) -> Self {
        let most = bytes / size_of::<[AtomicEntry; 2]>();
        let count = if most == 0 { 0 } else { 1 << most.ilog2() };
        let mut pairs = Vec::with_capacity(count);
        for _ in 0..count {
            pairs.push([AtomicEntry::new_empty(), AtomicEntry::new_empty()]);
        }
        Self {
            pairs,
            search: 0,
            since: 0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.pairs.len() * size_of::<[AtomicEntry; 2]>()
    }

    /// `keep` là dùng tiếp kết quả của các lần tìm trước trong cùng ván.
    pub fn start_search(&mut self, keep: bool) {
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            for pair in &self.pairs {
                pair[0].clear();
                pair[1].clear();
            }
            self.search = 1;
            self.since = 1;
        }
        if !keep {
            self.since = self.search;
        }
    }

    #[inline]
    fn slot(&self, key: u64) -> Option<usize> {
        (!self.pairs.is_empty()).then(|| key as usize & (self.pairs.len() - 1))
    }

    #[allow(unsafe_code)]
    #[inline]
    pub fn prefetch(&self, key: u64) {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if let Some(slot) = self.slot(key) {
            #[cfg(target_arch = "x86")]
            use std::arch::x86::{_MM_HINT_T0, _mm_prefetch};
            #[cfg(target_arch = "x86_64")]
            use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            let ptr = self.pairs.as_ptr().wrapping_add(slot).cast::<i8>();
            // SAFETY: `slot < self.pairs.len()` và `_mm_prefetch` chỉ là gợi ý nạp cache.
            unsafe { _mm_prefetch(ptr, _MM_HINT_T0) };
        }
    }

    #[inline]
    pub fn get(&self, key: u64) -> Option<Entry> {
        let pair = &self.pairs[self.slot(key)?];
        let e0 = pair[0].load();
        if e0.key == key && e0.search >= self.since && e0.search != 0 {
            return Some(e0);
        }
        let e1 = pair[1].load();
        if e1.key == key && e1.search >= self.since && e1.search != 0 {
            return Some(e1);
        }
        None
    }

    #[inline]
    pub fn put(&self, key: u64, depth: u8, bound: Bound, score: i16, mv: Option<Move>) {
        let Some(slot) = self.slot(key) else {
            return;
        };
        let search = self.search;
        let pair = &self.pairs[slot];
        let since = self.since;
        let e0 = pair[0].load();
        let e1 = pair[1].load();
        let same = |e: &Entry| e.key == key && e.search >= since && e.search != 0;
        // Nước gợi ý không được xóa một điểm còn dùng được của chính thế này.
        if bound == Bound::Order
            && ((same(&e0) && e0.bound != Bound::Order) || (same(&e1) && e1.bound != Bound::Order))
        {
            return;
        }
        let index = usize::from(!(same(&e0) || e0.search != search || e0.depth <= depth));
        let old = if same(&e0) {
            e0.mv()
        } else if same(&e1) {
            e1.mv()
        } else {
            None
        };
        if index == 0 && !same(&e0) {
            pair[1].store(e0);
        }
        let (from, to) = mv.or(old).map_or((0, 0), |mv| (mv.from(), mv.to()));
        pair[index].store(Entry {
            key,
            search,
            score,
            from,
            to,
            depth,
            bound,
        });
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
        let mut table = Table::new(size_of::<[AtomicEntry; 2]>());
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
