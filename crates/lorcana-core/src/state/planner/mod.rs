//! The payment planner: declared costs become plans, plans become committed
//! payments.
//!
//! The planner keeps declaration, quote, and plan distinct: it quotes a
//! [`CostExpr`] with the applicable payment modifiers, selects a [`CostExpr`]
//! branch where required, resolves selections through a minimal
//! [`PaymentChoices`] seam, reserves resources, orders ink before dependent
//! selections, and applies the whole plan atomically. Events and payment
//! records are committed only after every operation succeeds; any failure
//! leaves the state exactly as it was (CR 1.7.6, CR 1.7.7).
//!
//! The planner is independent of the turn action that requested payment:
//! play processes, ability activation, `PayThen` effects, and additional
//! turn-action costs all plan through the same algebra.

mod commit;
mod plan;
mod play;
mod shift;
mod sing;

use std::collections::{BTreeMap, BTreeSet};

use crate::expression::cost::{CostExpr, PlayOptionKind};
use crate::expression::values::{
    BindingId, CardSelection, Characteristic, PaymentKind, PaymentPurpose, Zone,
};

use super::events::EventCause;
use super::id::{CardInstanceId, ObjectInstanceId, PaymentId, PaymentModifierId, PlayerId};
use super::payment::QuotedCost;
use super::zone::Visibility;

use self::plan::default_quantity_count;

/// Whether drying blocks an exert inside the paying context.
///
/// Activated abilities and singing require a ready *and dry* character
/// (CR 1.7.5, CR 3.2.2.1, CR 4.4.2.1); the same exert primitive inside a
/// resolving effect does not. The planner takes eligibility as input instead
/// of hard-coding turn-action rules.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExertEligibility {
    /// Any ready object may exert.
    AnyReady,
    /// Only ready objects that have not dried this turn may exert.
    ReadyAndDry,
}

/// The context a payment is planned and committed in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaymentContext {
    /// Why the payment is made.
    pub purpose: PaymentPurpose,
    /// The player paying the cost.
    pub controller: PlayerId,
    /// The card instance being played, when the payment is for a play.
    pub source_instance: Option<CardInstanceId>,
    /// The in-play object the payment originates from, if any.
    pub source_object: Option<ObjectInstanceId>,
    /// Whether drying blocks exertion in this context.
    pub exert_eligibility: ExertEligibility,
    /// The provenance recorded on the payment event.
    pub cause: EventCause,
}

impl PaymentContext {
    /// Builds the context for paying a card's play cost, including
    /// alternate costs such as Shift or singing.
    #[must_use]
    pub fn play(
        purpose: PaymentPurpose,
        controller: PlayerId,
        instance: CardInstanceId,
        cause: EventCause,
    ) -> Self {
        Self {
            purpose,
            controller,
            source_instance: Some(instance),
            source_object: None,
            exert_eligibility: ExertEligibility::ReadyAndDry,
            cause,
        }
    }

    /// Builds the context for a cost paid during effect resolution, such as
    /// a [`crate::expression::effects::EffectExpr::PayThen`] clause or an
    /// additional turn-action cost.
    #[must_use]
    pub fn for_effect(
        purpose: PaymentPurpose,
        controller: PlayerId,
        source_object: Option<ObjectInstanceId>,
        cause: EventCause,
    ) -> Self {
        Self {
            purpose,
            controller,
            source_instance: None,
            source_object,
            exert_eligibility: ExertEligibility::AnyReady,
            cause,
        }
    }

    /// Builds the context for a cost paid on a card that is not being
    /// played, such as a location's move cost (CR 4.7.3.3): the payment
    /// quotes against the card's definition so payment modifiers on that
    /// card apply, while the paying context is an ordinary turn action.
    #[must_use]
    pub fn card_cost(
        purpose: PaymentPurpose,
        controller: PlayerId,
        instance: CardInstanceId,
        source_object: Option<ObjectInstanceId>,
        cause: EventCause,
    ) -> Self {
        Self {
            purpose,
            controller,
            source_instance: Some(instance),
            source_object,
            exert_eligibility: ExertEligibility::AnyReady,
            cause,
        }
    }

    /// Builder override for the exert eligibility, for contexts that mix
    /// ability-style and effect-style payments.
    #[must_use]
    pub fn with_eligibility(mut self, eligibility: ExertEligibility) -> Self {
        self.exert_eligibility = eligibility;
        self
    }
}

