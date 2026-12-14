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

use std::collections::BTreeSet;

use crate::expression::cost::{CostExpr, Placement, PlayOptionKind};
use crate::expression::keyword::Keyword;
use crate::expression::values::{
    CardQuery, CardSelection, Chooser, EventKind, KindFilter, PaymentKind, PaymentPurpose,
    PlayerRef, Quantity, ValueExpr, Zone,
};
use crate::schema::{CardDefinition, CardKind};

use super::events::EventCause;
use super::game::{GameState, GameStateError, ZoneTransition, ZoneTransitionBatch};
use super::id::{CardInstanceId, ObjectInstanceId, PaymentId, PaymentModifierId, PlayerId};
use super::payment::{PaymentProvenance, QuotedCost};
use super::zone::Visibility;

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
/// declared and quoted ink totals it contributed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct NodePlan {
    operations: Vec<PaymentOperation>,
    declared_ink: u32,
    quoted_ink: u32,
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
    /// Why the payment is made.
    pub purpose: PaymentPurpose,
    /// The player paying the cost.
    pub controller: PlayerId,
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

/// The minimal legal quantity a selection demands, given the candidates.
fn default_quantity_count(quantity: Quantity, available: u32) -> u32 {
    match quantity {
        Quantity::Exactly(n) | Quantity::AtLeast(n) => n.min(available),
        Quantity::UpTo(_) | Quantity::AnyNumber => 0,
        Quantity::Between { min, .. } => min.min(available),
        Quantity::AllMatching => available,
    }
}

/// Whether `count` selections satisfy the selection's quantity.
fn quantity_satisfied(quantity: Quantity, count: u32, candidates: u32) -> bool {
    match quantity {
        Quantity::Exactly(n) => count == n,
        Quantity::UpTo(n) => count <= n,
        Quantity::AtLeast(n) => count >= n && count <= candidates,
        Quantity::Between { min, max } => count >= min && count <= max && count <= candidates,
        Quantity::AnyNumber => true,
        Quantity::AllMatching => count == candidates,
    }
}

/// Whether `err` means "this payment cannot be paid" rather than "the engine
/// cannot express this".
///
/// Plan failures are retryable across `OneOf` branches and are reported by
/// [`resolve_pay_then`] as skipped or declined; engine errors fail loudly.
fn is_plan_failure(err: &GameStateError) -> bool {
    matches!(
        err,
        GameStateError::InvalidMove(_) | GameStateError::InsufficientInkDropCounters { .. }
    )
}

/// The card definition of `instance`, if the state has it loaded.
fn definition_of(
    state: &GameState,
    instance: CardInstanceId,
) -> Result<&CardDefinition, GameStateError> {
    let card = state.instances.get(&instance).ok_or(GameStateError::UnknownCard(instance))?;
    state
        .definition(&card.definition_id)
        .ok_or_else(|| GameStateError::UnknownDefinition(card.definition_id.clone()))
}

/// Whether modifiers with this purpose are consumed by the payment.
///
/// Play purposes consume "the next card you play" modifiers even when the
/// reduced amount is never paid, including alternate-cost and free plays
/// (CR 4.3.6). Effect costs and turn-action costs are not card plays.
fn consumes_play_modifiers(purpose: PaymentPurpose) -> bool {
    matches!(
        purpose,
        PaymentPurpose::PlayCard | PaymentPurpose::PlayAction | PaymentPurpose::AlternateCost
    )
}

/// The payment modifiers the context consumes and their signed adjustment.
fn consumable_modifiers(
    state: &GameState,
    ctx: &PaymentContext,
) -> Result<(Vec<PaymentModifierId>, i32), GameStateError> {
    let Some(instance) = ctx.source_instance else { return Ok((Vec::new(), 0)) };
    if !consumes_play_modifiers(ctx.purpose) {
        return Ok((Vec::new(), 0));
    }
    let definition = definition_of(state, instance)?;
    let applicable = state.applicable_payment_modifiers(ctx.controller, instance, definition)?;
    let mut adjustment = 0i64;
    for modifier in &applicable {
        adjustment += i64::from(modifier.adjustment);
    }
    let adjustment = i32::try_from(adjustment).map_err(|_| GameStateError::IntegerOverflow)?;
    Ok((applicable.iter().map(|modifier| modifier.id).collect(), adjustment))
}

/// Resolves the cards a query can act on, mirroring the state engine's
/// supported filters and failing loudly on unsupported ones.
fn candidates_for_query(
    state: &GameState,
    query: &CardQuery,
    controller: PlayerId,
) -> Result<Vec<CardInstanceId>, GameStateError> {
    if query.classifications.is_some()
        || query.name.is_some()
        || query.inks.is_some()
        || query.stat.is_some()
        || query.group.is_some()
        || query.filter_group.is_some()
        || query.exclude.is_some()
        || query.stack_position.is_some()
    {
        return Err(GameStateError::UnsupportedValue(
            "card query filter not supported by the payment planner",
        ));
    }
    let owners: Vec<PlayerId> = match query.owner {
        PlayerRef::You => vec![controller],
        PlayerRef::Opponent => state.players.opponents_of(controller)?,
        PlayerRef::Any => state.players.all().to_vec(),
        PlayerRef::Iterated => {
            return Err(GameStateError::UnsupportedValue(
                "player reference not supported in card query",
            ))
        }
    };
    let mut candidates = Vec::new();
    match query.zone {
        Zone::Play => {
            for &object_id in state.zones.play() {
                let Some(object) = state.objects.get(&object_id) else { continue };
                if !object.is_in_play() || !owners.contains(&object.controller) {
                    continue;
                }
                let Some(top) = object.stack.top() else { continue };
                if !state.kind_matches(&top.definition_id, query.card_type) {
                    continue;
                }
                if let Some(state_filter) = query.state {
                    if !object_matches_state_filter(object, state_filter) {
                        continue;
                    }
                }
                candidates.push(top.instance_id);
            }
        }
        Zone::Bag => {
            return Err(GameStateError::UnsupportedValue(
                "cards never occupy the bag zone; the bag holds resolving effects",
            ))
        }
        zone => {
            for owner in owners {
                for instance in state.zones.cards_in_zone(zone, owner)? {
                    let card = state
                        .instances
                        .get(instance)
                        .ok_or(GameStateError::UnknownCard(*instance))?;
                    if !state.kind_matches(&card.definition_id, query.card_type) {
                        continue;
                    }
                    if let Some(state_filter) = query.state {
                        let matches = match (zone, state_filter) {
                            (Zone::Inkwell, filter) => {
                                let exerted = state.exerted_ink.contains(instance);
                                match filter {
                                    crate::expression::values::StateFilter::Ready => !exerted,
                                    crate::expression::values::StateFilter::Exerted => exerted,
                                    _ => false,
                                }
                            }
                            _ => return Err(GameStateError::UnsupportedValue(
                                "card state filter not supported by the payment planner in this zone",
                            )),
                        };
                        if !matches {
                            continue;
                        }
                    }
                    candidates.push(*instance);
                }
            }
        }
    }
    Ok(candidates)
}

/// Whether an in-play object satisfies a card-state filter.
fn object_matches_state_filter(
    object: &super::stack::Object,
    filter: crate::expression::values::StateFilter,
) -> bool {
    use crate::expression::values::StateFilter;
    match filter {
        StateFilter::Ready => object.ready,
        StateFilter::Exerted => !object.ready,
        StateFilter::Damaged => object.damage > 0,
        StateFilter::Undamaged => object.damage == 0,
    }
}

/// Whether `instance`'s object may exert inside the paying context.
fn object_exert_eligible(
    state: &GameState,
    instance: CardInstanceId,
    ctx: &PaymentContext,
) -> bool {
    let Some(object_id) = state.object_for_instance(instance) else { return false };
    let Some(object) = state.objects.get(&object_id) else { return false };
    if !object.ready {
        return false;
    }
    if ctx.exert_eligibility == ExertEligibility::ReadyAndDry && object.drying {
        return false;
    }
    true
}

/// Resolves a player chooser that has no selection request of its own.
fn resolve_chooser(
    chooser: Chooser,
    state: &GameState,
    ctx: &PaymentContext,
) -> Result<PlayerId, GameStateError> {
    match chooser {
        Chooser::Controller | Chooser::Specific(PlayerRef::You) => Ok(ctx.controller),
        Chooser::Specific(PlayerRef::Opponent) => state
            .players
            .opponents_of(ctx.controller)?
            .first()
            .copied()
            .ok_or(GameStateError::InvalidMove("no opponent to resolve the chooser against")),
        Chooser::Specific(PlayerRef::Any | PlayerRef::Iterated) => {
            Err(GameStateError::UnsupportedValue(
                "player chooser needs a selection request the cost does not carry",
            ))
        }
        Chooser::TriggeringPlayer => Err(GameStateError::UnsupportedValue(
            "triggering-player chooser is not available in the payment planner",
        )),
        Chooser::Random => Err(GameStateError::UnsupportedValue(
            "random chooser is not available in the payment planner",
        )),
    }
}

/// The destination owner and controller for a cost-paid card move.
fn destination_ownership(
    state: &GameState,
    instance: CardInstanceId,
    destination: Zone,
) -> Result<(PlayerId, Option<PlayerId>), GameStateError> {
    let card = state.instances.get(&instance).ok_or(GameStateError::UnknownCard(instance))?;
    match destination {
        Zone::Play => Ok((card.controller, Some(card.controller))),
        Zone::Bag => Err(GameStateError::UnsupportedValue(
            "cards cannot be paid into the bag; the bag holds resolving effects",
        )),
        _ => Ok((card.owner, None)),
    }
}

/// The visibility a card has after a cost-paid move to `destination`.
fn destination_visibility(destination: Zone) -> Result<Visibility, GameStateError> {
    match destination {
        Zone::Play | Zone::Discard => Ok(Visibility::FaceUp),
        Zone::Hand | Zone::Deck | Zone::Inkwell => Ok(Visibility::FaceDown),
        Zone::Bag => Err(GameStateError::UnsupportedValue(
            "cards cannot be paid into the bag; the bag holds resolving effects",
        )),
    }
}

/// Reserves ink for one quoted obligation (CR 4.3.2.4).
fn reserve_ink(
    state: &GameState,
    player: PlayerId,
    needed: u32,
    reservations: &mut Reservations,
    choices: &mut dyn PaymentChoices,
) -> Result<Vec<PaymentOperation>, GameStateError> {
    if needed == 0 {
        return Ok(Vec::new());
    }
    let ready: Vec<CardInstanceId> = state
        .ready_ink_cards(player)?
        .filter(|instance| !reservations.ink_cards.contains(instance))
        .collect();
    let ready_count = u32::try_from(ready.len()).map_err(|_| GameStateError::IntegerOverflow)?;
    let counters_available =
        state.ink_drop_counter_count(player)?.saturating_sub(reservations.ink_drop_counters);
    let available =
        ready_count.checked_add(counters_available).ok_or(GameStateError::IntegerOverflow)?;
    if available < needed {
        return Err(GameStateError::InvalidMove(
            "not enough ready ink cards and ink drop counters to pay the ink obligation",
        ));
    }
    let payment = choices.choose_ink_payment(&ready, counters_available, needed);
    let mut seen = BTreeSet::new();
    for instance in &payment.cards {
        if !ready.contains(instance) || !seen.insert(*instance) {
            return Err(GameStateError::InvalidMove(
                "ink payment must exert distinct ready ink cards",
            ));
        }
    }
    let card_total =
        u32::try_from(payment.cards.len()).map_err(|_| GameStateError::IntegerOverflow)?;
    if card_total.checked_add(payment.counters) != Some(needed)
        || payment.counters > counters_available
    {
        return Err(GameStateError::InvalidMove(
            "ink payment split does not satisfy the obligation exactly",
        ));
    }
    let mut operations = Vec::new();
    for instance in payment.cards {
        reservations.ink_cards.insert(instance);
        operations.push(PaymentOperation::ExertInk { instance });
    }
    if payment.counters > 0 {
        reservations.ink_drop_counters += payment.counters;
        operations
            .push(PaymentOperation::RemoveInkDropCounters { player, count: payment.counters });
    }
    Ok(operations)
}

