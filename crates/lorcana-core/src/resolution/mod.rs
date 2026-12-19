//! The deterministic resolution machine.
//!
//! Effects resolve through explicit
//! [`ResolutionStep`](crate::resolution::ResolutionStep) continuations
//! rather than unrestricted recursion: effect work, nested actions,
//! payments, choices, bag barriers, game-state checkpoints, and duration
//! checkpoints are scheduled work the
//! [`Resolver`](crate::resolution::Resolver) consumes. A step either
//! completes, yields a choice or payment, schedules continuations, or
//! reports failure.
//!
//! The machine is suspension-based: when a player decision is required, the
//! parked step stays at the front of the queue and
//! [`Resolver::run`](crate::resolution::Resolver::run) returns
//! [`ResolutionOutcome::AwaitingChoice`](crate::resolution::ResolutionOutcome::AwaitingChoice);
//! submitting an answer continues the resolution. Every run is deterministic
//! and bounded by explicit step and depth limits.

mod error;
mod machine;
mod step;

pub use error::ResolutionError;
pub use machine::{ResolutionLimits, Resolver};
pub use step::{
    ChoiceAnswer, ChoiceRequest, EffectCursor, FailureKind, OptionalAnswer, PendingChoice,
    PendingDecision, PendingPayment, RecordedFailure, ResolutionOutcome, ResolutionStep,
};
