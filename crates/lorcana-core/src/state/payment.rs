//! Payment-domain state: modifiers that adjust quoted costs and the
//! provenance recorded on payment-caused events.
//!
//! A payment modifier is floating, duration-bound state that changes the
//! amount paid for a cost without rewriting the declared cost (CR 1.5.4).
//! Payment provenance ties recorded events to the payment that caused them
//! so historical queries can distinguish paying ink from removing
//! resources for another purpose.

use crate::expression::values::{Duration, KindFilter, PaymentPurpose};

use super::id::{CardInstanceId, EffectInstanceId, PaymentId, PaymentModifierId, PlayerId};

/// What a payment modifier applies to.
///
/// Scopes mirror the official payment-modifier shapes: reductions for "the
/// next [card type] you play" and self-referential reductions for playing a
/// specific card (CR 4.3.6).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaymentModifierScope {
    /// The next card the controller plays that matches the filter.
    NextCardPlayed {
        /// Restricts which card kinds the modifier applies to; `None`
        /// matches every card.
        filter: Option<KindFilter>,
    },
    /// Playing one specific card instance, such as a self-referential
    /// reduction on the card carrying the ability.
    SpecificCard {
        /// The card the modifier applies to.
        instance: CardInstanceId,
    },
}

/// A stored adjustment to the amount paid for a cost.
///
/// The adjustment is summed into the quoted total; negative values reduce
/// the amount paid. The declared cost on the card definition is never
/// rewritten.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentModifier {
    /// The modifier identifier.
    pub id: PaymentModifierId,
    /// The signed adjustment applied to the quoted total.
    pub adjustment: i32,
    /// What the modifier applies to.
    pub scope: PaymentModifierScope,
    /// The controller whose payments the modifier adjusts.
    pub controller: PlayerId,
    /// The generated effect that created the modifier, if any.
    pub source: Option<EffectInstanceId>,
    /// How long the modifier lasts.
    pub duration: Duration,
    /// The turn in which the modifier was created.
    pub created_turn: u32,
}

/// The payment a recorded event belongs to.
///
/// Recorded only on events caused by a cost, after the payment succeeded;
/// the resource flags let historical queries distinguish ink paid by
/// exerting ink cards from ink drop counters removed for another purpose.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaymentProvenance {
    /// The payment this event belongs to.
    pub id: PaymentId,
    /// Why the payment was made.
    pub purpose: PaymentPurpose,
    /// Whether the payment exerted ready ink cards.
    pub used_ink_cards: bool,
    /// Whether the payment removed ink drop counters.
    pub used_ink_drop_counters: bool,
}
