//! Action features: one fixed-width feature record per enumerated
//! [`LegalAction`], keeping the enumeration's order and count.
//!
//! The action-kind family is schema-owned (a closed shape set over the
//! command, mulligan, and answer shapes), not registry-derived. Referenced
//! instances resolve through the redacted view: a redacted definition takes
//! the unknown bucket and flags the action low-confidence.

use lorcana_arena::{Answer, LegalAction};
use lorcana_core::resolution::OptionalAnswer;
use lorcana_core::schema::CardDefinitionId;
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::{CardInstanceId, ObjectInstanceId};
use lorcana_core::turn::TurnCommand;
use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use crate::card::CardFeatures;
use crate::state::UNKNOWN_DEFINITION_INDEX;

/// The schema-owned action-shape families, index = feature value. Order is
/// stable; appending new shapes is the only allowed change.
pub const ACTION_KINDS: [&str; 20] = [
    "Mulligan",
    "Ink",
    "PlayCard",
    "PlayCardShift",
    "Quest",
    "Challenge",
    "ActivateAbility",
    "EndTurn",
    "MoveCharacterToLocation",
    "DeclineOptional",
    "AcceptOptional",
    "ChooseMode",
    "ChooseModes",
    "ChooseCards",
    "ChoosePlayers",
    "ChooseName",
    "ChooseCostBranch",
    "ChooseBagAbility",
    "ChooseOrdering",
    "ChooseReplacement",
];

/// The length of [`ACTION_KINDS`]; also the unknown bucket (one past the
/// last shape) for impossible actions.
pub const ACTION_KIND_LEN: usize = ACTION_KINDS.len();

/// The index of the decline-optional shape, the enumerated "no" answer.
pub const ACTION_KIND_DECLINE_OPTIONAL: usize = 9;

/// The length of the per-action scalar slots; documented on
/// [`ActionFeatures::scalars`].
pub const ACTION_SCALAR_LEN: usize = 8;

/// One enumerated candidate's features.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ActionFeatures {
    /// The shape's index in [`ACTION_KINDS`].
    pub action_kind: usize,
    /// The primary referenced card's definition index
    /// ([`UNKNOWN_DEFINITION_INDEX`] when redacted or none).
    pub definition_index: usize,
    /// The target's definition index (challenge defender, Shift target).
    pub target_definition_index: usize,
    /// Fixed-order scalars: `0` option/mode/branch index,
    /// `1` selection size, `2` enter-exerted, `3` target ready,
    /// `4` target damage, `5` target cost, `6` target strength,
    /// `7` target lore.
    pub scalars: [f32; ACTION_SCALAR_LEN],
    /// Whether a referenced definition was redacted or unknown.
    pub low_confidence: bool,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "option indices and stats are small bounded integers; f32 width loss is intended"
)]
pub(crate) fn encode_action(
    view: &GameView,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
    action: &LegalAction,
) -> ActionFeatures {
    let mut features = ActionFeatures {
        action_kind: ACTION_KIND_LEN,
        definition_index: UNKNOWN_DEFINITION_INDEX,
        target_definition_index: UNKNOWN_DEFINITION_INDEX,
        scalars: [0.0; ACTION_SCALAR_LEN],
        low_confidence: false,
    };
    match action {
        LegalAction::Mulligan { cards: mulliganed, .. } => {
            features.action_kind = 0;
            features.scalars[1] = mulliganed.len() as f32;
            if let Some(first) = mulliganed.first() {
                resolve_card(view, cards, *first, &mut features, false);
            }
        }
        LegalAction::Command(command) => encode_command(view, cards, command, &mut features),
        LegalAction::Choice(answer) => encode_answer(view, cards, answer, &mut features),
    }
    features
}

