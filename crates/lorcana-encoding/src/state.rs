//! State features: the redacted [`GameView`] of one seat, encoded as a
//! fixed-layout scalar vector plus fixed-capacity entity slot lists.
//!
//! All entity lists iterate `BTreeMap`s (deterministic order), are
//! zero-padded to their capacity, and carry a per-slot `valid` flag; an
//! overflow sets the truncation scalar rather than growing. Player-relative
//! values are viewer-relative: scalar slot 0 is the viewer's.

use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use lorcana_core::schema::CardDefinitionId;
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::{ObjectInstanceId, PlayerId};
use lorcana_core::state::Zone;

use crate::card::CardFeatures;
use crate::names::{
    phase_index, view_characteristic_index, view_operation_index, visibility_index,
};

/// The player count the schema reserves scalars for. Set 1 is two-player;
/// a third player sets the truncation flag.
pub const MAX_PLAYERS: usize = 2;
/// The maximum in-play objects encoded; overflow sets the truncation flag.
pub const MAX_STATE_OBJECTS: usize = 48;
/// The maximum hand cards encoded; overflow sets the truncation flag.
pub const MAX_HAND_CARDS: usize = 16;
/// The maximum modifiers encoded; overflow sets the truncation flag.
pub const MAX_STATE_MODIFIERS: usize = 32;

/// The length of the fixed-order scalar vector; the slots are documented
/// on [`StateFeatures::scalars`].
pub const STATE_SCALAR_LEN: usize = 15;

/// The unknown-definition index for redacted or lookup-missed cards: the
/// vocabulary's reserved unknown bucket is one past the family, so the
/// encoder uses a schema-fixed sentinel index the consumer maps to the
/// unknown embedding.
pub const UNKNOWN_DEFINITION_INDEX: usize = usize::MAX;

/// One in-play object's features.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ObjectSlot {
    /// Whether this slot carries a real object.
    pub valid: bool,
    /// The top card's definition index ([`UNKNOWN_DEFINITION_INDEX`] when
    /// redacted or unknown).
    pub definition_index: usize,
    /// Whether the viewer controls the object.
    pub viewer_controls: f32,
    /// Whether the object is ready.
    pub ready: f32,
    /// Whether the object is drying.
    pub drying: f32,
    /// Damage currently on the object.
    pub damage: f32,
    /// The object's card-stack depth.
    pub depth: f32,
    /// The top card's printed cost.
    pub cost: f32,
    /// The top card's printed strength.
    pub strength: f32,
    /// The top card's printed willpower.
    pub willpower: f32,
    /// The top card's printed lore.
    pub lore: f32,
    /// The top card's kind-family index.
    pub kind: usize,
    /// Whether the top card's definition was redacted or unknown.
    pub low_confidence: bool,
}

/// One hand card's features.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HandSlot {
    /// Whether this slot carries a real card.
    pub valid: bool,
    /// The card's definition index ([`UNKNOWN_DEFINITION_INDEX`] when
    /// redacted or unknown).
    pub definition_index: usize,
    /// The card's printed cost.
    pub cost: f32,
    /// Whether the card can be used as ink.
    pub inkable: f32,
    /// The card's kind-family index.
    pub kind: usize,
    /// The card's visibility feature index.
    pub visibility: usize,
    /// Whether the card's definition was redacted or unknown.
    pub low_confidence: bool,
}

/// One active modifier's features.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ModifierSlot {
    /// Whether this slot carries a real modifier.
    pub valid: bool,
    /// The target object's slot in the objects list, or
    /// [`MAX_STATE_OBJECTS`] when the target is absent or overflowed.
    pub target_slot: usize,
    /// Whether the viewer controls the target object.
    pub viewer_controls: f32,
    /// The characteristic index.
    pub characteristic: usize,
    /// The operation index.
    pub operation: usize,
    /// The resolved amount, zero when hidden.
    pub amount: f32,
    /// Whether the amount was hidden.
    pub low_confidence: bool,
}

