//! The turn machine: deterministic setup, turn phases, and core player
//! actions.
//!
//! Every action is an explicit process with official internal ordering
//! (CR 4.1–4.7): validate the complete action, commit it atomically, then
//! run the game-state check and bag barrier at the official points. A
//! rejected command changes nothing (CR 1.7.6); a committed action's
//! triggers resolve through the bag before the next command is accepted
//! (CR 4.1.2).
//!
//! Behavior coverage lives in `crates/lorcana-core/tests/turn_actions.rs`.

mod command;
mod machine;

pub use command::{ActionRejection, RejectionKind, TurnCommand, TurnOutcome, UnsupportedAction};
pub use machine::{TurnError, TurnMachine};
