//! Payment planning: quoting, branch selection, and resource reservation.

use std::collections::{BTreeMap, BTreeSet};

use crate::expression::cost::{CostExpr, Placement};
use crate::expression::values::{
    CardQuery, CardSelection, Characteristic, Chooser, PaymentPurpose, PlayerRef, Quantity, Zone,
};
use crate::schema::{CardDefinition, CardKind};

use crate::state::game::{GameState, GameStateError, ZoneTransition};
use crate::state::id::{CardInstanceId, PaymentModifierId, PlayerId};
use crate::state::payment::QuotedCost;
use crate::state::zone::Visibility;

use super::commit::card_owner;
use super::{
    ExertEligibility, NodePlan, PaidBinding, PaymentChoices, PaymentContext, PaymentOperation,
    PaymentPlan, Reservations,
};

/// The minimal legal quantity a selection demands, given the candidates.
pub(super) fn default_quantity_count(quantity: Quantity, available: u32) -> u32 {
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
/// [`resolve_pay_then`](crate::state::planner::resolve_pay_then) as skipped or
/// declined; engine errors fail loudly.
pub(super) fn is_plan_failure(err: &GameStateError) -> bool {
    matches!(
        err,
        GameStateError::InvalidMove(_) | GameStateError::InsufficientInkDropCounters { .. }
    )
}

/// The card definition of `instance`, if the state has it loaded.
pub(super) fn definition_of(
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
pub(super) fn consumable_modifiers(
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
    let owners: Vec<PlayerId> = match &query.owner {
        PlayerRef::You => vec![controller],
        PlayerRef::Opponent => state.players.opponents_of(controller)?,
        PlayerRef::Any => state.players.all().to_vec(),
        PlayerRef::Iterated | PlayerRef::OwnerOf(_) => {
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
                // In play the keyword filter reads the effective keyword
                // set, grants included (CR 8.1.2, CR 6.4.2.3). Ignoring it
                // would plan a keyword-scoped cost on any candidate.
                if let Some(kind) = query.keyword {
                    if !state.has_keyword(object_id, kind)? {
                        continue;
                    }
                }
                if let Some(state_filter) = query.state {
                    if !object_matches_state_filter(state, object, state_filter) {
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
                    // Outside play only printed keywords exist to match;
                    // grants never apply there (CR 6.4.2.3).
                    if let Some(kind) = query.keyword {
                        let holds =
                            state.definitions.get(&card.definition_id).is_some_and(|definition| {
                                definition.keywords.iter().any(|k| k.kind() == kind)
                            });
                        if !holds {
                            continue;
                        }
                    }
                    if let Some(state_filter) = query.state {
                        let matches = match (zone, state_filter) {
                            (Zone::Inkwell, filter) => {
                                let exerted = state.resources.exerted_ink.contains(instance);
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
    state: &GameState,
    object: &crate::state::stack::Object,
    filter: crate::expression::values::StateFilter,
) -> bool {
    use crate::expression::values::StateFilter;
    match filter {
        StateFilter::Ready => object.ready,
        StateFilter::Exerted => !object.ready,
        StateFilter::Damaged => object.damage > 0,
        StateFilter::Undamaged => object.damage == 0,
        StateFilter::ChallengedThisTurn => state.challenged_this_turn.contains(&object.id),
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
    chooser: &Chooser,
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
        Chooser::Specific(PlayerRef::Any | PlayerRef::Iterated | PlayerRef::OwnerOf(_)) => {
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
                node.payment_bindings.extend(child.payment_bindings);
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
                payment_bindings: BTreeMap::new(),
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
        QuotedCost::DiscardBound { selection, bind } => {
            let mut node =
                plan_leaf(state, selection, CardAction::Discard, ctx, choices, reservations)?;
            // The payment binding records exactly the cards this obligation
            // paid, read from the planned operations, with the
            // characteristics they had just before the payment applied.
            let paid: Vec<CardInstanceId> = node
                .operations
                .iter()
                .filter_map(|operation| match operation {
                    PaymentOperation::DiscardCard { instance, .. } => Some(*instance),
                    _ => None,
                })
                .collect();
            let last_known = last_known_characteristics(state, &paid)?;
            node.payment_bindings.insert(bind.clone(), PaidBinding { cards: paid, last_known });
            node
        }
        QuotedCost::Banish(selection) => {
            plan_leaf(state, selection, CardAction::Banish, ctx, choices, reservations)?
        }
        QuotedCost::BanishBound { selection, bind } => {
            let mut node =
                plan_leaf(state, selection, CardAction::Banish, ctx, choices, reservations)?;
            // The payment binds the banished cards (CR 1.5.4's named
            // payments) with their last-known characteristics (CR 6.7.7):
            // planning runs before any mutation, so the snapshot is exactly
            // what the cards were just before they left play.
            let paid: Vec<CardInstanceId> = node
                .operations
                .iter()
                .filter_map(|operation| match operation {
                    PaymentOperation::BanishCard { instance, .. } => Some(*instance),
                    _ => None,
                })
                .collect();
            let last_known = last_known_characteristics(state, &paid)?;
            node.payment_bindings.insert(bind.clone(), PaidBinding { cards: paid, last_known });
            node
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
            let payer = resolve_chooser(player, state, ctx)?;
            let operations = vec![PaymentOperation::LoseLore { player: payer, amount: *amount }];
            NodePlan {
                operations,
                declared_ink: 0,
                quoted_ink: 0,
                payment_bindings: BTreeMap::new(),
            }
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
        payment_bindings: BTreeMap::new(),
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
        payment_bindings: BTreeMap::new(),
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
    Ok(NodePlan { operations, declared_ink: 0, quoted_ink: 0, payment_bindings: BTreeMap::new() })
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
    Ok(NodePlan { operations, declared_ink: 0, quoted_ink: 0, payment_bindings: BTreeMap::new() })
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
        payment_bindings: node.payment_bindings,
        purpose: ctx.purpose,
        controller: ctx.controller,
    })
}

/// The characteristics each card had just before the payment applied
/// (CR 6.7.7, "last known detail"). A card still in play records its
/// effective values, modifiers included; a card in a zone without effective
/// characteristics records its printed values; a kind without the
/// characteristic records nothing, so a later read fails loudly.
///
/// Planning never mutates state, so this runs against the pre-payment state
/// the payment will be validated against (CR 1.7.6).
fn last_known_characteristics(
    state: &GameState,
    cards: &[CardInstanceId],
) -> Result<BTreeMap<(CardInstanceId, Characteristic), i64>, GameStateError> {
    let mut last_known = BTreeMap::new();
    for &card in cards {
        let instance = state.instances.get(&card).ok_or(GameStateError::UnknownCard(card))?;
        let definition = state
            .definitions
            .get(&instance.definition_id)
            .ok_or_else(|| GameStateError::UnknownDefinition(instance.definition_id.clone()))?;
        let carried: &[Characteristic] = match &definition.kind {
            CardKind::Character { .. } => {
                &[Characteristic::Strength, Characteristic::Willpower, Characteristic::Lore]
            }
            // Locations have Willpower and Lore but no Strength (CR 5.6.5).
            CardKind::Location { .. } => &[Characteristic::Willpower, Characteristic::Lore],
            _ => &[],
        };
        let Some(object) = state.object_for_instance(card) else {
            // Hand, deck, and other non-object zones have no modifiers to
            // read: the printed values are what the card had (CR 6.7.7).
            for &characteristic in carried {
                last_known
                    .insert((card, characteristic), printed_value(definition, characteristic));
            }
            continue;
        };
        for &characteristic in carried {
            let effective = state.effective_characteristic(object, characteristic)?;
            last_known.insert((card, characteristic), i64::from(effective));
        }
    }
    Ok(last_known)
}

/// The printed value of a characteristic a card kind carries. A kind
/// without the characteristic is never asked: the caller records nothing
/// for it, so a later read fails loudly instead of answering zero.
fn printed_value(definition: &CardDefinition, characteristic: Characteristic) -> i64 {
    match &definition.kind {
        CardKind::Character { strength, willpower, lore, .. } => match characteristic {
            Characteristic::Strength => i64::from(*strength),
            Characteristic::Willpower => i64::from(*willpower),
            Characteristic::Lore => i64::from(*lore),
        },
        CardKind::Location { willpower, lore, .. } => match characteristic {
            Characteristic::Willpower => i64::from(*willpower),
            Characteristic::Lore => i64::from(*lore),
            Characteristic::Strength => 0,
        },
        _ => 0,
    }
}

/// Validates one planned operation against the current candidate state.
pub(super) fn validate_operation(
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
            if !in_inkwell || state.resources.exerted_ink.contains(instance) {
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
pub(super) fn move_transition(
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