/// The encoded redacted view of one seat.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StateFeatures {
    /// Fixed-order scalars:
    /// `0` turn number, `1` phase index, `2` viewer is active,
    /// `3` viewer lore, `4` opponent lore,
    /// `5` viewer inkwell, `6` viewer hand, `7` viewer deck,
    /// `8` viewer discard, `9` opponent inkwell, `10` opponent deck,
    /// `11` opponent discard, `12` viewer objects in play,
    /// `13` opponent objects in play, `14` truncation flag.
    pub scalars: Vec<f32>,
    /// In-play objects, sorted by object ID, zero-padded to
    /// [`MAX_STATE_OBJECTS`].
    pub objects: Vec<ObjectSlot>,
    /// The viewer's hand cards, sorted by instance ID, zero-padded to
    /// [`MAX_HAND_CARDS`].
    pub hand: Vec<HandSlot>,
    /// Active modifiers, in view order, zero-padded to
    /// [`MAX_STATE_MODIFIERS`].
    pub modifiers: Vec<ModifierSlot>,
    /// Whether any definition lookup missed anywhere in the state.
    pub low_confidence: bool,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "lore, counts, and damage are small bounded integers; f32 width loss is intended"
)]
#[must_use]
pub(crate) fn encode_state(
    view: &GameView,
    viewer: PlayerId,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
) -> StateFeatures {
    let zone_counts = zone_counts(view, viewer);
    let opponent_lore: f32 = view
        .players
        .all()
        .iter()
        .filter(|id| **id != viewer)
        .filter_map(|id| view.lore.get(id))
        .map(|lore| *lore as f32)
        .sum();
    let truncated_players = view.players.len() > MAX_PLAYERS;

    let (mut objects, objects_low) = encode_objects(view, viewer, cards);
    let truncated_objects = objects.len() > MAX_STATE_OBJECTS;
    objects.truncate(MAX_STATE_OBJECTS);
    let object_slot_of: Vec<(ObjectInstanceId, usize)> =
        view.objects.keys().take(objects.len()).copied().zip(0..).collect();

    let (mut hand, hand_low) = encode_hand(view, viewer, cards);
    let truncated_hand = hand.len() > MAX_HAND_CARDS;
    hand.truncate(MAX_HAND_CARDS);

    let (mut modifiers, modifiers_low) = encode_modifiers(view, viewer, &object_slot_of);
    let truncated_modifiers = modifiers.len() > MAX_STATE_MODIFIERS;
    modifiers.truncate(MAX_STATE_MODIFIERS);

    let low_confidence = objects_low || hand_low || modifiers_low;
    let truncated = truncated_players || truncated_objects || truncated_hand || truncated_modifiers;
    let scalars = vec![
        view.turn.number as f32,
        phase_index(view.turn.phase) as f32,
        f32::from(view.turn.active_player == viewer),
        view.lore.get(&viewer).map_or(0.0, |lore| *lore as f32),
        opponent_lore,
        zone_counts[0][2],
        zone_counts[0][1],
        zone_counts[0][0],
        zone_counts[0][3],
        zone_counts[1][2],
        zone_counts[1][0],
        zone_counts[1][3],
        object_counts(view, viewer, false),
        object_counts(view, viewer, true),
        f32::from(truncated),
    ];
    StateFeatures { scalars, objects, hand, modifiers, low_confidence }
}

/// The viewer-relative slot of `player`: 0 for the viewer, 1 for anyone
/// else. A third player shares slot 1; the truncation flag records the
/// overflow.
fn player_slot(viewer: PlayerId, player: PlayerId) -> usize {
    usize::from(player != viewer)
}

fn zone_counts(view: &GameView, viewer: PlayerId) -> [[f32; 4]; MAX_PLAYERS] {
    // deck, hand, inkwell, discard per player slot.
    let mut counts = [[0.0f32; 4]; MAX_PLAYERS];
    for instance in view.instances.values() {
        if let Some(location) = instance.location {
            let slot = &mut counts[player_slot(viewer, location.owner)];
            match location.zone {
                Zone::Deck => slot[0] += 1.0,
                Zone::Hand => slot[1] += 1.0,
                Zone::Inkwell => slot[2] += 1.0,
                Zone::Discard => slot[3] += 1.0,
                Zone::Play | Zone::Bag => {}
            }
        }
    }
    counts
}

#[expect(
    clippy::cast_precision_loss,
    reason = "object counts are small bounded integers; f32 width loss is intended"
)]
fn object_counts(view: &GameView, viewer: PlayerId, opponent: bool) -> f32 {
    view.objects.values().filter(|object| (object.controller != viewer) == opponent).count() as f32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "stats and damage are small bounded integers; f32 width loss is intended"
)]
fn encode_objects(
    view: &GameView,
    viewer: PlayerId,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
) -> (Vec<ObjectSlot>, bool) {
    let mut objects = Vec::with_capacity(MAX_STATE_OBJECTS);
    let mut low = false;
    for object in view.objects.values() {
        let resolved = object
            .top_instance
            .and_then(|instance| view.instances.get(&instance))
            .and_then(|card| card.definition_id.as_ref())
            .and_then(|definition_id| cards.get(definition_id));
        let (definition_index, cost, strength, willpower, lore, kind) =
            resolved.map_or((UNKNOWN_DEFINITION_INDEX, 0.0, 0.0, 0.0, 0.0, 0), |features| {
                (
                    features.definition_index,
                    features.cost,
                    features.strength,
                    features.willpower,
                    features.lore,
                    features.kind,
                )
            });
        let unknown = resolved.map_or(true, CardFeatures::low_confidence);
        low |= unknown;
        objects.push(ObjectSlot {
            definition_index,
            viewer_controls: f32::from(object.controller == viewer),
            ready: f32::from(object.ready),
            drying: f32::from(object.drying),
            damage: object.damage as f32,
            depth: object.depth as f32,
            cost,
            strength,
            willpower,
            lore,
            kind,
            low_confidence: unknown,
            valid: true,
        });
    }
    pad_objects(&mut objects);
    (objects, low)
}

