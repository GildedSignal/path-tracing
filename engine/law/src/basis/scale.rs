//! `scale`: a base and a list of modifiers, applied in three declared phases.
//!
//! Mojang's `AttributeInstance.calculateValue`, and every gated factor chain built the same
//! way: the destroy speed of a block, the damage a shield lets through, the speed a potion
//! adds. The generator is the phase order; the amounts are data; the order the terms of one
//! phase are summed in is `Order`.
//!
//! `Order::JavaMap` is a scar: `AttributeInstance.getModifiers` hands back an
//! `Object2ObjectOpenHashMap`'s iteration order, so the sum lands on the ULP that slot order
//! gives. `Order::Key` is the same sum in identifier order: deterministic, branch-light, and
//! what a batch of bots or a GPU wants. The rows decide whether the scar can die.

/// `AttributeModifier.Operation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Add,
    AddMultipliedBase,
    MultipliedTotal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modifier {
    /// `Identifier.hashCode` mixed as fastutil mixes it, so no order needs the string.
    pub key: u32,
    pub amount: f64,
    pub phase: Phase,
}

/// `Identifier.hashCode` (`String.hashCode` of namespace * 31 + path), then `HashCommon.mix`.
pub fn key(id: &str) -> u32 {
    fn java_hash(s: &str) -> u32 {
        s.encode_utf16().fold(0u32, |hash, c| hash.wrapping_mul(31).wrapping_add(c as u32))
    }
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let hash = java_hash(namespace).wrapping_mul(31).wrapping_add(java_hash(path));
    let mixed = hash.wrapping_mul(0x9e37_79b9);
    mixed ^ (mixed >> 16)
}

/// The order one phase's terms are summed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Mojang's: a JVM open-addressing table iterated from its last slot back.
    JavaMap,
    /// Identifier hash order; ties keep insertion order.
    Key,
}

/// Modifiers up to this many stay on the stack: a player carries a handful, the witness rows
/// reach 147.
const STACK: usize = 192;

/// `calculateValue`: the value of `base` under `mods`, one phase at a time. Each phase carries
/// its own table in `Order::JavaMap` — the phase's terms are stored separately — so the slot
/// order of a phase depends only on that phase's modifiers.
pub fn calculate(base: f64, mods: &[Modifier], order: Order) -> f64 {
    assert!(mods.len() <= STACK, "scale: {} modifiers exceed the {STACK}-slot table", mods.len());
    let mut subset = [0u16; STACK];
    let mut table = [0u16; STACK + 64];
    let mut value = base;
    for phase in [Phase::Add, Phase::AddMultipliedBase, Phase::MultipliedTotal] {
        let mut terms = 0;
        for (index, modifier) in mods.iter().enumerate() {
            if modifier.phase == phase {
                subset[terms] = index as u16;
                terms += 1;
            }
        }
        let ordered: &[u16] = match order {
            Order::JavaMap => {
                let n = java_table(mods, &subset[..terms], &mut table);
                &table[..n]
            }
            Order::Key => {
                subset[..terms].sort_by_key(|&index| mods[index as usize].key);
                &subset[..terms]
            }
        };
        let opened = value;
        for &index in ordered {
            value = apply(value, opened, mods[index as usize]);
        }
    }
    value
}

fn apply(value: f64, opened: f64, modifier: Modifier) -> f64 {
    match modifier.phase {
        Phase::Add => value + modifier.amount,
        Phase::AddMultipliedBase => value + opened * modifier.amount,
        Phase::MultipliedTotal => value * (1.0 + modifier.amount),
    }
}

