//! Deterministic randomness for hidden zones and randomized choices.
//!
//! All randomness is seeded so the same command sequence reproduces the same
//! state during replay.

/// A deterministic PRNG derived from a single 64-bit seed.
///
/// Uses `SplitMix64`, which is fast, has a 64-bit state, and is good enough for
/// shuffling and hidden-zone selection in a replayable engine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    /// Creates an RNG from `seed`. The same seed always produces the same
    /// sequence of values.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the next 64-bit value and advances the state.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Returns a `usize` in `[0, max)`. Returns `None` when `max` is zero.
    ///
    /// Widening multiplication maps one raw sample into the requested range,
    /// so every non-zero bound completes in a single draw without rejection.
    #[allow(clippy::cast_possible_truncation)]
    pub fn next_usize(&mut self, max: usize) -> Option<usize> {
        if max == 0 {
            return None;
        }
        let sample = self.next_u64() as usize;
        Some(((sample as u128 * max as u128) >> usize::BITS) as usize)
    }

    /// Shuffles `slice` in place using the Fisher-Yates algorithm.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let bound = i + 1;
            let j = self.next_usize(bound).unwrap_or(0);
            slice.swap(i, j);
        }
    }
}

impl Default for DeterministicRng {
    fn default() -> Self {
        Self::new(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_produces_same_sequence() {
        let mut a = DeterministicRng::new(123);
        let mut b = DeterministicRng::new(123);
        assert_eq!(a.next_u64(), b.next_u64());
        assert_eq!(a.next_u64(), b.next_u64());
    }

    #[test]
    fn shuffle_is_reproducible() {
        let mut a = [1, 2, 3, 4, 5];
        let mut b = [1, 2, 3, 4, 5];
        DeterministicRng::new(7).shuffle(&mut a);
        DeterministicRng::new(7).shuffle(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn next_usize_never_returns_out_of_bounds() {
        let mut rng = DeterministicRng::new(0);
        for _ in 0..100 {
            let v = rng.next_usize(5).expect("non-zero bound");
            assert!(v < 5);
        }
    }

    #[test]
    fn f14_next_usize_consumes_one_draw_without_rejection() {
        let mut rng = DeterministicRng::new(0);
        let mut expected = DeterministicRng::new(0);
        expected.next_u64();
        let expected_next = expected.next_u64();

        let value = rng.next_usize(3).expect("non-zero bound");
        assert!(value < 3);
        assert_eq!(rng.next_u64(), expected_next);
    }

    #[test]
    fn f14_next_usize_handles_bound_above_largest_power_of_two() {
        let max = (usize::MAX / 2) + 2;
        let mut rng = DeterministicRng::new(0);
        let value = rng.next_usize(max).expect("non-zero bound");
        assert!(value < max);
    }
}
