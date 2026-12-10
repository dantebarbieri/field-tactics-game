use serde::{Deserialize, Serialize};

/// Small deterministic generator (SplitMix64). Every random choice in a game
/// flows through one of these so a game can be replayed from its seed, and so
/// the core needs no platform entropy source (it also builds for WASM).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n`. `n` must be non-zero.
    pub fn below(&mut self, n: usize) -> usize {
        debug_assert!(n > 0);
        ((self.next_u64() as u128 * n as u128) >> 64) as usize
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }

    /// A fresh generator for one bot decision, seeded from the game seed, the
    /// number of moves played so far and the seat. Bots never carry a
    /// generator from one decision to the next, so a bot rebuilt after a
    /// restart picks exactly the moves the original would have, and the
    /// game's own generator is never touched by a strategy.
    pub fn for_decision(seed: u64, ply: u32, seat: usize) -> Rng {
        const STRATEGY: u64 = 0x5354_5241_5445_4759; // "STRATEGY"
        let mut mix = Rng::new(seed ^ STRATEGY);
        let a = mix.next_u64();
        let mut mix = Rng::new(a ^ u64::from(ply));
        let b = mix.next_u64();
        let mut mix = Rng::new(b ^ seat as u64);
        Rng::new(mix.next_u64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_stream() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        assert!((0..20).all(|_| a.next_u64() == b.next_u64()));
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
    }

    #[test]
    fn below_stays_in_range_and_shuffle_keeps_items() {
        let mut rng = Rng::new(7);
        assert!((0..1000).all(|_| rng.below(5) < 5));
        let mut items: Vec<u32> = (0..30).collect();
        rng.shuffle(&mut items);
        let mut sorted = items.clone();
        sorted.sort();
        assert_eq!(sorted, (0..30).collect::<Vec<_>>());
        assert_ne!(items, sorted);
    }
}