/// One identity-claiming card obligation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CardAction {
    /// Exert the selected cards.
    Exert,
    /// Discard the selected cards.
    Discard,
    /// Banish the selected cards.
    Banish,
    /// Move the selected cards to a destination.
    Move { destination: Zone, placement: Placement },
}

/// Reserves cards for one identity-claiming obligation.
fn plan_card_action(
    state: &GameState,
    selection: &CardSelection,
    action: CardAction,
    ctx: &PaymentContext,
    choices: &mut dyn PaymentChoices,
    reservations: &mut Reservations,
) -> Result<Vec<PaymentOperation>, GameStateError> {
    let mut candidates = candidates_for_query(state, &selection.query, ctx.controller)?;
    candidates.retain(|instance| !reservations.claimed_cards.contains(instance));
    if action == CardAction::Exert {
        candidates.retain(|instance| object_exert_eligible(state, *instance, ctx));
    }
    let picked = choices.choose_cards(selection, &candidates);
    let mut seen = BTreeSet::new();
    for instance in &picked {
        if !candidates.contains(instance) || !seen.insert(*instance) {
            return Err(GameStateError::InvalidMove(
                "selection must be a distinct subset of the candidates",
            ));
        }
    }
    if !quantity_satisfied(
        selection.quantity,
        u32::try_from(picked.len()).unwrap_or(u32::MAX),
        u32::try_from(candidates.len()).unwrap_or(u32::MAX),
    ) {
        return Err(GameStateError::InvalidMove("selection does not satisfy its quantity"));
    }

    let mut operations = Vec::new();
    for instance in picked {
        reservations.claimed_cards.insert(instance);
        operations.push(match action {
            CardAction::Exert => {
                let object = state
                    .object_for_instance(instance)
                    .ok_or(GameStateError::UnknownCard(instance))?;
                PaymentOperation::ExertObject { object }
            }
            CardAction::Discard => {
                PaymentOperation::DiscardCard { instance, from: selection.query.zone }
            }
            CardAction::Banish => {
                PaymentOperation::BanishCard { instance, from: selection.query.zone }
            }
            CardAction::Move { destination, placement } => {
                if placement == Placement::Bottom {
                    return Err(GameStateError::UnsupportedValue(
                        "bottom placement is not supported by the payment planner",
                    ));
                }
                let (zone_owner, controller) = destination_ownership(state, instance, destination)?;
                let visibility = destination_visibility(destination)?;
                PaymentOperation::MoveCard {
                    instance,
                    from: selection.query.zone,
                    destination,
                    zone_owner,
                    visibility,
                    controller,
                }
            }
        });
    }
    Ok(operations)
}

/// Plans one quoted cost node against its declared counterpart.
///
/// `declared` and `quoted` always share their structure: quoting changes ink
/// amounts only. The planner fails loudly if that invariant ever breaks.
fn plan_node(
    state: &GameState,
    declared: &QuotedCost,
    quoted: &QuotedCost,
    ctx: &PaymentContext,
    choices: &mut dyn PaymentChoices,
    reservations: &mut Reservations,
) -> Result<NodePlan, GameStateError> {
    let node = match quoted {
        QuotedCost::None => NodePlan::default(),
        QuotedCost::All(children) => {
            let declared_children = declared_children(declared, quoted)?;
            let mut node = NodePlan::default();
            for (declared_child, quoted_child) in declared_children.iter().zip(children) {
                let child =
                    plan_node(state, declared_child, quoted_child, ctx, choices, reservations)?;
                node.operations.extend(child.operations);
                node.declared_ink += child.declared_ink;
                node.quoted_ink += child.quoted_ink;
            }
            node
        }
        QuotedCost::OneOf(children) => {
            let declared_children = declared_children(declared, quoted)?.to_vec();
            let (index, child) =
                plan_one_of(state, &declared_children, children, ctx, choices, reservations)?;
            let _ = index;
            child
        }
        QuotedCost::Ink(amount) => {
            let operations = reserve_ink(state, ctx.controller, *amount, reservations, choices)?;
            NodePlan {
                declared_ink: declared_ink_amount(declared)?,
                quoted_ink: *amount,
                operations,
            }
        }
        QuotedCost::Exert(selection) => {
            plan_leaf(state, selection, CardAction::Exert, ctx, choices, reservations)?
        }
        QuotedCost::ExertSource => plan_source_exert(state, ctx, reservations)?,
        QuotedCost::BanishSource => plan_source_banish(state, ctx, reservations)?,
        QuotedCost::Discard(selection) => {
            plan_leaf(state, selection, CardAction::Discard, ctx, choices, reservations)?
        }
        QuotedCost::Banish(selection) => {
            plan_leaf(state, selection, CardAction::Banish, ctx, choices, reservations)?
        }
        QuotedCost::MoveCards { cards, destination, placement } => plan_leaf(
            state,
            cards,
            CardAction::Move { destination: *destination, placement: *placement },
            ctx,
            choices,
            reservations,
        )?,
        QuotedCost::RemoveCounters(counters) => {
            plan_counter_removal(state, counters, ctx, reservations)?
        }
        QuotedCost::LoseLore { player, amount } => {
            let payer = resolve_chooser(*player, state, ctx)?;
            let operations = vec![PaymentOperation::LoseLore { player: payer, amount: *amount }];
            NodePlan { operations, declared_ink: 0, quoted_ink: 0 }
        }
    };
    Ok(node)
}

/// The declared ink amount of an ink leaf.
fn declared_ink_amount(declared: &QuotedCost) -> Result<u32, GameStateError> {
    match declared {
        QuotedCost::Ink(amount) => Ok(*amount),
        _ => Err(GameStateError::UnsupportedValue("declared and quoted cost structures diverged")),
    }
}

/// The declared children of a composite node, verifying shape preservation.
fn declared_children<'a>(
    declared: &'a QuotedCost,
    quoted: &QuotedCost,
) -> Result<&'a [QuotedCost], GameStateError> {
    match (declared, quoted) {
        (QuotedCost::All(declared), QuotedCost::All(_))
        | (QuotedCost::OneOf(declared), QuotedCost::OneOf(_)) => Ok(declared),
        _ => Err(GameStateError::UnsupportedValue("declared and quoted cost structures diverged")),
    }
}

/// Selects one payable branch and plans it.
///
/// An explicit branch choice from the choice source must plan or the payment
/// fails. Otherwise branches are attempted in order and the first payable
/// branch wins; its reservations are kept and later branches are never
/// partially applied (CR 4.3.2.2).
fn plan_one_of(
    state: &GameState,
    declared_branches: &[QuotedCost],
    quoted_branches: &[QuotedCost],
    ctx: &PaymentContext,
    choices: &mut dyn PaymentChoices,
    reservations: &mut Reservations,
) -> Result<(usize, NodePlan), GameStateError> {
    if let Some(index) = choices.choose_branch(quoted_branches.len()) {
        let declared = declared_branches
            .get(index)
            .ok_or(GameStateError::InvalidMove("branch index out of range"))?;
        let quoted = quoted_branches
            .get(index)
            .ok_or(GameStateError::InvalidMove("branch index out of range"))?;
        let plan = plan_node(state, declared, quoted, ctx, choices, reservations)?;
        return Ok((index, plan));
    }
    for (index, (declared, quoted)) in declared_branches.iter().zip(quoted_branches).enumerate() {
        let mut attempt = reservations.clone();
        match plan_node(state, declared, quoted, ctx, choices, &mut attempt) {
            Ok(plan) => {
                *reservations = attempt;
                return Ok((index, plan));
            }
            Err(err) if is_plan_failure(&err) => {}
            Err(err) => return Err(err),
        }
    }
    Err(GameStateError::InvalidMove("no payable branch"))
}

/// Plans the exertion of the object whose cost is being paid.
///
/// The source object is an identity-claiming resource just like a selected
/// card: its top card is reserved so the same object cannot satisfy two
/// exert obligations in one composite payment.
fn plan_source_exert(
    state: &GameState,
    ctx: &PaymentContext,
    reservations: &mut Reservations,
) -> Result<NodePlan, GameStateError> {
    let object = ctx
        .source_object
        .ok_or(GameStateError::InvalidMove("source-exert cost has no source object"))?;
    let current = state.objects.get(&object).ok_or(GameStateError::UnknownObject(object))?;
    if !current.ready {
        return Err(GameStateError::InvalidMove("object is not ready"));
    }
    if ctx.exert_eligibility == ExertEligibility::ReadyAndDry && current.drying {
        return Err(GameStateError::InvalidMove(
            "character is drying and cannot exert for this payment",
        ));
    }
    if let Some(instance) = current.top_instance() {
        if !reservations.claimed_cards.insert(instance) {
            return Err(GameStateError::InvalidMove(
                "source object is already reserved by another cost obligation",
            ));
        }
    }
    Ok(NodePlan {
        operations: vec![PaymentOperation::ExertObject { object }],
        declared_ink: 0,
        quoted_ink: 0,
    })
}

/// Plans banishing the object whose cost is being paid.
fn plan_source_banish(
    state: &GameState,
    ctx: &PaymentContext,
    reservations: &mut Reservations,
) -> Result<NodePlan, GameStateError> {
    let object = ctx
        .source_object
        .ok_or(GameStateError::InvalidMove("source-banish cost has no source object"))?;
    let current = state.objects.get(&object).ok_or(GameStateError::UnknownObject(object))?;
    let instance = current.top_instance().ok_or(GameStateError::UnknownObject(object))?;
    if !reservations.claimed_cards.insert(instance) {
        return Err(GameStateError::InvalidMove(
            "source object is already reserved by another cost obligation",
        ));
    }
    Ok(NodePlan {
        operations: vec![PaymentOperation::BanishCard { instance, from: Zone::Play }],
        declared_ink: 0,
        quoted_ink: 0,
    })
}

/// Plans a card-selection leaf.
fn plan_leaf(
    state: &GameState,
    selection: &CardSelection,
    action: CardAction,
    ctx: &PaymentContext,
    choices: &mut dyn PaymentChoices,
    reservations: &mut Reservations,
) -> Result<NodePlan, GameStateError> {
    let operations = plan_card_action(state, selection, action, ctx, choices, reservations)?;
    Ok(NodePlan { operations, declared_ink: 0, quoted_ink: 0 })
}

/// Plans a counter-removal leaf.
///
/// Only ink drop counters can be removed by a cost: they are the counters
/// the rules let a player remove from the Inkwell (CR 1.13.1.2), and the
/// cost shape carries no target object for damage counters. Anything else
/// fails loudly instead of silently removing nothing.
fn plan_counter_removal(
    state: &GameState,
    counters: &crate::expression::cost::CounterSelection,
    ctx: &PaymentContext,
    reservations: &mut Reservations,
) -> Result<NodePlan, GameStateError> {
    if counters.counter.as_str() != "ink_drop" {
        return Err(GameStateError::UnsupportedValue(
            "counter costs can only remove ink drop counters; other counter kinds have no \
             target in the cost shape",
        ));
    }
    let Quantity::Exactly(count) = counters.quantity else {
        return Err(GameStateError::InvalidMove("counter cost requires an exact quantity"));
    };
    let available = state
        .ink_drop_counter_count(ctx.controller)?
        .saturating_sub(reservations.ink_drop_counters);
    if available < count {
        return Err(GameStateError::InsufficientInkDropCounters { available, requested: count });
    }
    reservations.ink_drop_counters += count;
    let operations =
        vec![PaymentOperation::RemoveInkDropCounters { player: ctx.controller, count }];
    Ok(NodePlan { operations, declared_ink: 0, quoted_ink: 0 })
}

