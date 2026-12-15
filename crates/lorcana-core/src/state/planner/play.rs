//! Play-option resolution and turn-action payment planning.

use crate::expression::cost::{CostExpr, PlayOptionKind};
use crate::expression::values::{PaymentPurpose, ValueExpr};
use crate::schema::{CardDefinition, CardKind};

use crate::state::events::EventCause;
use crate::state::game::{GameState, GameStateError};
use crate::state::id::{CardInstanceId, PlayerId};

use super::plan::{definition_of, plan_payment};
use super::{PaymentChoices, PaymentContext, PaymentPlan, ResolvedPlayOption};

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