/// The JVM hash map's iteration order: insert in `terms` order, rehash at 3/4 load by
/// reinserting in reverse slot order, then read the slots back to front. Writes the order into
/// `table` and returns its length.
fn java_table(mods: &[Modifier], terms: &[u16], table: &mut [u16]) -> usize {
    let mut slots = [u16::MAX; STACK + 64];
    let mut mask = 31;
    let mut size = 0;
    let insert = |slots: &mut [u16], mask: usize, key: u32, index: u16| {
        let mut slot = key as usize & mask;
        while slots[slot] != u16::MAX {
            slot = (slot + 1) & mask;
        }
        slots[slot] = index;
    };
    for &index in terms {
        insert(&mut slots, mask, mods[index as usize].key, index);
        size += 1;
        // The map grows the moment the load passes 3/4, even when no entry follows.
        if size > (mask + 1) * 3 / 4 {
            let width = (mask + 1) * 2;
            let mut larger = [u16::MAX; STACK + 64];
            for &entry in slots[..=mask].iter().rev().filter(|&&e| e != u16::MAX) {
                insert(&mut larger, width - 1, mods[entry as usize].key, entry);
            }
            slots = larger;
            mask = width - 1;
        }
    }
    let mut n = 0;
    for &entry in slots[..=mask].iter().rev().filter(|&&e| e != u16::MAX) {
        table[n] = entry;
        n += 1;
    }
    n
}

/// One step of a fixed factor chain: the shape `getDestroySpeed` and the damage modifiers
/// take, where the order is written in code rather than in a list of modifiers.
#[derive(Clone, Copy, Debug)]
pub enum Step<S> {
    Add(S),
    Mul(S),
    Div(S),
    /// `if value > threshold { value += amount }`: the efficiency gate.
    AddIfAbove { threshold: S, amount: S },
}

/// The two widths the law computes in; Java rounds each step in the width it was written.
pub trait Scalar: Copy + PartialOrd {
    fn add(self, other: Self) -> Self;
    fn mul(self, other: Self) -> Self;
    fn div(self, other: Self) -> Self;
}

impl Scalar for f32 {
    fn add(self, other: Self) -> Self { self + other }
    fn mul(self, other: Self) -> Self { self * other }
    fn div(self, other: Self) -> Self { self / other }
}

impl Scalar for f64 {
    fn add(self, other: Self) -> Self { self + other }
    fn mul(self, other: Self) -> Self { self * other }
    fn div(self, other: Self) -> Self { self / other }
}

/// Applies a written chain, one rounding per step, exactly as the Java source does.
pub fn chain<S: Scalar>(value: S, steps: &[Step<S>]) -> S {
    let mut value = value;
    for step in steps {
        value = match *step {
            Step::Add(amount) => value.add(amount),
            Step::Mul(factor) => value.mul(factor),
            Step::Div(divisor) => value.div(divisor),
            Step::AddIfAbove { threshold, amount } if value > threshold => value.add(amount),
            Step::AddIfAbove { .. } => value,
        };
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modifier(id: &str, amount: f64, phase: Phase) -> Modifier {
        Modifier { key: key(id), amount, phase }
    }

    #[test]
    fn phases_fold_in_mojangs_order() {
        let mods = [
            modifier("minecraft:sprinting", 0.3, Phase::MultipliedTotal),
            modifier("test:add", 0.1, Phase::Add),
            modifier("test:base", 0.5, Phase::AddMultipliedBase),
        ];
        let base = 0.1;
        let added = base + 0.1;
        let value = (added + added * 0.5) * (1.0 + 0.3);
        assert_eq!(calculate(base, &mods, Order::JavaMap).to_bits(), value.to_bits());
        assert_eq!(calculate(base, &mods, Order::Key).to_bits(), value.to_bits());
    }

    #[test]
    fn one_term_reaches_every_order_the_same() {
        let mods = [modifier("minecraft:effect.speed", 0.4, Phase::MultipliedTotal)];
        assert_eq!(calculate(0.1, &mods, Order::JavaMap), calculate(0.1, &mods, Order::Key));
    }

    #[test]
    fn the_efficiency_gate_reads_the_running_value() {
        let steps = [Step::AddIfAbove { threshold: 1.0f32, amount: 2.0 }, Step::AddIfAbove { threshold: 1.0, amount: 8.0 }];
        assert_eq!(chain(0.5f32, &steps), 0.5);
        assert_eq!(chain(2.0f32, &steps), 12.0);
    }
}