/// Plans the payment for `cost` without mutating state.
///
/// The planner quotes the cost with and without payment modifiers, selects a
/// `OneOf` branch where required, flattens nested `All` nodes, resolves
/// selections through `choices`, reserves resources so one payment cannot
/// satisfy two obligations, and orders ink obligations before dependent
/// selections (CR 6.7.3.1–6.7.3.3).
///
/// # Errors
///
/// Returns [`GameStateError`] when the cost cannot be planned: an
/// unavailable resource, an unsatisfiable selection, or a shape or
/// evaluation error from quoting.
pub fn plan_payment(
    state: &GameState,
    cost: &CostExpr,
    ctx: &PaymentContext,
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentPlan, GameStateError> {
    let (definition, source_instance) = match ctx.source_instance {
        Some(instance) => (Some(definition_of(state, instance)?), Some(instance)),
        None => (None, None),
    };
    let quoted_tree =
        state.quote_cost(cost, ctx.controller, ctx.source_object, source_instance, definition)?;
    let declared_tree = state.quote_declared_cost(cost, ctx.controller, ctx.source_object)?;

    let mut reservations = Reservations::default();
    let (branch, node) = match (&declared_tree, &quoted_tree) {
        (QuotedCost::OneOf(declared_branches), QuotedCost::OneOf(quoted_branches)) => {
            let (index, node) = plan_one_of(
                state,
                declared_branches,
                quoted_branches,
                ctx,
                choices,
                &mut reservations,
            )?;
            (Some(index), node)
        }
        _ => {
            (None, plan_node(state, &declared_tree, &quoted_tree, ctx, choices, &mut reservations)?)
        }
    };

    // Ink obligations apply before dependent selections (CR 6.7.3.1).
    let (mut ink_operations, other_operations): (Vec<_>, Vec<_>) =
        node.operations.into_iter().partition(|operation| {
            matches!(
                operation,
                PaymentOperation::ExertInk { .. } | PaymentOperation::RemoveInkDropCounters { .. }
            )
        });
    ink_operations.extend(other_operations);

    let (consumed_modifiers, modifier_adjustment) = consumable_modifiers(state, ctx)?;
    Ok(PaymentPlan {
        branch,
        declared_ink: node.declared_ink,
        quoted_ink: node.quoted_ink,
        modifier_adjustment,
        consumed_modifiers,
        operations: ink_operations,
        purpose: ctx.purpose,
        controller: ctx.controller,
    })
}

/// Validates one planned operation against the current candidate state.
fn validate_operation(
    state: &GameState,
    operation: &PaymentOperation,
    ctx: &PaymentContext,
) -> Result<(), GameStateError> {
    match operation {
        PaymentOperation::ExertInk { instance } => {
            let in_inkwell = state
                .instances
                .get(instance)
                .ok_or(GameStateError::UnknownCard(*instance))?
                .location
                .is_some_and(|location| location.zone == Zone::Inkwell);
            if !in_inkwell || state.exerted_ink.contains(instance) {
                return Err(GameStateError::InvalidMove("ink card is not ready in the inkwell"));
            }
        }
        PaymentOperation::RemoveInkDropCounters { player, count } => {
            let available = state.ink_drop_counter_count(*player)?;
            if available < *count {
                return Err(GameStateError::InsufficientInkDropCounters {
                    available,
                    requested: *count,
                });
            }
        }
        PaymentOperation::ExertObject { object } => {
            let current =
                state.objects.get(object).ok_or(GameStateError::UnknownObject(*object))?;
            if !current.ready {
                return Err(GameStateError::InvalidMove("object is not ready"));
            }
            if ctx.exert_eligibility == ExertEligibility::ReadyAndDry && current.drying {
                return Err(GameStateError::InvalidMove(
                    "character is drying and cannot exert for this payment",
                ));
            }
        }
        PaymentOperation::DiscardCard { instance, from }
        | PaymentOperation::BanishCard { instance, from }
        | PaymentOperation::MoveCard { instance, from, .. } => {
            let card =
                state.instances.get(instance).ok_or(GameStateError::UnknownCard(*instance))?;
            // The card must still be where the planner selected it from;
            // a card that moved between planning and committing would
            // otherwise be paid from its new location (CR 1.7.6).
            match card.location {
                Some(location) if location.zone == *from => {}
                Some(_) => {
                    return Err(GameStateError::InvalidMove("card is not in its planned zone"))
                }
                None => return Err(GameStateError::NotInZone(*instance)),
            }
        }
        PaymentOperation::LoseLore { player, .. } => {
            if !state.players.contains(*player) {
                return Err(GameStateError::UnknownPlayer(*player));
            }
        }
    }
    Ok(())
}

/// The zone transition for a card-moving payment operation.
fn move_transition(
    state: &GameState,
    operation: &PaymentOperation,
) -> Result<Option<ZoneTransition>, GameStateError> {
    match operation {
        PaymentOperation::DiscardCard { instance, .. }
        | PaymentOperation::BanishCard { instance, .. } => {
            let owner = card_owner(state, *instance)?;
            Ok(Some(ZoneTransition::MoveCard {
                instance_id: *instance,
                destination: Zone::Discard,
                destination_owner: owner,
                visibility: Visibility::FaceUp,
                controller: None,
            }))
        }
        PaymentOperation::MoveCard {
            instance,
            destination,
            zone_owner,
            visibility,
            controller,
            ..
        } => Ok(Some(ZoneTransition::MoveCard {
            instance_id: *instance,
            destination: *destination,
            destination_owner: *zone_owner,
            visibility: *visibility,
            controller: *controller,
        })),
        PaymentOperation::ExertInk { .. }
        | PaymentOperation::RemoveInkDropCounters { .. }
        | PaymentOperation::ExertObject { .. }
        | PaymentOperation::LoseLore { .. } => Ok(None),
    }
}

/// The owner of a card instance.
fn card_owner(state: &GameState, instance: CardInstanceId) -> Result<PlayerId, GameStateError> {
    Ok(state.instances.get(&instance).ok_or(GameStateError::UnknownCard(instance))?.owner)
}

/// The card instances the payment touches, expanding in-play stacks.
fn affected_card_instances(state: &GameState, plan: &PaymentPlan) -> Vec<CardInstanceId> {
    fn push(affected: &mut Vec<CardInstanceId>, instance: CardInstanceId) {
        if !affected.contains(&instance) {
            affected.push(instance);
        }
    }
    let mut affected: Vec<CardInstanceId> = Vec::new();
    for operation in &plan.operations {
        match operation {
            PaymentOperation::ExertInk { instance } => push(&mut affected, *instance),
            PaymentOperation::ExertObject { object } => {
                if let Some(top) =
                    state.objects.get(object).and_then(super::stack::Object::top_instance)
                {
                    push(&mut affected, top);
                }
            }
            // Moving a card in play moves its whole stack.
            PaymentOperation::DiscardCard { instance, .. }
            | PaymentOperation::BanishCard { instance, .. }
            | PaymentOperation::MoveCard { instance, .. } => {
                if let Some(object_id) = state.object_for_instance(*instance) {
                    if let Some(object) = state.objects.get(&object_id) {
                        for entry in object.stack.entries() {
                            push(&mut affected, entry.instance_id);
                        }
                        continue;
                    }
                }
                push(&mut affected, *instance);
            }
            PaymentOperation::RemoveInkDropCounters { .. } | PaymentOperation::LoseLore { .. } => {}
        }
    }
    affected
}

/// The players the payment touches, in application order.
fn affected_players(plan: &PaymentPlan) -> Vec<PlayerId> {
    let mut affected: Vec<PlayerId> = Vec::new();
    for operation in &plan.operations {
        let player = match operation {
            PaymentOperation::RemoveInkDropCounters { player, .. }
            | PaymentOperation::LoseLore { player, .. } => *player,
            _ => continue,
        };
        if !affected.contains(&player) {
            affected.push(player);
        }
    }
    affected
}

/// Applies a plan atomically and records the payment.
///
/// The state is cloned before any mutation; if any operation fails, the
/// candidate is dropped and `state` is exactly as it was, with no partial
/// exertion, discard, banish, move, counter removal, resource spend, or
/// event (CR 1.7.6, CR 1.7.7). Consumed payment modifiers are removed and
/// recorded only after the whole payment succeeds (CR 1.7.6.2, CR 4.3.6).
///
/// # Errors
///
/// Returns [`GameStateError`] when an operation no longer matches the state
/// it was planned against, or when identifiers are exhausted.
pub fn commit_payment(
    state: &mut GameState,
    plan: &PaymentPlan,
    ctx: &PaymentContext,
) -> Result<PaymentRecord, GameStateError> {
    let mut candidate = state.clone();
    let id = candidate.next_payment_id()?;

    // Affected cards are read before any mutation: after the moves applied,
    // a moved stack could no longer be expanded to its full card list. Only
    // the event emission itself must run after the mutations succeed.
    let affected = affected_card_instances(state, plan);

    // Card moves are validated against the pre-move state and applied as one
    // atomic batch; the remaining operations validate and apply sequentially
    // afterwards.
    let mut batch = ZoneTransitionBatch::new();
    for operation in &plan.operations {
        if let Some(transition) = move_transition(&candidate, operation)? {
            validate_operation(&candidate, operation, ctx)?;
            batch.push(transition);
        }
    }
    batch.apply(&mut candidate)?;
    apply_operations(&mut candidate, plan, ctx)?;

    for modifier_id in &plan.consumed_modifiers {
        candidate.payment_modifiers.remove(modifier_id);
    }

    let record = record_from_plan(&candidate, plan, ctx, id);
    let provenance = PaymentProvenance {
        id,
        purpose: record.purpose,
        used_ink_cards: !record.paid_ink_cards.is_empty(),
        used_ink_drop_counters: record.removed_ink_drop_counters > 0,
    };
    candidate.record_event(
        EventKind::PaymentApplied,
        ctx.source_object,
        ctx.cause,
        plan.controller,
        affected,
        affected_players(plan),
        None,
        None,
        None,
        None,
        Some(provenance),
    )?;

    candidate.payment_history.push(record.clone());
    *state = candidate;
    Ok(record)
}

/// Applies the plan's non-move operations to `candidate`.
///
/// Moves were already validated against the pre-move state and applied by
/// the batch; each remaining operation is validated against the state left
/// by the previous one, so sequential operations on the same resource fail
/// loudly instead of overdrawing it.
fn apply_operations(
    candidate: &mut GameState,
    plan: &PaymentPlan,
    ctx: &PaymentContext,
) -> Result<(), GameStateError> {
    for operation in &plan.operations {
        match operation {
            PaymentOperation::DiscardCard { .. }
            | PaymentOperation::BanishCard { .. }
            | PaymentOperation::MoveCard { .. } => {}
            PaymentOperation::ExertInk { instance } => {
                validate_operation(candidate, operation, ctx)?;
                candidate.set_ink_ready_in_place(*instance, false)?;
            }
            PaymentOperation::RemoveInkDropCounters { player, count } => {
                validate_operation(candidate, operation, ctx)?;
                candidate.remove_ink_drop_counters_in_place(*player, *count)?;
            }
            PaymentOperation::ExertObject { object } => {
                validate_operation(candidate, operation, ctx)?;
                candidate.set_object_ready_in_place(*object, false)?;
            }
            PaymentOperation::LoseLore { player, amount } => {
                validate_operation(candidate, operation, ctx)?;
                candidate.remove_lore_in_place(*player, *amount)?;
            }
        }
    }
    Ok(())
}

/// Builds the payment record for a committed plan.
fn record_from_plan(
    candidate: &GameState,
    plan: &PaymentPlan,
    ctx: &PaymentContext,
    id: PaymentId,
) -> PaymentRecord {
    let paid_ink_cards: Vec<CardInstanceId> = plan
        .operations
        .iter()
        .filter_map(|operation| match operation {
            PaymentOperation::ExertInk { instance } => Some(*instance),
            _ => None,
        })
        .collect();
    let removed_ink_drop_counters = plan
        .operations
        .iter()
        .filter_map(|operation| match operation {
            PaymentOperation::RemoveInkDropCounters { count, .. } => Some(*count),
            _ => None,
        })
        .sum();
    let exerted_objects: Vec<ObjectInstanceId> = plan
        .operations
        .iter()
        .filter_map(|operation| match operation {
            PaymentOperation::ExertObject { object } => Some(*object),
            _ => None,
        })
        .collect();
    let selected_cards: Vec<CardInstanceId> = plan
        .operations
        .iter()
        .filter_map(|operation| match operation {
            PaymentOperation::DiscardCard { instance, .. }
            | PaymentOperation::BanishCard { instance, .. }
            | PaymentOperation::MoveCard { instance, .. } => Some(*instance),
            _ => None,
        })
        .collect();
    let lore_lost: Vec<(PlayerId, u32)> = plan
        .operations
        .iter()
        .filter_map(|operation| match operation {
            PaymentOperation::LoseLore { player, amount } => Some((*player, *amount)),
            _ => None,
        })
        .collect();
    PaymentRecord {
        id,
        purpose: plan.purpose,
        controller: plan.controller,
        source_instance: ctx.source_instance,
        source_object: ctx.source_object,
        branch: plan.branch,
        declared_ink: plan.declared_ink,
        quoted_ink: plan.quoted_ink,
        modifier_adjustment: plan.modifier_adjustment,
        consumed_modifiers: plan.consumed_modifiers.clone(),
        operations: plan.operations.clone(),
        paid_ink_cards,
        removed_ink_drop_counters,
        exerted_objects,
        selected_cards,
        lore_lost,
        turn: candidate.turn.number,
    }
}

/// Plans and commits a payment in one step.
///
/// # Errors
///
/// Returns [`GameStateError`] when planning or committing fails; a failed
/// payment leaves the state unchanged.
pub fn pay_cost(
    state: &mut GameState,
    cost: &CostExpr,
    ctx: &PaymentContext,
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentRecord, GameStateError> {
    let plan = plan_payment(state, cost, ctx, choices)?;
    commit_payment(state, &plan, ctx)
}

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

/// Resolves a `PayThen` payment through the continuation seam.
///
/// This is the seam effect resolution builds on: it commits the cost or
/// reports why it could not, and never runs the dependent effect itself.
///
/// # Errors
///
/// Returns [`GameStateError`] only for engine errors, not for unpayable
/// costs.
pub fn resolve_pay_then(
    state: &mut GameState,
    cost: &CostExpr,
    ctx: &PaymentContext,
    gate: PayGate,
    choices: &mut dyn PaymentChoices,
) -> Result<PayThenOutcome, GameStateError> {
    match pay_cost(state, cost, ctx, choices) {
        Ok(record) => Ok(PayThenOutcome::Paid(Box::new(record))),
        Err(err) if is_plan_failure(&err) => Ok(match gate {
            PayGate::Mandatory => PayThenOutcome::Failed,
            PayGate::Optional => PayThenOutcome::Declined,
        }),
        Err(err) => Err(err),
    }
}

/// Pays `cost`, then runs `dependent` only on success.
///
/// The dependent effect receives the completed [`PaymentRecord`] so it can
/// resolve cost-produced references such as singers or revealed names. A
/// failed payment leaves the state unchanged and returns `Ok(None)` without
/// running the dependent effect.
///
/// # Errors
///
/// Returns [`GameStateError`] from engine errors, or from `dependent` after
/// a successful payment.
pub fn pay_then<T>(
    state: &mut GameState,
    cost: &CostExpr,
    ctx: &PaymentContext,
    gate: PayGate,
    choices: &mut dyn PaymentChoices,
    dependent: impl FnOnce(&mut GameState, &PaymentRecord) -> Result<T, GameStateError>,
) -> Result<Option<T>, GameStateError> {
    match resolve_pay_then(state, cost, ctx, gate, choices)? {
        PayThenOutcome::Paid(record) => dependent(state, &record).map(Some),
        PayThenOutcome::Failed | PayThenOutcome::Declined => Ok(None),
    }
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

/// The normal play option's declared cost: the card's own ink cost.
fn normal_play_cost(definition: &CardDefinition) -> CostExpr {
    CostExpr::Ink(ValueExpr::Fixed(i32::from(definition.cost)))
}

/// Resolves every way `instance` can currently be played.
///
/// Normal play comes first, then each configured [`PlayOption`](crate::expression::cost::PlayOption)
/// in declaration order. A player chooses exactly one option and ignores the
/// others (CR 4.3.2.2).
///
/// # Errors
///
/// Returns [`GameStateError`] when the instance or its definition is
/// unknown, or when an option's cost cannot be quoted.
pub fn play_options(
    state: &GameState,
    controller: PlayerId,
    instance: CardInstanceId,
) -> Result<Vec<ResolvedPlayOption>, GameStateError> {
    let definition = definition_of(state, instance)?;
    let object = state.object_for_instance(instance);
    let mut options = vec![ResolvedPlayOption {
        index: 0,
        kind: PlayOptionKind::Normal,
        declared: normal_play_cost(definition),
        quoted: state.quote_cost(
            &normal_play_cost(definition),
            controller,
            object,
            Some(instance),
            Some(definition),
        )?,
    }];
    for (position, option) in definition.play_options.iter().enumerate() {
        options.push(ResolvedPlayOption {
            index: position + 1,
            kind: option.kind.clone(),
            declared: option.cost.clone(),
            quoted: state.quote_cost(
                &option.cost,
                controller,
                object,
                Some(instance),
                Some(definition),
            )?,
        });
    }
    Ok(options)
}

/// Selects exactly one play option.
///
/// `requested` wins when present; otherwise the choice source decides, with
/// normal play as the deterministic fallback. Only the selected option is
/// planned and applied.
///
/// # Errors
///
/// Returns [`GameStateError`] when the options cannot be resolved or the
/// requested index is out of range.
pub fn choose_play_option(
    state: &GameState,
    controller: PlayerId,
    instance: CardInstanceId,
    requested: Option<usize>,
    choices: &mut dyn PaymentChoices,
) -> Result<ResolvedPlayOption, GameStateError> {
    let options = play_options(state, controller, instance)?;
    let index = match requested {
        Some(index) => index,
        None => choices.choose_branch(options.len()).unwrap_or(0),
    };
    options
        .into_iter()
        .nth(index)
        .ok_or(GameStateError::InvalidMove("play option index out of range"))
}

/// The payment purpose for playing `definition` through `kind`.
fn play_purpose(definition: &CardDefinition, kind: &PlayOptionKind) -> PaymentPurpose {
    match kind {
        PlayOptionKind::Normal => match definition.kind {
            CardKind::Action { .. } => PaymentPurpose::PlayAction,
            _ => PaymentPurpose::PlayCard,
        },
        PlayOptionKind::Shift { .. } | PlayOptionKind::Sing | PlayOptionKind::Free => {
            PaymentPurpose::AlternateCost
        }
    }
}

/// Plans the payment for playing `instance` through `option`.
///
/// The option's declared cost — never a rewritten one — is planned through
/// the shared algebra; free play plans as [`CostExpr::None`] while still
/// consuming applicable payment modifiers (CR 1.5.5.3, CR 4.3.6).
///
/// # Errors
///
/// Returns [`GameStateError`] when the option cannot be planned.
pub fn plan_card_play(
    state: &GameState,
    controller: PlayerId,
    instance: CardInstanceId,
    option: &ResolvedPlayOption,
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentPlan, GameStateError> {
    let definition = definition_of(state, instance)?;
    let purpose = play_purpose(definition, &option.kind);
    let ctx = PaymentContext::play(purpose, controller, instance, EventCause::Command);
    plan_payment(state, &option.declared, &ctx, choices)
}

/// The effective cost a character counts as while singing.
///
/// Singer N means the character counts as cost N only while singing
/// (CR 8.11.1); "counts as +N to sing songs" effects are not modeled yet.
#[must_use]
pub fn effective_singing_cost(definition: &CardDefinition) -> u32 {
    let mut cost = u32::from(definition.cost);
    for keyword in &definition.keywords {
        if let Keyword::Singer(value) = keyword {
            cost = *value;
        }
    }
    cost
}

/// The effective singing cost of an in-play object: its printed Singer
/// value when configured (CR 8.1.2: the printed keyword outlasts any
/// grant), otherwise an active granted Singer value, otherwise the printed
/// ink cost.
///
/// # Errors
///
/// Returns [`GameStateError`] when a grant duration cannot be evaluated.
pub fn effective_singing_cost_of(
    state: &GameState,
    object: ObjectInstanceId,
) -> Result<u32, GameStateError> {
    if let Some(definition) = state.definition_of_object(object) {
        if definition.keywords.iter().any(|keyword| matches!(keyword, Keyword::Singer(_))) {
            return Ok(effective_singing_cost(definition));
        }
    }
    for grant in state.active_keyword_grants(object)? {
        if let Keyword::Singer(value) = &grant.keyword {
            return Ok(*value);
        }
    }
    state.definition_of_object(object).map_or(Ok(0), |definition| Ok(u32::from(definition.cost)))
}

/// The characters of `controller` that can sing a song of `song_cost`:
/// ready, dry, and counting as a high enough cost (CR 5.4.4.2, CR 3.2.2.1).
///
/// # Errors
///
/// Returns [`GameStateError::UnknownPlayer`] when `controller` is unknown.
pub fn singing_candidates(
    state: &GameState,
    controller: PlayerId,
    song_cost: u32,
) -> Result<Vec<ObjectInstanceId>, GameStateError> {
    if !state.players.contains(controller) {
        return Err(GameStateError::UnknownPlayer(controller));
    }
    let mut candidates = Vec::new();
    for (&object_id, object) in &state.objects {
        if object.controller != controller || !object.is_in_play() || !object.ready || object.drying
        {
            continue;
        }
        let Some(top) = object.stack.top() else { continue };
        if !state.kind_matches(&top.definition_id, KindFilter::Character) {
            continue;
        }
        // CR 1.2.2: a prevention static denying exert-to-sing supersedes
        // the singing capability, however high the character counts.
        if state.prevention_applies(object_id, crate::expression::ability::Permission::SingSongs)? {
            continue;
        }
        if effective_singing_cost_of(state, object_id)? < song_cost {
            continue;
        }
        candidates.push(object_id);
    }
    Ok(candidates)
}

/// Plans singing `song_instance` by exerting one eligible character.
///
/// The singer is selected through the [`PaymentChoices`] seam from
/// [`singing_candidates`] and exerted as the song's alternate cost
/// (CR 5.4.4.2). The completed record exposes the singer through
/// [`PaymentRecord::exerted_objects`] so later effects can refer to it.
///
/// # Errors
///
/// Returns [`GameStateError`] when no eligible singer exists, the choice is
/// invalid, or committing fails.
pub fn plan_singing(
    state: &GameState,
    controller: PlayerId,
    song_instance: CardInstanceId,
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentPlan, GameStateError> {
    let song_definition = definition_of(state, song_instance)?;
    let song_cost = u32::from(song_definition.cost);
    let candidates = singing_candidates(state, controller, song_cost)?;
    if candidates.is_empty() {
        return Err(GameStateError::InvalidMove("no character can sing this song"));
    }
    let candidate_instances: Vec<CardInstanceId> = candidates
        .iter()
        .filter_map(|object_id| {
            state.objects.get(object_id).and_then(super::stack::Object::top_instance)
        })
        .collect();
    let selection = CardSelection {
        query: CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: KindFilter::Character,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
        },
        quantity: Quantity::Exactly(1),
        chooser: Chooser::default(),
        visibility: crate::expression::values::SelectionVisibility::Public,
        distinct_by: crate::expression::values::Distinctness::CardInstance,
    };
    let picked = choices.choose_cards(&selection, &candidate_instances);
    if picked.len() != 1 || !candidate_instances.contains(&picked[0]) {
        return Err(GameStateError::InvalidMove("singing requires exactly one eligible singer"));
    }
    let object =
        state.object_for_instance(picked[0]).ok_or(GameStateError::UnknownCard(picked[0]))?;

    let ctx = PaymentContext::play(
        PaymentPurpose::AlternateCost,
        controller,
        song_instance,
        EventCause::Command,
    );
    let (consumed_modifiers, modifier_adjustment) = consumable_modifiers(state, &ctx)?;
    Ok(PaymentPlan {
        branch: None,
        declared_ink: 0,
        quoted_ink: 0,
        modifier_adjustment,
        consumed_modifiers,
        operations: vec![PaymentOperation::ExertObject { object }],
        purpose: PaymentPurpose::AlternateCost,
        controller,
    })
}

/// Plays the planned singing payment.
///
/// # Errors
///
/// Returns [`GameStateError`] when planning or committing fails.
pub fn sing_song(
    state: &mut GameState,
    controller: PlayerId,
    song_instance: CardInstanceId,
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentRecord, GameStateError> {
    let plan = plan_singing(state, controller, song_instance, choices)?;
    let ctx = PaymentContext::play(
        PaymentPurpose::AlternateCost,
        controller,
        song_instance,
        EventCause::Command,
    );
    commit_payment(state, &plan, &ctx)
}

/// The Shift keyword configured on `definition`, if any.
#[must_use]
pub fn shift_keyword_of(
    definition: &CardDefinition,
) -> Option<(&CostExpr, &crate::expression::cost::ShiftTargetRequirement)> {
    definition.keywords.iter().find_map(|keyword| match keyword {
        Keyword::Shift { cost, target_requirement } => Some((cost.as_ref(), target_requirement)),
        _ => None,
    })
}

/// The characters of `controller` a Shift play may target.
///
/// The target must be the controller's character in play and satisfy the
/// keyword's requirement; Set 1 uses same-name targets (CR 8.10.2).
///
/// # Errors
///
/// Returns [`GameStateError`] when the shifting card or its definition is
/// unknown.
pub fn shift_targets(
    state: &GameState,
    controller: PlayerId,
    shifting_instance: CardInstanceId,
) -> Result<Vec<ObjectInstanceId>, GameStateError> {
    let definition = definition_of(state, shifting_instance)?;
    let Some((_, requirement)) = shift_keyword_of(definition) else {
        return Err(GameStateError::InvalidMove("card has no Shift keyword"));
    };
    let mut targets = Vec::new();
    for (&object_id, object) in &state.objects {
        if object.controller != controller || !object.is_in_play() {
            continue;
        }
        let Some(top) = object.stack.top() else { continue };
        if !state.kind_matches(&top.definition_id, KindFilter::Character) {
            continue;
        }
        let Some(target_definition) = state.definition(&top.definition_id) else { continue };
        let satisfies = match requirement {
            crate::expression::cost::ShiftTargetRequirement::SameName => {
                target_definition.name.name == definition.name.name
            }
            crate::expression::cost::ShiftTargetRequirement::Classification(classification) => {
                target_definition
                    .classifications
                    .iter()
                    .any(|candidate| candidate == classification)
            }
            crate::expression::cost::ShiftTargetRequirement::Any => true,
        };
        if satisfies {
            targets.push(object_id);
        }
    }
    Ok(targets)
}

/// Plans a Shift play of `instance` onto `target`.
///
/// Shift is a complete option: its cost — which need not be ink — is planned
/// through the shared algebra, and the target must satisfy the keyword's
/// requirement before any cost is paid (CR 8.10.2, CR 8.10.3).
///
/// # Errors
///
/// Returns [`GameStateError`] when the card has no Shift keyword, the target
/// does not satisfy the requirement, or the cost cannot be planned.
pub fn plan_shift(
    state: &GameState,
    controller: PlayerId,
    instance: CardInstanceId,
    target: ObjectInstanceId,
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentPlan, GameStateError> {
    let targets = shift_targets(state, controller, instance)?;
    if !targets.contains(&target) {
        return Err(GameStateError::InvalidMove(
            "shift target does not satisfy the keyword's requirement",
        ));
    }
    let definition = definition_of(state, instance)?;
    let Some((cost, _)) = shift_keyword_of(definition) else {
        return Err(GameStateError::InvalidMove("card has no Shift keyword"));
    };
    let ctx = PaymentContext::play(
        PaymentPurpose::AlternateCost,
        controller,
        instance,
        EventCause::Command,
    );
    plan_payment(state, cost, &ctx, choices)
}

/// Pays a Shift play of `instance` onto `target`.
///
/// # Errors
///
/// Returns [`GameStateError`] when planning or committing fails.
pub fn pay_shift(
    state: &mut GameState,
    controller: PlayerId,
    instance: CardInstanceId,
    target: ObjectInstanceId,
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentRecord, GameStateError> {
    let plan = plan_shift(state, controller, instance, target, choices)?;
    let ctx = PaymentContext::play(
        PaymentPurpose::AlternateCost,
        controller,
        instance,
        EventCause::Command,
    );
    commit_payment(state, &plan, &ctx)
}

/// Strips every obligation except exertion from an activated ability's cost.
///
/// Free ability use ignores all costs except the exert symbol
/// (CR 1.5.5.4, CR 6.1.7.1).
#[must_use]
pub fn free_ability_cost(cost: &CostExpr) -> CostExpr {
    match cost {
        CostExpr::Exert(_) | CostExpr::ExertSource => cost.clone(),
        CostExpr::All(children) => {
            let exerted: Vec<CostExpr> = children
                .iter()
                .filter(|child| matches!(child, CostExpr::Exert(_) | CostExpr::ExertSource))
                .cloned()
                .collect();
            match exerted.len() {
                0 => CostExpr::None,
                1 => exerted.into_iter().next().unwrap_or(CostExpr::None),
                _ => CostExpr::All(exerted),
            }
        }
        _ => CostExpr::None,
    }
}

/// Plans the combined payment for a turn action: its main cost, if any,
/// plus every additional cost attached to it.
///
/// Additional costs are collected generically and planned through the same
/// algebra as every other cost; there are no card-specific checks
/// (CR 4.5.1.2, CR 4.6.4.3). Resources planned here cannot be paid with
/// resources obligated elsewhere because the combined cost is one plan.
///
/// # Errors
///
/// Returns [`GameStateError`] when the combined cost cannot be planned.
pub fn plan_turn_action_payment(
    state: &GameState,
    ctx: &PaymentContext,
    main: Option<&CostExpr>,
    additional: &[CostExpr],
    choices: &mut dyn PaymentChoices,
) -> Result<PaymentPlan, GameStateError> {
    let mut parts: Vec<CostExpr> = Vec::new();
    if let Some(main) = main {
        parts.push(main.clone());
    }
    parts.extend(additional.iter().cloned());
    let combined = match parts.len() {
        0 => CostExpr::None,
        1 => parts.into_iter().next().unwrap_or(CostExpr::None),
        _ => CostExpr::All(parts),
    };
    plan_payment(state, &combined, ctx, choices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::cost::{CounterId, CounterSelection, ShiftTargetRequirement};
    use crate::expression::keyword::Keyword;
    use crate::expression::values::{Distinctness, SelectionVisibility};
    use crate::schema::{CardDefinitionId, CardKind, CardName, Classification, Ink, InkSet};
    use crate::state::player::Player;

    type TestResult = Result<(), GameStateError>;

    fn character(id: &str, cost: u8) -> CardDefinition {
        character_with(id, cost, Vec::new())
    }

    fn character_with(id: &str, cost: u8, keywords: Vec<Keyword>) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "Test Bear".to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 3,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords,
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn named_character(id: &str, name: &str, cost: u8) -> CardDefinition {
        let mut definition = character(id, cost);
        definition.name = CardName { name: name.to_string(), also_named: vec![] };
        definition
    }

    fn song(id: &str, cost: u8) -> CardDefinition {
        let mut definition = character(id, cost);
        definition.kind = CardKind::Action { song: true };
        definition
    }

    #[allow(dead_code)]
    fn action_card(id: &str, cost: u8) -> CardDefinition {
        let mut definition = character(id, cost);
        definition.kind = CardKind::Action { song: false };
        definition
    }

    fn two_players() -> GameState {
        GameState::new(7, &[Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))])
            .expect("valid state")
    }

    fn load(state: &mut GameState, definition: CardDefinition) {
        state.add_definition(definition);
    }

    fn inkwell_card(state: &mut GameState, definition_id: CardDefinitionId) -> CardInstanceId {
        let card = state.create_instance(definition_id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("ink");
        card
    }

    fn hand_card(state: &mut GameState, definition_id: CardDefinitionId) -> CardInstanceId {
        let card = state.create_instance(definition_id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        card
    }

    fn in_play(
        state: &mut GameState,
        definition_id: CardDefinitionId,
    ) -> (CardInstanceId, ObjectInstanceId) {
        let card = state.create_instance(definition_id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(card).expect("object");
        (card, object)
    }

    fn ink(amount: u32) -> CostExpr {
        CostExpr::Ink(ValueExpr::Fixed(i32::try_from(amount).expect("fits")))
    }

    fn query(zone: Zone, kind: KindFilter) -> CardQuery {
        CardQuery {
            keyword: None,
            zone,
            owner: PlayerRef::You,
            card_type: kind,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
        }
    }

    fn selection(zone: Zone, kind: KindFilter, quantity: Quantity) -> CardSelection {
        CardSelection {
            query: query(zone, kind),
            quantity,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }
    }

    fn exert_cost(count: u32) -> CostExpr {
        CostExpr::Exert(Box::new(selection(
            Zone::Play,
            KindFilter::Character,
            Quantity::Exactly(count),
        )))
    }

    fn discard_cost(count: u32) -> CostExpr {
        CostExpr::Discard(Box::new(selection(
            Zone::Hand,
            KindFilter::Any,
            Quantity::Exactly(count),
        )))
    }

    fn banish_cost(count: u32) -> CostExpr {
        CostExpr::Banish(Box::new(selection(
            Zone::Play,
            KindFilter::Character,
            Quantity::Exactly(count),
        )))
    }

    fn play_ctx(purpose: PaymentPurpose, instance: CardInstanceId) -> PaymentContext {
        PaymentContext::play(purpose, PlayerId::new(1), instance, EventCause::Command)
    }

    fn ink_drop_cost(count: u32) -> CostExpr {
        CostExpr::RemoveCounters(CounterSelection {
            counter: CounterId::new("ink_drop").expect("valid"),
            quantity: Quantity::Exactly(count),
        })
    }

    fn lore_cost(amount: u32) -> CostExpr {
        CostExpr::LoseLore {
            player: Chooser::Controller,
            amount: ValueExpr::Fixed(i32::try_from(amount).expect("fits")),
        }
    }

    struct FixedBranch(usize);

    impl PaymentChoices for FixedBranch {
        fn choose_branch(&mut self, _branches: usize) -> Option<usize> {
            Some(self.0)
        }
    }

    struct SplitChoices(u32);

    impl PaymentChoices for SplitChoices {
        #[allow(dead_code)]
        fn choose_ink_payment(
            &mut self,
            _ready_cards: &[CardInstanceId],
            _available_counters: u32,
            needed: u32,
        ) -> InkPayment {
            InkPayment { cards: Vec::new(), counters: self.0.min(needed) }
        }
    }

    struct PickedInk(Vec<CardInstanceId>);

    impl PaymentChoices for PickedInk {
        fn choose_ink_payment(
            &mut self,
            _ready_cards: &[CardInstanceId],
            _available_counters: u32,
            _needed: u32,
        ) -> InkPayment {
            InkPayment { cards: std::mem::take(&mut self.0), counters: 0 }
        }
    }

    #[test]
    fn single_ink_cost_plans_from_ready_ink_cards() -> TestResult {
        // Ink is paid by exerting ready ink cards (CR 4.3.2.4).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _third = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink(2), &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards, vec![first, second]);
        assert_eq!(record.declared_ink, 2);
        assert_eq!(record.quoted_ink, 2);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn ink_cost_paid_by_removing_ink_drop_counters() -> TestResult {
        // Ink drop counters are a distinct payment resource (CR 1.13.1.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        state.add_ink_drop_counters(PlayerId::new(1), 3)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink(2), &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.removed_ink_drop_counters, 2);
        assert!(record.used_kind(PaymentKind::InkDrop));
        assert!(!record.used_kind(PaymentKind::Ink));
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn ink_combination_exerts_cards_and_removes_counters() -> TestResult {
        // Ink can be paid by a combination of both resources (CR 4.3.2.4).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_ink_drop_counters(PlayerId::new(1), 3)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink(3), &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards.len(), 1);
        assert_eq!(record.removed_ink_drop_counters, 2);
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1))?, 1);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn exerted_ink_stays_in_the_inkwell_until_readied() -> TestResult {
        // Exerted ink stays in the inkwell until the Ready step (CR 7.5.2,
        // CR 3.2.1.1).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        pay_cost(&mut state, &ink(1), &ctx, &mut DeterministicChoices)?;

        let in_inkwell = state
            .instances
            .get(&card)
            .expect("instance")
            .location
            .is_some_and(|location| location.zone == Zone::Inkwell);
        assert!(in_inkwell);
        assert!(state.exerted_ink.contains(&card));
        assert_eq!(state.available_ink(PlayerId::new(1))?, 0);
        state.ready_ink(card)?;
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn ink_plus_exert_plans_both_obligations() -> TestResult {
        // All obligations are paid in full (CR 4.3.2.4, docs All example).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![ink(1), exert_cost(1)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards.len(), 1);
        assert_eq!(record.exerted_objects, vec![object]);
        assert!(!state.objects.get(&object).expect("object").ready);
        Ok(())
    }

    #[test]
    fn ink_plus_discard_plans_both_obligations() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![ink(1), discard_cost(1)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.selected_cards, vec![card]);
        let discarded = state
            .zones
            .cards_in_zone(Zone::Discard, PlayerId::new(1))
            .expect("discard")
            .contains(&card);
        assert!(discarded);
        Ok(())
    }

    #[test]
    fn ink_plus_banish_and_multiple_banishes_plan_distinct_cards() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (first, _) = in_play(&mut state, "test-bear".parse().expect("id"));
        let (second, _) = in_play(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![ink(1), banish_cost(2)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.selected_cards.len(), 2);
        assert_ne!(record.selected_cards[0], record.selected_cards[1]);
        for banished in [first, second] {
            assert!(state
                .zones
                .cards_in_zone(Zone::Discard, PlayerId::new(1))
                .expect("discard")
                .contains(&banished));
        }
        Ok(())
    }

    #[test]
    fn move_cards_cost_moves_cards_to_the_destination() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::MoveCards {
            cards: Box::new(selection(Zone::Hand, KindFilter::Any, Quantity::Exactly(1))),
            destination: Zone::Deck,
            placement: Placement::Top,
        };
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.selected_cards, vec![card]);
        assert!(state
            .zones
            .cards_in_zone(Zone::Deck, PlayerId::new(1))
            .expect("deck")
            .contains(&card));
        Ok(())
    }

    #[test]
    fn counter_costs_remove_ink_drops_and_fail_loudly_on_other_kinds() -> TestResult {
        // Exactly two counter kinds exist; only ink drops can be removed by
        // a cost (CR 1.13.1, CR 1.13.1.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        state.add_ink_drop_counters(PlayerId::new(1), 2)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink_drop_cost(2), &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.removed_ink_drop_counters, 2);

        let damage = CostExpr::RemoveCounters(CounterSelection {
            counter: CounterId::new("damage").expect("valid"),
            quantity: Quantity::Exactly(1),
        });
        assert!(matches!(
            plan_payment(&state, &damage, &ctx, &mut DeterministicChoices),
            Err(GameStateError::UnsupportedValue(_))
        ));
        Ok(())
    }

    #[test]
    fn lore_loss_obligations_lose_lore_with_a_zero_floor() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        state.gain_lore(PlayerId::new(1), 5)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &lore_cost(2), &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.lore_lost, vec![(PlayerId::new(1), 2)]);
        assert_eq!(state.lore_of(PlayerId::new(1))?, 3);

        pay_cost(&mut state, &lore_cost(9), &ctx, &mut DeterministicChoices)?;
        assert_eq!(state.lore_of(PlayerId::new(1))?, 0);
        Ok(())
    }

    #[test]
    fn nested_all_flattens_into_one_plan() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![CostExpr::All(vec![ink(1), ink(1)]), CostExpr::None]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards.len(), 2);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 0);
        Ok(())
    }

    #[test]
    fn one_of_selects_exactly_one_complete_branch() -> TestResult {
        // A player chooses one option and ignores the others (CR 4.3.2.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let hand = hand_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::OneOf(vec![ink(3), CostExpr::All(vec![ink(1), discard_cost(1)])]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // Branch 0 is unpayable (needs 3 ink), so the planner falls through
        // to branch 1.
        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.branch, Some(1));
        assert_eq!(record.paid_ink_cards, vec![first]);
        assert!(state
            .zones
            .cards_in_zone(Zone::Discard, PlayerId::new(1))
            .expect("discard")
            .contains(&hand));

        // An explicit branch choice is honored when it can be paid.
        let _third = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _fourth = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _fifth = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let plan = plan_payment(&state, &cost, &ctx, &mut FixedBranch(0))?;
        assert_eq!(plan.branch, Some(0));
        Ok(())
    }

    #[test]
    fn no_payable_branch_fails_without_side_effects() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _only = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::OneOf(vec![ink(5), ink(6)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let before = state.clone();

        assert!(matches!(
            pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove("no payable branch"))
        ));
        assert_eq!(state, before);
    }

    #[test]
    fn commit_rechecks_the_zone_cards_were_planned_from() -> TestResult {
        // A card that moves between planning and committing is not paid from
        // its new location; the whole payment is undone (CR 1.7.6).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &discard_cost(1), &ctx, &mut DeterministicChoices)?;
        // The planned hand card was moved to play before committing.
        state.move_card(
            card,
            Zone::Play,
            PlayerId::new(1),
            Visibility::FaceUp,
            Some(PlayerId::new(1)),
        )?;
        let before = state.clone();

        assert!(matches!(
            commit_payment(&mut state, &plan, &ctx),
            Err(GameStateError::InvalidMove("card is not in its planned zone"))
        ));
        assert_eq!(state, before);
        Ok(())
    }

    #[test]
    fn affected_cards_record_the_whole_stack_moved_by_the_payment() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (bottom, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        // A second card is shifted on top, so the object is a two-card stack.
        let shifter = hand_card(&mut state, "test-bear".parse().expect("id"));
        state.shift_card_onto_object(object, shifter, Visibility::FaceUp, PlayerId::new(1))?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &banish_cost(1), &ctx, &mut DeterministicChoices)?;

        let event = state.event_log.last().expect("event");
        assert!(event.affected_cards.contains(&bottom));
        assert!(event.affected_cards.contains(&shifter));
        assert_eq!(record.selected_cards, vec![shifter]);
        Ok(())
    }

    #[test]
    fn one_payment_cannot_satisfy_two_obligations() {
        // Each payment applies to only one cost (CR 1.5.3).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let _only_ink = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        // Two exert leaves with different queries but one candidate.
        let double_exert = CostExpr::All(vec![exert_cost(1), exert_cost(1)]);
        assert!(plan_payment(&state, &double_exert, &ctx, &mut DeterministicChoices).is_err());

        // Two ink leaves cannot share one ink card.
        let double_ink = CostExpr::All(vec![ink(1), ink(1)]);
        assert!(plan_payment(&state, &double_ink, &ctx, &mut DeterministicChoices).is_err());
    }

    #[test]
    fn payment_order_does_not_change_outcome() -> TestResult {
        // Costs can be paid in any order (CR 4.3.2.4).
        let build = |order: bool| -> Result<GameState, GameStateError> {
            let mut state = two_players();
            load(&mut state, character("test-bear", 3));
            let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
            let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
            let cost = if order {
                CostExpr::All(vec![ink(1), exert_cost(1)])
            } else {
                CostExpr::All(vec![exert_cost(1), ink(1)])
            };
            let ctx = PaymentContext::for_effect(
                PaymentPurpose::EffectCost,
                PlayerId::new(1),
                Some(object),
                EventCause::Ability,
            );
            pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;
            Ok(state)
        };

        let ink_first = build(true)?;
        let exert_first = build(false)?;
        assert_eq!(ink_first, exert_first);
        Ok(())
    }

    #[test]
    fn failed_payment_rolls_back_with_no_partial_state_or_events() -> TestResult {
        // An illegal action is undone with all payments undone (CR 1.7.6).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &ink(2), &ctx, &mut DeterministicChoices)?;
        // The state changed between planning and committing: one planned ink
        // card is no longer ready.
        state.exert_ink(second)?;
        let before = state.clone();
        assert!(matches!(
            commit_payment(&mut state, &plan, &ctx),
            Err(GameStateError::InvalidMove("ink card is not ready in the inkwell"))
        ));

        assert_eq!(state, before);
        assert_eq!(state.event_log, []);
        assert_eq!(state.payment_history, []);
        assert!(state.exerted_ink.contains(&second) && !state.exerted_ink.contains(&first));
        Ok(())
    }

    #[test]
    fn failed_payment_un_exerts_tentatively_spent_ink() -> TestResult {
        // A failed ink payment readies the ink it exerted (CR 1.7.7).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &ink(2), &ctx, &mut DeterministicChoices)?;
        state.exert_ink(second)?;

        assert!(commit_payment(&mut state, &plan, &ctx).is_err());
        assert!(!state.exerted_ink.contains(&first));
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn pay_then_skips_the_dependent_effect_when_the_payment_fails() -> TestResult {
        // If part [A] cannot be performed, the effect cannot continue
        // (CR 6.1.5.1).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _only = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let before = state.clone();

        let ran = pay_then(
            &mut state,
            &ink(3),
            &ctx,
            PayGate::Mandatory,
            &mut DeterministicChoices,
            |state, _record| {
                state.gain_lore(PlayerId::new(1), 1)?;
                Ok(())
            },
        )?;

        assert!(ran.is_none());
        assert_eq!(state, before);
        Ok(())
    }

    #[test]
    fn pay_then_runs_the_dependent_effect_with_the_record_on_success() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let mut bound_ink: Vec<CardInstanceId> = Vec::new();
        let ran = pay_then(
            &mut state,
            &ink(1),
            &ctx,
            PayGate::Mandatory,
            &mut DeterministicChoices,
            |_state, record| {
                bound_ink = record.paid_ink_cards.clone();
                Ok(())
            },
        )?;

        assert!(ran.is_some());
        assert_eq!(bound_ink.len(), 1);
        assert_eq!(state.payment_history.len(), 1);
        Ok(())
    }

    #[test]
    fn optional_pay_then_failure_behaves_like_declining() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let before = state.clone();

        let outcome = resolve_pay_then(
            &mut state,
            &ink(1),
            &ctx,
            PayGate::Optional,
            &mut DeterministicChoices,
        )?;
        assert_eq!(outcome, PayThenOutcome::Declined);
        assert_eq!(state, before);
        Ok(())
    }

    #[test]
    fn requirement_ink_is_paid_before_dependent_selections() -> TestResult {
        // Requirement ink is paid before the dependent selection is checked
        // (CR 6.7.3.1-6.7.3.3).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![exert_cost(1), ink(1)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        let plan = plan_payment(&state, &cost, &ctx, &mut DeterministicChoices)?;
        assert!(matches!(plan.operations[0], PaymentOperation::ExertInk { .. }));
        assert!(matches!(plan.operations[1], PaymentOperation::ExertObject { .. }));
        Ok(())
    }

    #[test]
    fn reduction_does_not_change_printed_or_declared_cost() -> TestResult {
        // A cost cannot change; payment modifiers adjust the total paid
        // (CR 1.5.4, CR 4.3.2.3).
        let mut state = two_players();
        let definition = character("test-bear", 3);
        let printed = definition.cost;
        load(&mut state, definition);
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let _ink_first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _ink_second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_payment_modifier(
            -1,
            crate::state::PaymentModifierScope::NextCardPlayed {
                filter: Some(KindFilter::Character),
            },
            PlayerId::new(1),
            None,
            crate::expression::values::Duration::ThisTurn,
        )?;
        let ctx = play_ctx(PaymentPurpose::PlayCard, card);

        let plan = plan_card_play(
            &state,
            PlayerId::new(1),
            card,
            &ResolvedPlayOption {
                index: 0,
                kind: PlayOptionKind::Normal,
                declared: ink(3),
                quoted: QuotedCost::Ink(2),
            },
            &mut DeterministicChoices,
        )?;
        assert_eq!(plan.declared_ink, 3);
        assert_eq!(plan.quoted_ink, 2);
        assert_eq!(plan.modifier_adjustment, -1);
        assert_eq!(plan.consumed_modifiers.len(), 1);

        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.declared_ink, 3);
        assert_eq!(record.quoted_ink, 2);
        assert_eq!(record.modifier_adjustment, -1);
        assert_eq!(
            state.definition(&"test-bear".parse().expect("id")).expect("definition").cost,
            printed
        );
        assert!(state.payment_modifiers.is_empty());
        assert_eq!(record.paid_ink_cards.len(), 2);
        Ok(())
    }

    #[test]
    fn quote_keeps_declaration_and_quote_distinct() -> TestResult {
        let mut state = two_players();
        let definition = character("test-bear", 3);
        load(&mut state, definition);
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        state.add_payment_modifier(
            -1,
            crate::state::PaymentModifierScope::NextCardPlayed { filter: None },
            PlayerId::new(1),
            None,
            crate::expression::values::Duration::UntilConsumed,
        )?;

        let quoted = state.quote_cost(
            &ink(3),
            PlayerId::new(1),
            None,
            Some(card),
            state.definition(&"test-bear".parse().expect("id")),
        )?;
        let declared = state.quote_declared_cost(&ink(3), PlayerId::new(1), None)?;
        assert_eq!(quoted, QuotedCost::Ink(2));
        assert_eq!(declared, QuotedCost::Ink(3));
        Ok(())
    }

    #[test]
    fn modifier_is_consumed_even_by_a_free_play() -> TestResult {
        // Modifiers apply to alternate-cost plays including free play and
        // are consumed by it (CR 4.3.6).
        let mut state = two_players();
        let mut definition = character("test-bear", 5);
        definition.play_options = vec![crate::expression::cost::PlayOption {
            kind: PlayOptionKind::Free,
            cost: CostExpr::None,
        }];
        load(&mut state, definition);
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        state.add_payment_modifier(
            -2,
            crate::state::PaymentModifierScope::NextCardPlayed { filter: None },
            PlayerId::new(1),
            None,
            crate::expression::values::Duration::UntilConsumed,
        )?;

        let option =
            choose_play_option(&state, PlayerId::new(1), card, Some(1), &mut DeterministicChoices)?;
        assert_eq!(option.kind, PlayOptionKind::Free);
        let plan =
            plan_card_play(&state, PlayerId::new(1), card, &option, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, []);
        assert_eq!(plan.consumed_modifiers.len(), 1);

        let ctx = play_ctx(PaymentPurpose::AlternateCost, card);
        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.modifier_adjustment, -2);
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        assert!(state.payment_modifiers.is_empty());
        assert_eq!(state.payment_history.len(), 1);
        Ok(())
    }

    #[test]
    fn only_one_play_option_is_selected_and_applied() -> TestResult {
        let mut state = two_players();
        let mut definition = character("test-bear", 5);
        definition.play_options = vec![crate::expression::cost::PlayOption {
            kind: PlayOptionKind::Free,
            cost: CostExpr::None,
        }];
        load(&mut state, definition);
        for _ in 0..5 {
            let _ = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        }
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));

        // Free play: no ink is exerted even though the player has it.
        let free =
            choose_play_option(&state, PlayerId::new(1), card, Some(1), &mut DeterministicChoices)?;
        let plan =
            plan_card_play(&state, PlayerId::new(1), card, &free, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, []);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 5);

        // Normal play: exactly the declared cost is planned.
        let normal =
            choose_play_option(&state, PlayerId::new(1), card, Some(0), &mut DeterministicChoices)?;
        let plan =
            plan_card_play(&state, PlayerId::new(1), card, &normal, &mut DeterministicChoices)?;
        assert_eq!(plan.quoted_ink, 5);
        assert!(plan
            .operations
            .iter()
            .all(|operation| matches!(operation, PaymentOperation::ExertInk { .. })));
        Ok(())
    }

    #[test]
    fn shift_accepts_non_ink_costs_and_target_requirements() -> TestResult {
        // Shift is a complete option with its own cost and target
        // requirement, not a numeric discount (CR 8.10.2, CR 8.10.3).
        let mut state = two_players();
        let shifter = character_with(
            "mirror-mage",
            4,
            vec![Keyword::Shift {
                cost: Box::new(discard_cost(1)),
                target_requirement: ShiftTargetRequirement::SameName,
            }],
        );
        load(&mut state, shifter);
        let target_definition = named_character("mirror-mage-elder", "Elder Bear", 2);
        load(&mut state, target_definition);
        let shifting = hand_card(&mut state, "mirror-mage".parse().expect("id"));
        let (_, target) = in_play(&mut state, "mirror-mage".parse().expect("id"));
        let (_, other) = in_play(&mut state, "mirror-mage-elder".parse().expect("id"));

        // Same-name target is legal and the discard cost is planned.
        let record =
            pay_shift(&mut state, PlayerId::new(1), shifting, target, &mut DeterministicChoices)?;
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        assert_eq!(record.selected_cards.len(), 1);

        // A different-name target does not satisfy the requirement.
        let second_copy = hand_card(&mut state, "mirror-mage".parse().expect("id"));
        assert!(matches!(
            plan_shift(&state, PlayerId::new(1), second_copy, other, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove(
                "shift target does not satisfy the keyword's requirement"
            ))
        ));

        // An ink Shift cost is planned through the same algebra.
        let ink_shifter = character_with(
            "mirror-mage-two",
            4,
            vec![Keyword::Shift {
                cost: Box::new(ink(2)),
                target_requirement: ShiftTargetRequirement::SameName,
            }],
        );
        load(&mut state, ink_shifter);
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _another = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let shifting_ink = hand_card(&mut state, "mirror-mage-two".parse().expect("id"));
        let plan =
            plan_shift(&state, PlayerId::new(1), shifting_ink, target, &mut DeterministicChoices)?;
        assert_eq!(plan.quoted_ink, 2);
        Ok(())
    }

    #[test]
    fn shift_matches_a_classification_target_requirement() -> TestResult {
        // CR 8.10.3: a classification requirement is satisfied by a target
        // carrying that classification, not by an empty match.
        let mut state = two_players();
        let mut shifter = character_with("fairy-champion", 4, vec![]);
        shifter.keywords = vec![Keyword::Shift {
            cost: Box::new(ink(2)),
            target_requirement: ShiftTargetRequirement::Classification(
                Classification::from_unchecked("Fairy".to_owned()),
            ),
        }];
        load(&mut state, shifter);
        let mut target = named_character("fairy-elder", "Elder Fairy", 2);
        target.classifications = vec![Classification::from_unchecked("Fairy".to_owned())];
        load(&mut state, target);
        let other = named_character("plain-elder", "Elder Bear", 2);
        load(&mut state, other);

        let shifting = hand_card(&mut state, "fairy-champion".parse().expect("id"));
        let (_, target_object) = in_play(&mut state, "fairy-elder".parse().expect("id"));
        let (_, other_object) = in_play(&mut state, "plain-elder".parse().expect("id"));
        let _ink1 = inkwell_card(&mut state, "fairy-champion".parse().expect("id"));
        let _ink2 = inkwell_card(&mut state, "fairy-champion".parse().expect("id"));

        let record = pay_shift(
            &mut state,
            PlayerId::new(1),
            shifting,
            target_object,
            &mut DeterministicChoices,
        )?;
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);

        let second = hand_card(&mut state, "fairy-champion".parse().expect("id"));
        assert!(matches!(
            plan_shift(&state, PlayerId::new(1), second, other_object, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove(
                "shift target does not satisfy the keyword's requirement"
            ))
        ));
        Ok(())
    }

    #[test]
    fn singing_exerts_one_eligible_character() -> TestResult {
        // A song is sung by exerting a ready, dry character with enough cost
        // (CR 5.4.4.2, CR 3.2.2.1).
        let mut state = two_players();
        load(&mut state, song("test-song", 3));
        load(&mut state, character("test-bear", 4));
        let song_card = hand_card(&mut state, "test-song".parse().expect("id"));
        let (_, singer) = in_play(&mut state, "test-bear".parse().expect("id"));

        let record = sing_song(&mut state, PlayerId::new(1), song_card, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![singer]);
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        assert!(!state.objects.get(&singer).expect("object").ready);

        // Ineligible singers cannot be planned: exerted, drying, or too cheap.
        let (_, exerted) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.exert_object(exerted)?;
        let second_song = hand_card(&mut state, "test-song".parse().expect("id"));
        assert!(sing_song(&mut state, PlayerId::new(1), second_song, &mut DeterministicChoices)
            .is_err());

        let (_, drying) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.objects.get_mut(&drying).expect("object").drying = true;
        let third_song = hand_card(&mut state, "test-song".parse().expect("id"));
        assert!(
            sing_song(&mut state, PlayerId::new(1), third_song, &mut DeterministicChoices).is_err()
        );

        load(&mut state, character("cheap-bear", 2));
        let _ = in_play(&mut state, "cheap-bear".parse().expect("id"));
        let fourth_song = hand_card(&mut state, "test-song".parse().expect("id"));
        assert!(sing_song(&mut state, PlayerId::new(1), fourth_song, &mut DeterministicChoices)
            .is_err());
        Ok(())
    }

    #[test]
    fn singer_keyword_counts_as_its_value_while_singing() -> TestResult {
        // Singer N means the character counts as cost N only while singing
        // (CR 8.11.1).
        let mut state = two_players();
        load(&mut state, song("test-song", 4));
        load(&mut state, character_with("test-bear", 2, vec![Keyword::Singer(5)]));
        let definition = state
            .definition(&"test-bear".parse::<CardDefinitionId>().expect("id"))
            .expect("definition")
            .clone();
        assert_eq!(effective_singing_cost(&definition), 5);

        let song_card = hand_card(&mut state, "test-song".parse().expect("id"));
        let (_, singer) = in_play(&mut state, "test-bear".parse().expect("id"));
        let record = sing_song(&mut state, PlayerId::new(1), song_card, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![singer]);
        Ok(())
    }

    #[test]
    fn a_granted_singer_sings_while_the_grant_lasts() -> TestResult {
        // A granted Singer N counts as cost N only while the grant is active
        // (CR 8.11.1); without it the character sings as its printed ink
        // cost, too low for this song.
        let mut state = two_players();
        load(&mut state, song("test-song", 4));
        load(&mut state, character("test-bear", 2));
        let (_, singer) = in_play(&mut state, "test-bear".parse().expect("id"));
        assert_eq!(
            singing_candidates(&state, PlayerId::new(1), 4)?,
            Vec::<ObjectInstanceId>::new()
        );

        state.grant_keyword(
            singer,
            Keyword::Singer(5),
            None,
            crate::expression::values::Duration::ThisTurn,
            PlayerId::new(1),
            None,
        )?;
        assert_eq!(effective_singing_cost_of(&state, singer)?, 5);
        assert_eq!(singing_candidates(&state, PlayerId::new(1), 4)?, vec![singer]);

        state.advance_turn()?;
        assert_eq!(
            singing_candidates(&state, PlayerId::new(1), 4)?,
            Vec::<ObjectInstanceId>::new(),
            "the expired grant no longer lets the character sing"
        );
        Ok(())
    }

    #[test]
    fn exert_eligibility_follows_the_paying_context() -> TestResult {
        // Activated abilities and singing require a dry character; effect
        // exerts do not (CR 1.7.5, CR 3.2.2.1, CR 4.4.2.1).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.objects.get_mut(&object).expect("object").drying = true;

        let ability_ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        )
        .with_eligibility(ExertEligibility::ReadyAndDry);
        assert!(
            plan_payment(&state, &exert_cost(1), &ability_ctx, &mut DeterministicChoices).is_err()
        );

        let effect_ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &exert_cost(1), &effect_ctx, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, vec![PaymentOperation::ExertObject { object }]);
        Ok(())
    }

    #[test]
    fn source_exert_cost_uses_only_the_source_object() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        load(&mut state, character("test-cub", 3));
        let (_, source) = in_play(&mut state, "test-bear".parse().expect("id"));
        let (_, other) = in_play(&mut state, "test-cub".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(source),
            EventCause::Ability,
        );

        let plan = plan_payment(&state, &CostExpr::ExertSource, &ctx, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, vec![PaymentOperation::ExertObject { object: source }]);
        assert!(!plan.operations.contains(&PaymentOperation::ExertObject { object: other }));
        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.exerted_objects, vec![source]);
        assert!(!state.objects.get(&source).expect("source").ready);
        assert!(state.objects.get(&other).expect("other").ready);
        Ok(())
    }

    #[test]
    fn source_exert_cost_requires_a_ready_source() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, source) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.exert_object(source)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(source),
            EventCause::Ability,
        );
        assert!(
            plan_payment(&state, &CostExpr::ExertSource, &ctx, &mut DeterministicChoices).is_err()
        );

        let without_source = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        assert!(plan_payment(
            &state,
            &CostExpr::ExertSource,
            &without_source,
            &mut DeterministicChoices
        )
        .is_err());
        Ok(())
    }

    #[test]
    fn source_banish_cost_moves_the_source_object_to_discard() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (instance, source) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(source),
            EventCause::Ability,
        );

        let plan = plan_payment(&state, &CostExpr::BanishSource, &ctx, &mut DeterministicChoices)?;
        assert_eq!(
            plan.operations,
            vec![PaymentOperation::BanishCard { instance, from: Zone::Play }]
        );
        commit_payment(&mut state, &plan, &ctx)?;
        assert!(!state.objects.contains_key(&source));
        assert!(state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1))?.contains(&instance));
        Ok(())
    }

    #[test]
    fn free_ability_cost_keeps_source_exert() {
        let cost = CostExpr::All(vec![ink(2), CostExpr::ExertSource]);
        assert_eq!(free_ability_cost(&cost), CostExpr::ExertSource);
    }

    #[test]
    fn free_ability_use_still_pays_exert() -> TestResult {
        // Free ability use ignores all costs except the exert symbol
        // (CR 1.5.5.4, CR 6.1.7.1).
        let cost = CostExpr::All(vec![ink(2), exert_cost(1)]);
        let reduced = free_ability_cost(&cost);
        assert_eq!(reduced, exert_cost(1));

        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );
        // No ink exists at all, yet the exert is still paid.
        let record = pay_cost(&mut state, &reduced, &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![object]);
        assert_eq!(record.paid_ink_cards, []);
        Ok(())
    }

    #[test]
    fn cost_produced_context_resolves_from_the_record() -> TestResult {
        // Singers remain references and selections are queryable through the
        // completed payment context (docs cost-produced context).
        let mut state = two_players();
        load(&mut state, song("test-song", 2));
        load(&mut state, character("test-bear", 4));
        let song_card = hand_card(&mut state, "test-song".parse().expect("id"));
        let (singer_card, singer) = in_play(&mut state, "test-bear".parse().expect("id"));

        let record = sing_song(&mut state, PlayerId::new(1), song_card, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![singer]);
        assert_eq!(record.source_instance, Some(song_card));
        let stored = state.payment_record(record.id).expect("record");
        assert_eq!(stored.exerted_objects, vec![singer]);
        assert!(state
            .objects
            .get(&singer)
            .expect("object")
            .stack
            .entries()
            .iter()
            .any(|entry| entry.instance_id == singer_card));
        Ok(())
    }

    #[test]
    fn payment_purpose_history_distinguishes_ink_from_other_removal() -> TestResult {
        // Card text can tell paying ink from removing ink drops for another
        // purpose (CR 1.13.1.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_ink_drop_counters(PlayerId::new(1), 2)?;
        let play_ctx = PaymentContext::for_effect(
            PaymentPurpose::PlayCard,
            PlayerId::new(1),
            None,
            EventCause::Command,
        );
        let effect_ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        pay_cost(&mut state, &ink(1), &play_ctx, &mut DeterministicChoices)?;
        pay_cost(&mut state, &ink_drop_cost(1), &effect_ctx, &mut DeterministicChoices)?;

        let used = |payment: PaymentKind, purpose: PaymentPurpose| -> Result<i64, GameStateError> {
            state.evaluate_value(
                &ValueExpr::EventCount(crate::expression::values::EventQuery::WasPaymentUsed {
                    payment,
                    purpose,
                }),
                None,
                None,
                PlayerId::new(1),
            )
        };
        assert_eq!(used(PaymentKind::Ink, PaymentPurpose::PlayCard)?, 1);
        assert_eq!(used(PaymentKind::InkDrop, PaymentPurpose::PlayCard)?, 0);
        assert_eq!(used(PaymentKind::InkDrop, PaymentPurpose::EffectCost)?, 1);
        assert_eq!(used(PaymentKind::Ink, PaymentPurpose::EffectCost)?, 0);

        let history = &state.payment_history;
        assert!(history[0].used_kind(PaymentKind::Ink));
        assert!(history[1].used_kind(PaymentKind::InkDrop));
        Ok(())
    }

    #[test]
    fn payment_events_are_emitted_only_after_success() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // The failed payment emits nothing (CR 1.7.6.2).
        assert!(pay_cost(&mut state, &ink(5), &ctx, &mut DeterministicChoices).is_err());
        assert_eq!(state.event_log, []);

        let record = pay_cost(&mut state, &ink(1), &ctx, &mut DeterministicChoices)?;
        assert_eq!(state.event_log.len(), 1);
        let event = &state.event_log[0];
        assert_eq!(event.kind, EventKind::PaymentApplied);
        assert_eq!(event.payment.map(|provenance| provenance.id), Some(record.id));
        assert_eq!(
            event.payment.map(|provenance| provenance.purpose),
            Some(PaymentPurpose::EffectCost)
        );
        assert_eq!(event.affected_cards.len(), 1);
        Ok(())
    }

    #[test]
    fn additional_turn_action_costs_plan_through_the_shared_algebra() -> TestResult {
        // Additional costs are collected and validated generically
        // (CR 4.5.1.2, CR 4.6.4.3).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::TurnAction,
            PlayerId::new(1),
            Some(object),
            EventCause::Command,
        );

        // A synthetic additional cost on questing: exert this character.
        let plan = plan_turn_action_payment(
            &state,
            &ctx,
            None,
            &[CostExpr::Exert(Box::new(selection(
                Zone::Play,
                KindFilter::Character,
                Quantity::Exactly(1),
            )))],
            &mut DeterministicChoices,
        )?;
        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.purpose, PaymentPurpose::TurnAction);
        assert_eq!(record.exerted_objects, vec![object]);

        // An additional play cost is planned together with the main cost in
        // one plan, so resources cannot be double-spent.
        state.ready_object(object)?;
        let plan = plan_turn_action_payment(
            &state,
            &ctx,
            Some(&ink(1)),
            &[exert_cost(1)],
            &mut DeterministicChoices,
        )?;
        assert_eq!(plan.operations.len(), 2);
        assert_eq!(plan.declared_ink, 1);
        Ok(())
    }

    #[test]
    fn custom_choices_control_branches_selections_and_splits() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_ink_drop_counters(PlayerId::new(1), 2)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // Counters before cards: the split choice is honored.
        let record = pay_cost(&mut state, &ink(2), &ctx, &mut SplitChoices(2))?;
        assert_eq!(record.paid_ink_cards, []);
        assert_eq!(record.removed_ink_drop_counters, 2);

        // Specific ink cards are chosen over the deterministic default.
        let record = pay_cost(&mut state, &ink(1), &ctx, &mut PickedInk(vec![second]))?;
        assert_eq!(record.paid_ink_cards, vec![second]);
        assert!(!state.exerted_ink.contains(&first));

        // A split that does not cover the obligation exactly fails.
        let plan_error = plan_payment(&state, &ink(1), &ctx, &mut SplitChoices(0));
        assert!(matches!(
            plan_error,
            Err(GameStateError::InvalidMove(
                "ink payment split does not satisfy the obligation exactly"
            ))
        ));
        Ok(())
    }

    #[test]
    fn unsatisfiable_selections_and_unsupported_shapes_fail_loudly() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        // No characters besides the source, so a two-card exert cannot plan.
        assert!(plan_payment(&state, &exert_cost(2), &ctx, &mut DeterministicChoices).is_err());

        // A name filter is not supported by the planner yet.
        let mut filtered = selection(Zone::Play, KindFilter::Character, Quantity::Exactly(1));
        filtered.query.name = Some(crate::expression::values::NameFilter {
            name: "Test Bear".to_string(),
            mode: crate::expression::values::NameMatchMode::PrintedName,
        });
        assert!(matches!(
            plan_payment(
                &state,
                &CostExpr::Exert(Box::new(filtered)),
                &ctx,
                &mut DeterministicChoices
            ),
            Err(GameStateError::UnsupportedValue(
                "card query filter not supported by the payment planner"
            ))
        ));

        // Bottom placement is not supported by the payment mover yet.
        let _hand = hand_card(&mut state, "test-bear".parse().expect("id"));
        let bottom = CostExpr::MoveCards {
            cards: Box::new(selection(Zone::Hand, KindFilter::Any, Quantity::Exactly(1))),
            destination: Zone::Deck,
            placement: Placement::Bottom,
        };
        assert!(matches!(
            plan_payment(&state, &bottom, &ctx, &mut DeterministicChoices),
            Err(GameStateError::UnsupportedValue(
                "bottom placement is not supported by the payment planner"
            ))
        ));
    }
}
