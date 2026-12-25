//! Shift: keyword resolution, target checks, and the Shift payment.

use crate::expression::cost::CostExpr;
use crate::expression::keyword::Keyword;
use crate::expression::values::{KindFilter, PaymentPurpose};
use crate::schema::CardDefinition;

use crate::state::events::EventCause;
use crate::state::game::{GameState, GameStateError};
use crate::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};

use super::commit::commit_payment;
use super::plan::{definition_of, plan_payment};
use super::{PaymentChoices, PaymentContext, PaymentPlan, PaymentRecord};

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
            crate::expression::cost::ShiftTargetRequirement::Named(names) => {
                names.iter().any(|name| target_definition.name.matches_any_name(name))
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
