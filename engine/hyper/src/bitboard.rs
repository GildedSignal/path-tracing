//! Fixed-width `u64` bitboards for `O(1)` tag expansion, effect-class lookup,
//! and backward-cone applicability filtering (ES Thesis #3).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BitSet<const W: usize> {
    pub words: [u64; W],
}

impl<const W: usize> Default for BitSet<W> {
    fn default() -> Self {
        Self { words: [0; W] }
    }
}

impl<const W: usize> BitSet<W> {
    pub const fn new() -> Self {
        Self { words: [0; W] }
    }

    #[inline]
    pub fn set(&mut self, idx: usize) {
        let w = idx >> 6;
        if w < W {
            self.words[w] |= 1u64 << (idx & 63);
        }
    }

    #[inline]
    pub fn clear(&mut self, idx: usize) {
        let w = idx >> 6;
        if w < W {
            self.words[w] &= !(1u64 << (idx & 63));
        }
    }

    #[inline]
    pub fn contains(&self, idx: usize) -> bool {
        let w = idx >> 6;
        w < W && (self.words[w] & (1u64 << (idx & 63))) != 0
    }

    #[inline]
    pub fn union_with(&mut self, other: &Self) {
        for i in 0..W {
            self.words[i] |= other.words[i];
        }
    }

    #[inline]
    pub fn intersects(&self, other: &Self) -> bool {
        for i in 0..W {
            if (self.words[i] & other.words[i]) != 0 {
                return true;
            }
        }
        false
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    #[inline]
    pub fn count_ones(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn iter_ones(&self) -> BitIter<'_, W> {
        BitIter {
            words: &self.words,
            word_idx: 0,
            curr: if W > 0 { self.words[0] } else { 0 },
        }
    }
}

pub struct BitIter<'a, const W: usize> {
    words: &'a [u64; W],
    word_idx: usize,
    curr: u64,
}

impl<'a, const W: usize> Iterator for BitIter<'a, W> {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        while self.curr == 0 {
            self.word_idx += 1;
            if self.word_idx >= W {
                return None;
            }
            self.curr = self.words[self.word_idx];
        }
        let tz = self.curr.trailing_zeros() as usize;
        self.curr &= self.curr - 1;
        Some((self.word_idx << 6) + tz)
    }
}

/// Up to 1,920 item/component nodes (`30 * 64`, 240 B).
pub type NodeBits = BitSet<30>;
/// Up to 256 item tags (`4 * 64`, 32 B).
pub type TagBits = BitSet<4>;
/// Up to 4,608 hyperedges (`72 * 64`, 576 B).
pub type EdgeBits = BitSet<72>;
