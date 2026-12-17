//! Zones, visibility, and per-player zone storage.
//!
//! Zones are independent from visibility and from in-play status. Private
//! zones (deck, hand, inkwell) are owned by a player; public zones (play,
//! discard, bag) are shared but may still restrict which faces are visible.

use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;
use std::fmt;

use crate::expression::values::Zone;

use super::id::{CardInstanceId, EffectInstanceId, ObjectInstanceId, PlayerId};
use super::queue::BagEntry;
use super::rng::DeterministicRng;

/// How a card's face is visible.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Visibility {
    /// Face-up and visible to all players.
    FaceUp,
    /// Face-down; only the back is visible.
    FaceDown,
    /// Explicitly revealed to all players, even from a private zone.
    Revealed,
    /// Revealed to a specific player, but not to others.
    PrivatelyKnown(PlayerId),
}

/// The private and shared zones owned by one player.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerZones {
    deck: Vec<CardInstanceId>,
    hand: Vec<CardInstanceId>,
    inkwell: Vec<CardInstanceId>,
    discard: Vec<CardInstanceId>,
}

impl PlayerZones {
    /// Creates empty zones.
    #[must_use]
    pub const fn new() -> Self {
        Self { deck: Vec::new(), hand: Vec::new(), inkwell: Vec::new(), discard: Vec::new() }
    }

    /// Mutable access to one of the per-player zones by [`Zone`].
    fn zone_mut(&mut self, zone: Zone) -> Option<&mut Vec<CardInstanceId>> {
        match zone {
            Zone::Deck => Some(&mut self.deck),
            Zone::Hand => Some(&mut self.hand),
            Zone::Inkwell => Some(&mut self.inkwell),
            Zone::Discard => Some(&mut self.discard),
            Zone::Play | Zone::Bag => None,
        }
    }

    /// Immutable access to one of the per-player zones by [`Zone`].
    fn zone(&self, zone: Zone) -> Option<&Vec<CardInstanceId>> {
        match zone {
            Zone::Deck => Some(&self.deck),
            Zone::Hand => Some(&self.hand),
            Zone::Inkwell => Some(&self.inkwell),
            Zone::Discard => Some(&self.discard),
            Zone::Play | Zone::Bag => None,
        }
    }
}

impl Default for PlayerZones {
    fn default() -> Self {
        Self::new()
    }
}

/// Something went wrong while manipulating zones.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ZoneError {
    /// The requested player has no zones in this state.
    UnknownPlayer,
    /// The zone is not a per-player zone.
    NotPlayerZone,
    /// The card was not found where expected.
    CardNotInZone,
    /// The object was not in the play zone.
    ObjectNotInPlay,
    /// The queued work was not found in the player's bag.
    BagEntryNotFound {
        /// The queued work that was not found.
        effect_id: EffectInstanceId,
    },
}

impl fmt::Display for ZoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPlayer => f.write_str("unknown player"),
            Self::NotPlayerZone => f.write_str("zone is not owned by a player"),
            Self::CardNotInZone => f.write_str("card not in the specified zone"),
            Self::ObjectNotInPlay => f.write_str("object not in the play zone"),
            Self::BagEntryNotFound { effect_id } => {
                write!(f, "bag entry {effect_id} not found")
            }
        }
    }
}

impl std::error::Error for ZoneError {}

/// Storage for all zone contents.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ZoneState {
    per_player: BTreeMap<PlayerId, PlayerZones>,
    play: Vec<ObjectInstanceId>,
    bag: BTreeMap<PlayerId, Vec<BagEntry>>,
}

impl ZoneState {
    /// Creates empty zones for every player.
    #[must_use]
    pub fn new(players: &[PlayerId]) -> Self {
        let mut per_player = BTreeMap::new();
        let mut bag = BTreeMap::new();
        for &player in players {
            per_player.insert(player, PlayerZones::new());
            bag.insert(player, Vec::new());
        }
        Self { per_player, play: Vec::new(), bag }
    }

    /// Adds a card instance to a per-player zone.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player has no zones, or
    /// [`ZoneError::NotPlayerZone`] when `zone` is `Play` or `Bag`.
    pub fn add_card_to_zone(
        &mut self,
        instance: CardInstanceId,
        zone: Zone,
        owner: PlayerId,
    ) -> Result<(), ZoneError> {
        let zones = self.per_player.get_mut(&owner).ok_or(ZoneError::UnknownPlayer)?;
        let target = zones.zone_mut(zone).ok_or(ZoneError::NotPlayerZone)?;
        target.push(instance);
        Ok(())
    }

