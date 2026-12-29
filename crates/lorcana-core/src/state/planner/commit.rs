//! Committing payment plans atomically and the `PayThen` continuation seam.

use crate::expression::cost::CostExpr;
use crate::expression::values::EventKind;

use crate::state::game::{GameState, GameStateError, ZoneTransitionBatch};
use crate::state::id::{CardInstanceId, ObjectInstanceId, PaymentId, PlayerId};
use crate::state::payment::PaymentProvenance;

use super::plan::{is_plan_failure, move_transition, plan_payment, validate_operation};
use super::{
    PayGate, PayThenOutcome, PaymentChoices, PaymentContext, PaymentOperation, PaymentPlan,
    PaymentRecord,
};

/// The owner of a card instance.
pub(super) fn card_owner(
    state: &GameState,
    instance: CardInstanceId,
) -> Result<PlayerId, GameStateError> {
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
                    state.objects.get(object).and_then(crate::state::stack::Object::top_instance)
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
        candidate.payments.modifiers.remove(modifier_id);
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

    candidate.payments.history.push(record.clone());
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
        payment_bindings: plan.payment_bindings.clone(),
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
