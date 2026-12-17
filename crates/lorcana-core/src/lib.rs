//! Deterministic Disney Lorcana rules engine and typed schema concepts.
//!
//! This crate is intentionally UI-independent. Commands and choices enter the
//! engine, and deterministic state transitions and events leave it.

/// Typed card schema shared by the card loader and the engine.
pub mod schema;

/// Typed expression vocabulary evaluated by the runtime.
pub mod expression;

/// Deterministic runtime state, zones, and object lifetimes.
pub mod state;

/// The deterministic resolution machine for effects, choices, triggers, and
/// checkpoints.
pub mod resolution;

/// The turn machine: setup, turn phases, and core player actions.
pub mod turn;

/// Minimal SHA-256 (FIPS 180-4) for snapshot integrity checks.
pub mod sha256;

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