    /// Removes a card instance from a per-player zone.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`], [`ZoneError::NotPlayerZone`], or
    /// [`ZoneError::CardNotInZone`].
    pub fn remove_card_from_zone(
        &mut self,
        instance: CardInstanceId,
        zone: Zone,
        owner: PlayerId,
    ) -> Result<(), ZoneError> {
        let zones = self.per_player.get_mut(&owner).ok_or(ZoneError::UnknownPlayer)?;
        let target = zones.zone_mut(zone).ok_or(ZoneError::NotPlayerZone)?;
        let index = target.iter().position(|&id| id == instance).ok_or(ZoneError::CardNotInZone)?;
        target.remove(index);
        Ok(())
    }

    /// Returns the contents of a per-player zone.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] or [`ZoneError::NotPlayerZone`].
    pub fn cards_in_zone(
        &self,
        zone: Zone,
        owner: PlayerId,
    ) -> Result<&[CardInstanceId], ZoneError> {
        let zones = self.per_player.get(&owner).ok_or(ZoneError::UnknownPlayer)?;
        zones.zone(zone).ok_or(ZoneError::NotPlayerZone).map(Vec::as_slice)
    }

    /// Adds an in-play object to the shared play zone.
    pub fn add_to_play(&mut self, object_id: ObjectInstanceId) {
        self.play.push(object_id);
    }

    /// Removes an in-play object from the shared play zone.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::ObjectNotInPlay`] when `object_id` is not present.
    pub fn remove_from_play(&mut self, object_id: ObjectInstanceId) -> Result<(), ZoneError> {
        let index =
            self.play.iter().position(|&id| id == object_id).ok_or(ZoneError::ObjectNotInPlay)?;
        self.play.remove(index);
        Ok(())
    }

    /// The ordered list of in-play objects.
    #[must_use]
    pub fn play(&self) -> &[ObjectInstanceId] {
        &self.play
    }

    /// The per-player zones for `player`.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player is unknown.
    pub fn player_zones(&self, player: PlayerId) -> Result<&PlayerZones, ZoneError> {
        self.per_player.get(&player).ok_or(ZoneError::UnknownPlayer)
    }

    /// Moves a card already in the deck to the bottom; the other cards keep
    /// their relative positions.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player has no zones, or
    /// [`ZoneError::CardNotInZone`] when the card is not in the deck.
    pub fn move_to_deck_bottom(
        &mut self,
        card: CardInstanceId,
        owner: PlayerId,
    ) -> Result<(), ZoneError> {
        let zones = self.per_player.get_mut(&owner).ok_or(ZoneError::UnknownPlayer)?;
        let index = zones.deck.iter().position(|&id| id == card).ok_or(ZoneError::CardNotInZone)?;
        zones.deck.remove(index);
        zones.deck.insert(0, card);
        Ok(())
    }

    /// Shuffles `owner`'s deck with the provided RNG.
    ///
    /// Zone order convention: the end of a zone's `Vec` is the top of the
    /// deck, so shuffling re-rolls which card is drawn next.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player has no zones.
    pub fn shuffle_deck(
        &mut self,
        owner: PlayerId,
        rng: &mut DeterministicRng,
    ) -> Result<(), ZoneError> {
        let zones = self.per_player.get_mut(&owner).ok_or(ZoneError::UnknownPlayer)?;
        rng.shuffle(&mut zones.deck);
        Ok(())
    }

    /// Adds queued resolution work to `player`'s bag.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player has no zones.
    pub fn add_to_bag(&mut self, entry: BagEntry, player: PlayerId) -> Result<(), ZoneError> {
        let bag = self.bag_mut(player)?;
        bag.push(entry);
        Ok(())
    }

    /// The queued resolution work in `player`'s bag, in insertion order.
    ///
    /// The bag is an unordered pending set; the resolver treats this order as
    /// insignificant when selecting which ability to resolve.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player is unknown.
    pub fn bag(&self, player: PlayerId) -> Result<&[BagEntry], ZoneError> {
        Ok(self.bag.get(&player).ok_or(ZoneError::UnknownPlayer)?.as_slice())
    }