/// One concrete, atomic payment operation inside a plan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaymentOperation {
    /// Exert a ready ink card (CR 4.3.2.4).
    ExertInk {
        /// The inkwell card to exert.
        instance: CardInstanceId,
    },
    /// Remove ink drop counters from a player's inkwell (CR 1.13.1.2).
    RemoveInkDropCounters {
        /// Whose inkwell.
        player: PlayerId,
        /// How many counters.
        count: u32,
    },
    /// Exert an in-play object, such as a singer or an ability activation.
    ExertObject {
        /// The object to exert.
        object: ObjectInstanceId,
    },
    /// Move a card to its owner's discard pile.
    DiscardCard {
        /// The card to discard.
        instance: CardInstanceId,
        /// The zone the card was planned from; commit verifies it again.
        from: Zone,
    },
    /// Move a card (or its whole stack) to its owner's discard pile.
    BanishCard {
        /// The card to banish.
        instance: CardInstanceId,
        /// The zone the card was planned from; commit verifies it again.
        from: Zone,
    },
    /// Move a card to a destination zone as the cost demands.
    MoveCard {
        /// The card to move.
        instance: CardInstanceId,
        /// The zone the card was planned from; commit verifies it again.
        from: Zone,
        /// The destination zone.
        destination: Zone,
        /// The owner of the destination zone.
        zone_owner: PlayerId,
        /// How the card's face is visible after the move.
        visibility: Visibility,
        /// The controller when the destination is [`Zone::Play`].
        controller: Option<PlayerId>,
    },
    /// A player loses lore, floored at zero.
    LoseLore {
        /// Who loses lore.
        player: PlayerId,
        /// How much lore.
        amount: u32,
    },
}

/// Resources already claimed by earlier obligations during planning.
///
/// One payment cannot satisfy two obligations (CR 1.5.3): ink cards,
/// ink drop counters, and identity-claiming card selections are reserved
/// the first time an obligation claims them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Reservations {
    ink_cards: BTreeSet<CardInstanceId>,
    ink_drop_counters: u32,
    claimed_cards: BTreeSet<CardInstanceId>,
}

/// The outcome of planning one cost node: its ordered operations plus the
/// declared and quoted ink totals it contributed, and any named payment
/// bindings its leaves recorded.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct NodePlan {
    operations: Vec<PaymentOperation>,
    declared_ink: u32,
    quoted_ink: u32,
    /// The resources identity-claiming leaves paid, by the payment binding
    /// the cost declared for them (CR 1.5.4's named payments).
    payment_bindings: BTreeMap<BindingId, PaidBinding>,
}

/// A concrete payment plan: the selected branch, the quoted totals, and the
/// ordered operations that satisfy the quote.
///
/// A plan is pure: planning never mutates state. [`commit_payment`] applies
/// it atomically.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentPlan {
    /// The selected [`CostExpr::OneOf`] branch, when one was chosen.
    pub branch: Option<usize>,
    /// The ink the card declared, before payment modifiers.
    pub declared_ink: u32,
    /// The ink quoted after payment modifiers, floored at zero.
    pub quoted_ink: u32,
    /// The signed sum of the modifiers consumed by this payment.
    pub modifier_adjustment: i32,
    /// The payment modifiers this payment consumes.
    pub consumed_modifiers: Vec<PaymentModifierId>,
    /// The ordered operations; ink first, then identity-claiming actions.
    pub operations: Vec<PaymentOperation>,
    /// The resources identity-claiming leaves paid, keyed by the payment
    /// binding the cost declared for them. The paying ability's effect
    /// reads these through `PaidWith`.
    pub payment_bindings: BTreeMap<BindingId, PaidBinding>,
    /// Why the payment is made.
    pub purpose: PaymentPurpose,
    /// The player paying the cost.
    pub controller: PlayerId,
}

/// The resources one identity-claiming cost leaf paid under a declared
/// payment binding: the paid cards and, for each, the characteristics it had
/// just before the payment moved it out of play (CR 6.7.7). A card in a
/// zone without effective characteristics — a discarded hand card, for
/// instance — records its printed values; a card kind without the
/// characteristic records nothing, so a later read fails loudly instead of
/// answering zero.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaidBinding {
    /// The cards this obligation paid, in application order.
    pub cards: Vec<CardInstanceId>,
    /// Each paid card's characteristics just before the payment applied.
    pub last_known: BTreeMap<(CardInstanceId, Characteristic), i64>,
}

/// A completed payment: the first-class record that dependent effects read.
///
/// The record keeps selected objects, operations, purpose, consumed
/// resources, and the declared-versus-quoted distinction so effect
/// resolution and historical queries never have to infer them from state
/// (CR 1.5.4, CR 4.3.2.3).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRecord {
    /// The payment identifier.
    pub id: PaymentId,
    /// Why the payment was made.
    pub purpose: PaymentPurpose,
    /// The player who paid.
    pub controller: PlayerId,
    /// The card instance played, when the payment was for a play.
    pub source_instance: Option<CardInstanceId>,
    /// The in-play object the payment originated from, if any.
    pub source_object: Option<ObjectInstanceId>,
    /// The selected [`CostExpr::OneOf`] branch, when one was chosen.
    pub branch: Option<usize>,
    /// The ink the card declared, before payment modifiers.
    pub declared_ink: u32,
    /// The ink quoted after payment modifiers.
    pub quoted_ink: u32,
    /// The signed sum of the modifiers consumed by this payment.
    pub modifier_adjustment: i32,
    /// The payment modifiers this payment consumed.
    pub consumed_modifiers: Vec<PaymentModifierId>,
    /// The operations applied, in application order.
    pub operations: Vec<PaymentOperation>,
    /// The ink cards exerted by this payment, in application order.
    pub paid_ink_cards: Vec<CardInstanceId>,
    /// The ink drop counters removed by this payment.
    pub removed_ink_drop_counters: u32,
    /// The objects exerted by this payment, such as singers.
    pub exerted_objects: Vec<ObjectInstanceId>,
    /// The cards selected by identity-claiming obligations, in application
    /// order.
    pub selected_cards: Vec<CardInstanceId>,
    /// The resources identity-claiming leaves paid, keyed by the payment
    /// binding the cost declared for them. The paying ability's effect
    /// reads these through `PaidWith`.
    pub payment_bindings: BTreeMap<BindingId, PaidBinding>,
    /// The lore losses applied by this payment.
    pub lore_lost: Vec<(PlayerId, u32)>,
    /// The turn the payment was committed in.
    pub turn: u32,
}

