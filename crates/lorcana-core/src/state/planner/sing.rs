//! Singing: effective singer costs, eligible singers, and the singing payment.

use crate::expression::keyword::Keyword;
use std::collections::BTreeMap;

use crate::expression::values::{
    CardQuery, CardSelection, Chooser, KindFilter, PaymentPurpose, PlayerRef, Quantity, Zone,
};
use crate::schema::CardDefinition;

use crate::state::events::EventCause;
use crate::state::game::{GameState, GameStateError};
use crate::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};

use super::commit::commit_payment;
use super::plan::{consumable_modifiers, definition_of};
use super::{PaymentChoices, PaymentContext, PaymentOperation, PaymentPlan, PaymentRecord};

/// The effective cost a character counts as while singing.
///
/// Singer N means the character counts as cost N only while singing
/// (CR 8.11.1); "counts as having +N cost to sing songs" wordings are the
/// continuous [`SingingCost`](crate::expression::ability::StaticModifier::SingingCost)
/// static, summed in by [`effective_singing_cost_of`].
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
/// ink cost. Continuous [`SingingCost`](crate::expression::ability::StaticModifier::SingingCost)
/// statics ("count as having +N cost to sing songs") modify that base and
/// the total floors at zero.
///
/// # Errors
///
/// Returns [`GameStateError`] when a grant duration, or a static's
/// condition, target, or amount cannot be evaluated, or the modified total
/// overflows.
pub fn effective_singing_cost_of(
    state: &GameState,
    object: ObjectInstanceId,
) -> Result<u32, GameStateError> {
    let base = match state.definition_of_object(object) {
        Some(definition)
            if definition.keywords.iter().any(|keyword| matches!(keyword, Keyword::Singer(_))) =>
        {
            effective_singing_cost(definition)
        }
        Some(definition) => state
            .active_keyword_grants(object)?
            .into_iter()
            .find_map(|grant| match &grant.keyword {
                Keyword::Singer(value) => Some(*value),
                _ => None,
            })
            .unwrap_or_else(|| u32::from(definition.cost)),
        None => 0,
    };
    let modified = i64::from(base)
        .checked_add(state.static_singing_cost_modification(object)?)
        .ok_or(GameStateError::IntegerOverflow)?;
    Ok(u32::try_from(modified.max(0)).unwrap_or(u32::MAX))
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
            state.objects.get(object_id).and_then(crate::state::stack::Object::top_instance)
        })
        .collect();
    let selection = CardSelection {
        query: CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: KindFilter::Character,
            not_card_type: None,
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
            at_location: None,
            dynamic_cost: None,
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
        payment_bindings: BTreeMap::new(),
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