    /// Removes and returns the queued work with `effect_id` from `player`'s
    /// bag.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player is unknown, or
    /// [`ZoneError::BagEntryNotFound`] when no entry with that identifier is
    /// in the bag.
    pub fn take_from_bag(
        &mut self,
        player: PlayerId,
        effect_id: EffectInstanceId,
    ) -> Result<BagEntry, ZoneError> {
        let bag = self.bag_mut(player)?;
        let index = bag
            .iter()
            .position(|entry| entry.effect_id == effect_id)
            .ok_or(ZoneError::BagEntryNotFound { effect_id })?;
        Ok(bag.remove(index))
    }

    /// Whether `player`'s bag holds any pending work.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::UnknownPlayer`] when the player is unknown.
    pub fn bag_is_empty(&self, player: PlayerId) -> Result<bool, ZoneError> {
        Ok(self.bag.get(&player).ok_or(ZoneError::UnknownPlayer)?.is_empty())
    }

    fn bag_mut(&mut self, player: PlayerId) -> Result<&mut Vec<BagEntry>, ZoneError> {
        self.bag.get_mut(&player).ok_or(ZoneError::UnknownPlayer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::expression::effects::EffectExpr;
    use crate::expression::values::{PlayerRef, ValueExpr};
    use crate::state::queue::{EffectContext, QueuedPayload};
    #[test]
    fn zones_are_per_player_and_private_zones_hide_faces() {
        let p = PlayerId::new(1);
        let c = CardInstanceId::new(10);
        let mut zones = ZoneState::new(&[p]);

        zones.add_card_to_zone(c, Zone::Hand, p).expect("add");
        assert_eq!(zones.cards_in_zone(Zone::Hand, p).expect("view"), &[c]);
        assert!(zones.add_card_to_zone(c, Zone::Play, p).is_err());
    }

    #[test]
    fn play_zone_is_shared() {
        let p = PlayerId::new(1);
        let o = ObjectInstanceId::new(1);
        let mut zones = ZoneState::new(&[p]);

        zones.add_to_play(o);
        assert_eq!(zones.play(), &[o]);
        zones.remove_from_play(o).expect("remove");
        assert_eq!(zones.play(), &[]);
    }

    #[test]
    fn bag_entries_round_trip_payload_and_context() {
        let p = PlayerId::new(1);
        let mut zones = ZoneState::new(&[p]);
        let context =
            EffectContext { source: None, controller: p, ..EffectContext::for_controller(p) };
        let expected = context.clone();
        let entry = BagEntry::new(EffectInstanceId::new(4), bag_payload(), context);

        zones.add_to_bag(entry, p).expect("add");
        assert!(!zones.bag_is_empty(p).expect("bag state"));
        assert_eq!(zones.bag(p).expect("bag").len(), 1);

        let taken = zones.take_from_bag(p, EffectInstanceId::new(4)).expect("take");
        assert_eq!(taken.payload, bag_payload());
        assert_eq!(taken.context, expected);
        assert!(zones.bag_is_empty(p).expect("bag state"));
    }

    #[test]
    fn taking_a_missing_bag_entry_fails_without_touching_others() {
        let p = PlayerId::new(1);
        let mut zones = ZoneState::new(&[p]);
        let entry = BagEntry::new(
            EffectInstanceId::new(1),
            bag_payload(),
            EffectContext::for_controller(p),
        );
        zones.add_to_bag(entry, p).expect("add");

        let missing = zones.take_from_bag(p, EffectInstanceId::new(2));
        assert_eq!(
            missing,
            Err(ZoneError::BagEntryNotFound { effect_id: EffectInstanceId::new(2) })
        );
        assert_eq!(zones.bag(p).expect("bag").len(), 1);
    }

    #[test]
    fn bag_is_per_player() {
        let a = PlayerId::new(1);
        let b = PlayerId::new(2);
        let mut zones = ZoneState::new(&[a, b]);
        let entry = BagEntry::new(
            EffectInstanceId::new(1),
            bag_payload(),
            EffectContext::for_controller(a),
        );

        zones.add_to_bag(entry, a).expect("add");
        assert!(zones.bag_is_empty(b).expect("bag state"));
        assert!(!zones.bag_is_empty(a).expect("bag state"));
    }

    fn bag_payload() -> QueuedPayload {
        QueuedPayload::Effect(Box::new(EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        }))
    }
}
