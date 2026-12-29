//! Behavior coverage for the turn machine: deterministic setup, turn
//! phases, core player actions, action-local checkpoints, rollback, and
//! unsupported-action diagnostics (openspec change `add-turn-actions`).

mod abilities;
mod banish_bound_cost;
mod challenge;
mod challenge_triggers;
mod challenged_filter;
mod cost_paid_bindings;
mod durations;
mod effect_plays;
mod granted_triggers;
mod ink;
mod keywords;
mod locations;
mod payment;
mod permission_grants;
mod play;
mod play_triggers;
mod prevent_play;
mod quest;
mod ready_triggers;
mod rejection;
mod replacement_challenge;
mod replay;
mod resist;
mod shift;
mod static_ability_grants;
mod static_legality;
mod statics;
mod support;
mod triggers;
mod turn_boundary;
mod turn_structure;
mod unnamed_abilities;
mod zones;