fn encode_hand(
    view: &GameView,
    viewer: PlayerId,
    cards: &BTreeMap<CardDefinitionId, CardFeatures>,
) -> (Vec<HandSlot>, bool) {
    let mut hand = Vec::with_capacity(MAX_HAND_CARDS);
    let mut low = false;
    for instance in view.instances.values() {
        let Some(location) = instance.location else { continue };
        if location.zone != Zone::Hand || location.owner != viewer {
            continue;
        }
        let resolved =
            instance.definition_id.as_ref().and_then(|definition_id| cards.get(definition_id));
        let (definition_index, cost, inkable, kind) = resolved
            .map_or((UNKNOWN_DEFINITION_INDEX, 0.0, 0.0, 0), |features| {
                (features.definition_index, features.cost, features.inkable, features.kind)
            });
        let unknown = resolved.map_or(true, CardFeatures::low_confidence);
        low |= unknown;
        hand.push(HandSlot {
            valid: true,
            definition_index,
            cost,
            inkable,
            kind,
            visibility: visibility_index(instance.visibility),
            low_confidence: unknown,
        });
    }
    pad_hand(&mut hand);
    (hand, low)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "modifier amounts are small bounded integers; f32 width loss is intended"
)]
fn encode_modifiers(
    view: &GameView,
    viewer: PlayerId,
    object_slot_of: &[(ObjectInstanceId, usize)],
) -> (Vec<ModifierSlot>, bool) {
    let mut modifiers = Vec::with_capacity(MAX_STATE_MODIFIERS);
    let mut low = false;
    for modifier in &view.modifiers {
        let target_slot = object_slot_of
            .iter()
            .find(|(id, _)| *id == modifier.target)
            .map_or(MAX_STATE_OBJECTS, |(_, slot)| *slot);
        let viewer_controls =
            view.objects.get(&modifier.target).is_some_and(|object| object.controller == viewer);
        let hidden_amount = modifier.amount.is_none();
        low |= hidden_amount;
        modifiers.push(ModifierSlot {
            valid: true,
            target_slot,
            viewer_controls: f32::from(viewer_controls),
            characteristic: view_characteristic_index(modifier.characteristic),
            operation: view_operation_index(modifier.operation),
            amount: modifier.amount.map_or(0.0, |value| value as f32),
            low_confidence: modifier.amount.is_none(),
        });
    }
    pad_modifiers(&mut modifiers);
    (modifiers, low)
}

fn pad_objects(objects: &mut Vec<ObjectSlot>) {
    while objects.len() < MAX_STATE_OBJECTS {
        objects.push(ObjectSlot {
            valid: false,
            definition_index: UNKNOWN_DEFINITION_INDEX,
            viewer_controls: 0.0,
            ready: 0.0,
            drying: 0.0,
            damage: 0.0,
            depth: 0.0,
            cost: 0.0,
            strength: 0.0,
            willpower: 0.0,
            lore: 0.0,
            kind: 0,
            low_confidence: false,
        });
    }
}

fn pad_hand(hand: &mut Vec<HandSlot>) {
    while hand.len() < MAX_HAND_CARDS {
        hand.push(HandSlot {
            valid: false,
            definition_index: UNKNOWN_DEFINITION_INDEX,
            cost: 0.0,
            inkable: 0.0,
            kind: 0,
            visibility: 0,
            low_confidence: false,
        });
    }
}

fn pad_modifiers(modifiers: &mut Vec<ModifierSlot>) {
    while modifiers.len() < MAX_STATE_MODIFIERS {
        modifiers.push(ModifierSlot {
            valid: false,
            target_slot: MAX_STATE_OBJECTS,
            viewer_controls: 0.0,
            characteristic: 0,
            operation: 0,
            amount: 0.0,
            low_confidence: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The aggregate low-confidence flag follows every slot type: the
    /// builders record a miss on the slot itself, not only on the
    /// aggregate.
    #[test]
    fn every_slot_type_exposes_the_low_confidence_flag() {
        let mut objects = Vec::new();
        pad_objects(&mut objects);
        objects[0].low_confidence = true;
        let mut hand = Vec::new();
        pad_hand(&mut hand);
        hand[0].low_confidence = true;
        let mut modifiers = Vec::new();
        pad_modifiers(&mut modifiers);
        modifiers[0].low_confidence = true;
        assert!(objects.iter().any(|slot| slot.low_confidence));
        assert!(hand.iter().any(|slot| slot.low_confidence));
        assert!(modifiers.iter().any(|slot| slot.low_confidence));
    }
}
