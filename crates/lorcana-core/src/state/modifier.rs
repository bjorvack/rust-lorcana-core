//! Characteristic modifiers and their timing.
//!
//! Modifiers are records that derive current characteristics from printed
//! values. They never overwrite a card's printed statistics.

use serde::{Deserialize, Serialize};

use crate::expression::ability::Permission;
use crate::expression::values::{Characteristic, ConditionExpr, Duration, ValueExpr};

use super::id::{EffectInstanceId, EventId, ModifierId, ObjectInstanceId, PlayerId};
/// How a modifier combines with the current characteristic value.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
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
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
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

/// One generated prevention of a rules-governed action on an in-play
/// object. Unlike a numeric modifier this has no amount or operation: any
/// active instance means prevention applies, and prevention supersedes
/// permission (CR 1.2.2).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleModifier {
    /// The modifier's stable identifier.
    pub id: ModifierId,
    /// The object whose action is prevented.
    pub target: ObjectInstanceId,
    /// The prevented action.
    pub permission: Permission,
    /// The generated effect that created this modifier, if any.
    pub source: Option<EffectInstanceId>,
    /// How long the prevention lasts.
    pub duration: Duration,
    /// The event that created this modifier, if any.
    pub generation_event: Option<EventId>,
    /// The controller of the effect that created the modifier.
    pub controller: PlayerId,
    /// The turn number when the modifier was created.
    pub generation_turn: u32,
    /// The event sequence position when the modifier was created.
    pub generation_sequence: u32,
    /// An escape condition that lifts the prevention: while it holds for
    /// the prevented object, the permission is not denied ("can't ready
    /// unless at a location", CR 1.2.2). Evaluated state-only with the
    /// prevented object as both source and target.
    pub unless: Option<ConditionExpr>,
}

/// One generated permission on an in-play object: a normally-illegal
/// action the bearer may take while the grant is active. Grants are the
/// counterpart of [`RuleModifier`] and never flow through the prevention
/// checks (CR 1.2.2 keeps prevention supreme).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PermissionModifier {
    /// The modifier's stable identifier.
    pub id: ModifierId,
    /// The object receiving the permission.
    pub target: ObjectInstanceId,
    /// The permitted action.
    pub grant: crate::expression::ability::PermissionGrant,
    /// The generated effect that created this modifier, if any.
    pub source: Option<EffectInstanceId>,
    /// How long the permission lasts.
    pub duration: Duration,
    /// The event that created this modifier, if any.
    pub generation_event: Option<EventId>,
    /// The controller of the effect that created the modifier.
    pub controller: PlayerId,
    /// The turn number when the modifier was created.
    pub generation_turn: u32,
    /// The event sequence position when the modifier was created.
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
