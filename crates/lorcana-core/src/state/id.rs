//! Strongly typed identifiers and a deterministic ID generator.
//!
//! Every runtime concept gets its own newtype so IDs cannot be accidentally
//! exchanged. IDs are positive integers issued from a shared counter per type,
//! which makes ordering and replay deterministic.

use serde::{Deserialize, Serialize};

use std::fmt;
use std::marker::PhantomData;

/// The ID generator has run out of values.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IdExhausted;

impl fmt::Display for IdExhausted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("identifier space exhausted")
    }
}

impl std::error::Error for IdExhausted {}

/// Generates monotonically increasing identifiers of type `T`.
///
/// `T` is expected to be a newtype around `u64` with `From<u64>` so the
/// generator can construct values without knowing the concrete wrapper.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IdGenerator<T> {
    next: u64,
    _marker: PhantomData<T>,
}

impl<T: From<u64>> IdGenerator<T> {
    /// Creates a generator starting at `1`. `0` is reserved for "no value"
    /// sentinels in downstream code if needed.
    #[must_use]
    pub const fn new() -> Self {
        Self { next: 1, _marker: PhantomData }
    }

    /// Issues the next identifier, advancing the internal counter.
    ///
    /// # Errors
    ///
    /// Returns [`IdExhausted`] if the `u64` space overflows. In practice this
    /// cannot happen during a game; the error exists to satisfy the no-panic
    /// policy.
    pub fn next_id(&mut self) -> Result<T, IdExhausted> {
        let current = self.next;
        self.next = current.checked_add(1).ok_or(IdExhausted)?;
        Ok(T::from(current))
    }
}

impl<T: From<u64>> Default for IdGenerator<T> {
    fn default() -> Self {
        Self::new()
    }
}

macro_rules! id_type {
    ($name:ident) => {
        #[derive(
            Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
        )]
        #[doc = concat!("Strongly typed `u64` identifier for a ", stringify!($name), ".")]
        pub struct $name(u64);

        impl $name {
            /// Builds a value from a raw identifier. Intended for tests and
            /// the [`IdGenerator`]; callers should avoid inventing IDs that may
            /// collide with generated ones.
            #[must_use]
            pub const fn new(raw: u64) -> Self {
                Self(raw)
            }

            /// The raw numeric identifier.
            #[must_use]
            pub const fn get(self) -> u64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl From<u64> for $name {
            fn from(raw: u64) -> Self {
                Self(raw)
            }
        }
    };
}

id_type!(CardInstanceId);
id_type!(ObjectInstanceId);
id_type!(AbilityInstanceId);
id_type!(EffectInstanceId);
id_type!(ModifierId);
id_type!(KeywordGrantId);
id_type!(PaymentId);
id_type!(PaymentModifierId);
id_type!(EventId);
id_type!(PlayerId);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_issues_distinct_ids_for_each_namespace() {
        let mut card_gen = IdGenerator::<CardInstanceId>::new();
        let mut object_gen = IdGenerator::<ObjectInstanceId>::new();

        let c1 = card_gen.next_id().expect("card id");
        let o1 = object_gen.next_id().expect("object id");

        assert_eq!(c1.get(), 1);
        assert_eq!(o1.get(), 1);
    }

    #[test]
    fn generator_advances_monotonically() {
        let mut gen = IdGenerator::<EventId>::new();
        assert_eq!(gen.next_id().expect("first").get(), 1);
        assert_eq!(gen.next_id().expect("second").get(), 2);
        assert_eq!(gen.next_id().expect("third").get(), 3);
    }
}
