//! The play model: a burn stack whose policy head scores the enumerated
//! candidate actions with a masked softmax (design D2 — never a fixed
//! action-space softmax), a value head, and the lore / game-end auxiliary
//! heads that read only the state representation (design D6).
//!
//! All modules are backend-free: burn 0.22 selects the execution backend
//! at runtime through a `Device`; every device this crate creates is
//! [`Device::flex()`](burn::tensor::Device) (see the training-stack
//! decision in `docs/ai-arena.md`). The `metal` feature must stay off:
//! burn internals (`ModuleOptimizer::load_record`) place restored state on
//! `Device::default()`, which prefers compiled-in GPU backends and would
//! initialize a GPU server even on headless machines.
//!
//! The forward pass is table-driven: the [`crate::CardTable`] holds every
//! vocabulary definition's input features as one tensor, the card encoder
//! runs over the whole table each pass, and state slots and action
//! references gather rows from the resulting embedding table. Every
//! forward is therefore self-contained (no stale caches under PPO weight
//! updates) and batch composition never changes a decision (the
//! rl-models determinism requirement).
//!
//! Artifacts go through burn-store with metadata binding the vocabulary
//! hash and the feature-schema version; a mismatched artifact refuses to
//! load (the [`crate::artifact`] module).

pub mod agent;
pub mod artifact;
mod buffer;
mod card_table;
pub mod catalog;
pub mod environment;
pub mod eval;
mod features;
mod model;
pub mod policy;
pub mod trainer;

pub use agent::{TrainedAgent, TrainedAgentError};

pub use buffer::{AuxTarget, RolloutBuffer, TransitionRecord};
pub use card_table::CardTable;
pub use environment::{EpisodeEnvironment, EpisodeObservation};
pub use eval::{
    load_anchors, resolve_anchors, AnchorDeck, BestCheckpoint, BestTracker, EvalConfig, EvalReport,
    GateStates, Opponent, PolicyAgent,
};
pub use features::{card_table_inputs, decision_batch, decisions_batch, ActionBatch, StateBatch};
pub use model::{
    PlayPolicy, PlayPolicyConfig, PolicyOutput, ACTION_KIND_INPUT_WIDTH, CARD_EMBED, DEF_EMBED_DIM,
    HAND_DYN_WIDTH, MODIFIER_DYN_WIDTH, OBJECT_DYN_WIDTH, STATE_EMBED,
};
pub use policy::{PolicyDriver, SampledDecision};
pub use trainer::{
    EpisodeOutput, IncumbentBaseline, PpoConfig, PpoTrainer, PromotionVerdict, RunCursor,
    TrainingError, UpdateMetrics,
};
