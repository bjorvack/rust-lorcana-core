//! Behavior coverage for the turn machine: deterministic setup, turn
//! phases, core player actions, action-local checkpoints, rollback, and
//! unsupported-action diagnostics (openspec change `add-turn-actions`).

mod abilities;
mod challenge;
mod challenge_triggers;
mod durations;
mod effect_plays;
mod ink;
mod keywords;
mod payment;
mod play;
mod play_triggers;
mod quest;
mod rejection;
mod replay;
mod resist;
mod shift;
mod static_legality;
mod statics;
mod support;
mod triggers;
mod turn_structure;
mod zones;
