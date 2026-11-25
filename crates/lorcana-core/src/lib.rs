//! Deterministic Disney Lorcana rules engine and typed schema concepts.
//!
//! This crate is intentionally UI-independent. Commands and choices enter the
//! engine, and deterministic state transitions and events leave it.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

/// Semantic version exposed by the engine crate.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::ENGINE_VERSION;

    #[test]
    fn engine_version_is_exposed() {
        assert_ne!(ENGINE_VERSION, "");
    }
}
