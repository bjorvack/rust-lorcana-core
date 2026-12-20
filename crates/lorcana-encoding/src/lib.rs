//! The training-side feature contract for the play model: a generated,
//! hash-bound card vocabulary plus deterministic tensor-feature encoding
//! of telemetry decision records (redacted view, legal-action list, chosen
//! index).
//!
//! The crate is serde-only with no filesystem access: the vocabulary file
//! is parsed and written by the CLI and trainer, never here, so the same
//! encoder later runs inside the wasm client. Encoding is deterministic —
//! the same decision record encodes to identical feature values — and the
//! feature-schema version (`FEATURE_SCHEMA_VERSION`) rides in model
//! artifacts so stale weights are rejected.
//!
//! Layout discipline: every entity list is a fixed-capacity slot array
//! (zero-padded, `valid` flag per slot, a truncation scalar when the cap
//! overflows), and every scalar has a documented slot in a fixed-order
//! vector. Variable-shape data (the per-decision legal-action list) stays
//! variable and is batched by the consumer, not flattened here.

mod action;
mod card;
mod decision;
mod names;
mod state;
mod strategy;
mod vocab;

pub use action::{
    ActionFeatures, ACTION_KINDS, ACTION_KIND_DECLINE_OPTIONAL, ACTION_KIND_LEN, ACTION_SCALAR_LEN,
};
pub use card::{definition_families, CardFamilies, CardFeatures};
pub use decision::{DecisionFeatures, EncodeError, Encoder};
pub use state::{
    HandSlot, ModifierSlot, ObjectSlot, StateFeatures, MAX_HAND_CARDS, MAX_PLAYERS,
    MAX_STATE_MODIFIERS, MAX_STATE_OBJECTS, STATE_SCALAR_LEN, UNKNOWN_DEFINITION_INDEX,
};
pub use strategy::{
    classify, deck_measures, DeckMeasures, HighLiftShare, StrategyLabel, ACCELERATION_OPS,
    AGGRO_MEAN_COST_MAX, AGGRO_PACE_MIN, CHEAP_CHARACTER_COST_MAX, COMBO_CONCENTRATION,
    COMBO_HIGH_LIFT_SHARE, COMBO_WINCON_SHARE, CONTROL_CONTROL_DENSITY, CONTROL_PACE_MAX,
    DISRUPTION_DISCARD_SHARE, DISRUPTIVE_OPS, PACE_LORE_PER_COST_NORM, PACE_MEDIAN,
    RAMP_ACCEL_SHARE, RAMP_MEAN_COST_MIN, SYNERGY_HIGH_LIFT, WINCON_CHARACTER_LORE_MIN,
};
pub use vocab::{CardVocabulary, VocabularyError, VOCAB_SCHEMA_VERSION};

/// The feature-schema version produced by this crate. Bump on any change
/// to the feature layouts; artifacts record it and refuse mismatches.
pub const FEATURE_SCHEMA_VERSION: u32 = 1;