impl PaymentRecord {
    /// Whether this payment consumed resources of `kind`.
    ///
    /// Exerted ink cards and removed ink drop counters are distinct recorded
    /// operations, so card text can tell paying ink from removing ink drops
    /// for another purpose (CR 1.13.1.2).
    #[must_use]
    pub fn used_kind(&self, kind: PaymentKind) -> bool {
        match kind {
            PaymentKind::Ink => !self.paid_ink_cards.is_empty(),
            PaymentKind::InkDrop => self.removed_ink_drop_counters > 0,
        }
    }
}

/// How an ink obligation is split between ink cards and ink drop counters.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InkPayment {
    /// The ready ink cards to exert, a subset of the offered cards.
    pub cards: Vec<CardInstanceId>,
    /// How many ink drop counters to remove.
    pub counters: u32,
}

/// The minimal choice seam between the planner and the selecting player.
///
/// The planner requests choices; implementations answer. The default
/// implementations are deterministic: the first payable branch, the minimal
/// legal quantity in candidate order, and ink paid from ready ink cards in
/// inkwell order before ink drop counters. Effect resolution may later
/// replace this seam with interactive choice requests without changing the
/// planner.
pub trait PaymentChoices {
    /// Which [`CostExpr::OneOf`] branch to pay, or `None` to let the planner
    /// try branches in order and pick the first payable one.
    fn choose_branch(&mut self, branches: usize) -> Option<usize> {
        let _ = branches;
        None
    }

    /// Which cards to select from `candidates`. Implementations must return
    /// distinct cards from the candidate list that satisfy the selection's
    /// quantity.
    fn choose_cards(
        &mut self,
        selection: &CardSelection,
        candidates: &[CardInstanceId],
    ) -> Vec<CardInstanceId> {
        let count = default_quantity_count(
            selection.quantity,
            u32::try_from(candidates.len()).unwrap_or(u32::MAX),
        );
        candidates.iter().copied().take(count as usize).collect()
    }

    /// How to pay an ink obligation: which ready ink cards to exert and how
    /// many ink drop counters to remove (CR 4.3.2.4). The planner verifies
    /// the answer covers the obligation exactly.
    fn choose_ink_payment(
        &mut self,
        ready_cards: &[CardInstanceId],
        available_counters: u32,
        needed: u32,
    ) -> InkPayment {
        let from_cards = needed.min(u32::try_from(ready_cards.len()).unwrap_or(u32::MAX)) as usize;
        let from_counters =
            (needed - u32::try_from(from_cards).unwrap_or(u32::MAX)).min(available_counters);
        InkPayment {
            cards: ready_cards.iter().copied().take(from_cards).collect(),
            counters: from_counters,
        }
    }
}

/// The deterministic default choice source used by tests and headless runs.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DeterministicChoices;

impl PaymentChoices for DeterministicChoices {}

/// How a cost-gated clause treats a payment it cannot make.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PayGate {
    /// The cost must be paid; failure skips the dependent effect
    /// (CR 6.1.5.1).
    Mandatory,
    /// The cost is optional; failure behaves like declining the option.
    Optional,
}

/// The outcome of a cost-gated payment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PayThenOutcome {
    /// The payment succeeded and its record is available to the dependent
    /// effect.
    Paid(Box<PaymentRecord>),
    /// A mandatory payment could not be made; the dependent effect does not
    /// occur while independent clauses still resolve where the rules allow.
    Failed,
    /// An optional payment was not made; recorded as declined rather than as
    /// a successful payment followed by an effect.
    Declined,
}

/// One play option resolved against the current state: its kind, declared
/// cost, and quoted cost.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedPlayOption {
    /// The option's position among the card's play options; `0` is normal
    /// play.
    pub index: usize,
    /// Which kind of play this is.
    pub kind: PlayOptionKind,
    /// The cost the option declares, before payment modifiers.
    pub declared: CostExpr,
    /// The cost quoted after applicable payment modifiers.
    pub quoted: QuotedCost,
}

pub use commit::{commit_payment, pay_cost, pay_then, resolve_pay_then};
pub use plan::plan_payment;
pub use play::{
    choose_play_option, free_ability_cost, plan_card_play, plan_turn_action_payment, play_options,
};
pub use shift::{pay_shift, plan_shift, shift_keyword_of, shift_targets};
pub use sing::{
    effective_singing_cost, effective_singing_cost_of, plan_singing, sing_song, singing_candidates,
};

#[cfg(test)]
mod tests;
