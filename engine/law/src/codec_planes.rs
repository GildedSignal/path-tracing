//! Derived leaf presence only: no terrain copy and no section-wide epoch.
use super::LegsRole;

/// Mojang's 16^3 section addresses, packed in native 64-bit words.
pub const WORDS: usize = 16 * 16 * 16 / 64;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plane { AllZero, AllOne, Words(Box<[u64; WORDS]>) }
impl Plane {
    pub fn from_words(words: [u64; WORDS]) -> Self {
        if words.iter().all(|&w| w == 0) { Self::AllZero }
        else if words.iter().all(|&w| w == u64::MAX) { Self::AllOne }
        else { Self::Words(Box::new(words)) }
    }
    pub fn word(&self, index: usize) -> Option<u64> {
        if index >= WORDS { return None; }
        Some(match self { Self::AllZero => 0, Self::AllOne => u64::MAX, Self::Words(words) => words[index] })
    }
    pub fn set(&mut self, cell: usize, value: bool) -> bool {
        if cell >= WORDS * 64 { return false; }
        let mut words = std::array::from_fn(|i| self.word(i).unwrap());
        let bit = 1u64 << (cell % 64);
        if value { words[cell / 64] |= bit; } else { words[cell / 64] &= !bit; }
        *self = Self::from_words(words);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing { Coverage, Loaded, Address }

/// Role bits mean unequal to the prepared word's requested class. The caller
/// selects the kit projection before building/updating these derived planes.
pub struct SectionRoles {
    pub complete: Plane,
    pub loaded: Plane,
    pub roles: [Plane; 4],
}
impl SectionRoles {
    /// Query requested words first; locate exception cells only in returned words.
    pub fn query(&self, role: LegsRole, requested: &[(usize, u64)]) -> Result<Vec<(usize, u64)>, Missing> {
        let mut exceptions = Vec::new();
        for pair in requested.chunks(2) {
            let lane = |plane: &Plane| -> Result<[u64;2], Missing> {
                let mut words = [0;2];
                for (lane, &(index, _)) in pair.iter().enumerate() { words[lane] = plane.word(index).ok_or(Missing::Address)?; }
                Ok(words)
            };
            let masks = std::array::from_fn(|at| pair.get(at).map_or(0, |&(_, mask)| mask));
            let (unknown, unloaded, found) = masked_pair(masks, lane(&self.complete)?, lane(&self.loaded)?, lane(&self.roles[role as usize])?);
            if unknown.iter().any(|&v| v != 0) { return Err(Missing::Coverage); }
            if unloaded.iter().any(|&v| v != 0) { return Err(Missing::Loaded); }
            for (lane, &(index, _)) in pair.iter().enumerate() { if found[lane] != 0 { exceptions.push((index, found[lane])); } }
        }
        Ok(exceptions)
    }
}

/// A pair of 64-bit lanes as one word: the mask carries the coverage, so each lane
/// answers its own cell and the pair answers two.
fn masked_pair(mask: [u64;2], complete: [u64;2], loaded: [u64;2], bits: [u64;2]) -> ([u64;2], [u64;2], [u64;2]) {
    let (mask, complete, loaded, bits) = (pack(mask), pack(complete), pack(loaded), pack(bits));
    (unpack(mask & !complete), unpack(mask & !loaded), unpack(mask & bits))
}
fn pack(pair: [u64;2]) -> u128 { (pair[0] as u128) | (pair[1] as u128) << 64 }
fn unpack(lanes: u128) -> [u64;2] { [lanes as u64, (lanes >> 64) as u64] }