#[expect(
    clippy::cast_precision_loss,
    reason = "option indices and stats are small bounded integers; f32 width loss is intended"
)]
fn encode_command(
    view: &GameView,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
    command: &TurnCommand,
    features: &mut ActionFeatures,
) {
    match command {
        TurnCommand::Mulligan { cards: mulliganed, .. } => {
            features.action_kind = 0;
            features.scalars[1] = mulliganed.len() as f32;
            if let Some(first) = mulliganed.first() {
                resolve_card(view, cards, *first, features, false);
            }
        }
        TurnCommand::Ink { card } => {
            features.action_kind = 1;
            resolve_card(view, cards, *card, features, false);
        }
        TurnCommand::PlayCard { card, option, shift_target, enter_exerted } => {
            match shift_target {
                Some(target) => {
                    features.action_kind = 3;
                    resolve_object(view, cards, *target, features, true);
                }
                None => features.action_kind = 2,
            }
            resolve_card(view, cards, *card, features, false);
            features.scalars[0] = option.map_or(0.0, |index| index as f32);
            features.scalars[2] = f32::from(*enter_exerted);
        }
        TurnCommand::ActivateAbility { object, .. } => {
            features.action_kind = 6;
            features.scalars[4] = 0.0;
            resolve_object(view, cards, *object, features, false);
            // The ability ID is schema-free text in v1; only its presence
            // is encoded.
            features.scalars[2] = 0.0;
            features.scalars[3] = 0.0;
        }
        TurnCommand::Quest { object } => {
            features.action_kind = 4;
            resolve_object(view, cards, *object, features, false);
        }
        TurnCommand::Challenge { challenger, defender } => {
            features.action_kind = 5;
            resolve_object(view, cards, *defender, features, true);
            resolve_object(view, cards, *challenger, features, false);
        }
        TurnCommand::EndTurn { .. } => features.action_kind = 7,
        TurnCommand::MoveCharacterToLocation { character, location } => {
            features.action_kind = 8;
            resolve_object(view, cards, *location, features, true);
            resolve_object(view, cards, *character, features, false);
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "selection sizes are small bounded integers; f32 width loss is intended"
)]
fn encode_answer(
    view: &GameView,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
    answer: &Answer,
    features: &mut ActionFeatures,
) {
    match answer {
        Answer::Optional(OptionalAnswer::Declined) => features.action_kind = 9,
        Answer::Optional(OptionalAnswer::Accepted) => features.action_kind = 10,
        Answer::Mode(index) => {
            features.action_kind = 11;
            features.scalars[0] = *index as f32;
        }
        Answer::Modes(indices) => {
            features.action_kind = 12;
            features.scalars[1] = indices.len() as f32;
        }
        Answer::Cards(selected) => {
            features.action_kind = 13;
            features.scalars[1] = selected.len() as f32;
            if let Some(first) = selected.first() {
                resolve_card(view, cards, *first, features, false);
            }
        }
        Answer::Players(selected) => {
            features.action_kind = 14;
            features.scalars[1] = selected.len() as f32;
        }
        Answer::Name(name) => {
            features.action_kind = 15;
            // Names are schema-free text in v1; only the size is encoded.
            features.scalars[1] = name.len() as f32;
        }
        Answer::CostBranch(index) => {
            features.action_kind = 16;
            features.scalars[0] = *index as f32;
        }
        Answer::BagAbility(_) => features.action_kind = 17,
        Answer::Ordering(cards_ordered) => {
            features.action_kind = 18;
            features.scalars[1] = cards_ordered.len() as f32;
            if let Some(first) = cards_ordered.first() {
                resolve_card(view, cards, *first, features, false);
            }
        }
        Answer::Replacement(_) => features.action_kind = 19,
    }
}

/// Resolves the primary card's definition into `features.definition_index`
/// and, when `secondary`, mirrors its stats into the target scalars.
fn resolve_card(
    view: &GameView,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
    instance: CardInstanceId,
    features: &mut ActionFeatures,
    secondary: bool,
) {
    let resolved = view
        .instances
        .get(&instance)
        .and_then(|card| card.definition_id.as_ref())
        .and_then(|id| cards.get(id));
    match resolved {
        Some(card_features) => {
            if secondary {
                let target = &mut features.scalars;
                target[5] = card_features.cost;
                target[6] = card_features.strength;
                target[7] = card_features.lore;
                features.target_definition_index = card_features.definition_index;
            } else {
                features.definition_index = card_features.definition_index;
            }
            features.low_confidence |= card_features.low_confidence();
        }
        None => {
            features.low_confidence = true;
        }
    }
}

/// Resolves an object's top card the same way [`resolve_card`] does, plus
/// the target-ready and target-damage scalars for the target side.
#[expect(
    clippy::cast_precision_loss,
    reason = "damage is a small bounded integer; f32 width loss is intended"
)]
fn resolve_object(
    view: &GameView,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
    object: ObjectInstanceId,
    features: &mut ActionFeatures,
    secondary: bool,
) {
    let object_view = view.objects.get(&object);
    if secondary {
        if let Some(object_view) = object_view {
            features.scalars[3] = f32::from(object_view.ready);
            features.scalars[4] = object_view.damage as f32;
        }
    }
    let resolved = object_view
        .and_then(|object_view| object_view.top_instance)
        .and_then(|instance| view.instances.get(&instance))
        .and_then(|card| card.definition_id.as_ref())
        .and_then(|id| cards.get(id));
    match resolved {
        Some(card_features) => {
            if secondary {
                let target = &mut features.scalars;
                target[5] = card_features.cost;
                target[6] = card_features.strength;
                target[7] = card_features.lore;
                features.target_definition_index = card_features.definition_index;
            } else {
                features.definition_index = card_features.definition_index;
            }
            features.low_confidence |= card_features.low_confidence();
        }
        None => {
            features.low_confidence = true;
        }
    }
}
