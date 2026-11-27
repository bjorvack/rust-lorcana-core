//! Characteristic modifiers and their timing.
//!
//! Modifiers are records that derive current characteristics from printed
//! values. They never overwrite a card's printed statistics.

use crate::expression::values::{Characteristic, Duration, ValueExpr};

use super::id::{EffectInstanceId, EventId, ModifierId, ObjectInstanceId, PlayerId};
/// How a modifier combines with the current characteristic value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModifierOperation {
    /// Add the amount to the current value.
    Add,
    /// Subtract the amount from the current value.
    Subtract,
    /// Replace the current value with the amount.
    Set,
    /// Take the smaller of the current value and the amount.
    Min,
    /// Take the larger of the current value and the amount.
    Max,
}

/// When a modifier's amount is evaluated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmountTiming {
    /// Evaluated once when the modifier is created.
    ResolvedOnce,
    /// Re-evaluated whenever the characteristic is queried.
    Continuous,
    /// Re-evaluated from the event log on each query.
    Historical,
}

/// Whether a static effect is applied at resolution or updates continuously.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationMode {
    /// Affects only targets present when the modifier is created.
    AppliedAtResolution,
    /// Affects any card that later matches the modifier's scope.
    Continuous,
}

/// One characteristic modifier on an in-play object.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Modifier {
    /// The modifier's stable identifier.
    pub id: ModifierId,
    /// The object whose characteristic is modified.
    pub target: ObjectInstanceId,
    /// Which characteristic is modified.
    pub characteristic: Characteristic,
    /// How the amount combines with the value.
    pub operation: ModifierOperation,
    /// The amount expression.
    pub amount: ValueExpr,
    /// The amount captured at creation when [`AmountTiming::ResolvedOnce`].
    pub resolved_amount: Option<i32>,
    /// When the amount is evaluated.
    pub timing: AmountTiming,
    /// The generated effect that created this modifier, if any.
    pub source: Option<EffectInstanceId>,
    /// How long the modifier lasts.
    pub duration: Duration,
    /// Whether the modifier is applied at resolution or continuously.
    pub application_mode: ApplicationMode,
    /// The event that created this modifier, if any.
    pub generation_event: Option<EventId>,
    /// The controller of the effect that created the modifier, captured at
    /// creation so turn-relative durations stay stable.
    pub controller: PlayerId,
    /// The turn number when the modifier was created.
    pub generation_turn: u32,
    /// The event sequence position when the modifier was created; with
    /// [`Modifier::generation_turn`] it forms the creation watermark used by
    /// `UntilEvent` durations.
    pub generation_sequence: u32,
}

impl Modifier {
    /// Creates a modifier. Callers should supply `resolved_amount` when the
    /// timing is [`AmountTiming::ResolvedOnce`].
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub(crate) fn new(
        id: ModifierId,
        target: ObjectInstanceId,
        characteristic: Characteristic,
        operation: ModifierOperation,
        amount: ValueExpr,
        resolved_amount: Option<i32>,
        timing: AmountTiming,
        source: Option<EffectInstanceId>,
        duration: Duration,
        application_mode: ApplicationMode,
        generation_event: Option<EventId>,
        controller: PlayerId,
        generation_turn: u32,
        generation_sequence: u32,
    ) -> Self {
        Self {
            id,
            target,
            characteristic,
            operation,
            amount,
            resolved_amount,
            timing,
            source,
            duration,
            application_mode,
            generation_event,
            controller,
            generation_turn,
            generation_sequence,
        }
    }
}
