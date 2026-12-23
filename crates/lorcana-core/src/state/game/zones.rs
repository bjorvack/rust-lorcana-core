//! Zone movement and deck operations: moving cards, objects and stacks,
//! deck access, visibility, and the atomic [`ZoneTransition`] application.

use crate::expression::values::Zone;

use crate::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};
use crate::state::stack::StackEntry;
use crate::state::zone::Visibility;

use super::{CardInstance, GameState, GameStateError, ZoneLocation, ZoneTransition};

impl GameState {
    /// Moves a card instance to `destination`.
    ///
    /// `controller` is required when moving into [`Zone::Play`]; it is ignored
    /// for other zones. If `instance_id` is the top card of a multi-card stack
    /// in play, the whole stack moves atomically.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] for unknown cards, illegal moves, or stack
    /// extraction.
    pub fn move_card(
        &mut self,
        instance_id: CardInstanceId,
        destination: Zone,
        destination_owner: PlayerId,
        visibility: Visibility,
        controller: Option<PlayerId>,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.move_card_in_place(
            instance_id,
            destination,
            destination_owner,
            visibility,
            controller,
        )?;
        *self = candidate;
        Ok(())
    }

    /// In-place version of [`GameState::move_card`] used inside atomic
    /// batches and turn-action processes; callers must guarantee atomicity.
    pub(crate) fn move_card_in_place(
        &mut self,
        instance_id: CardInstanceId,
        destination: Zone,
        destination_owner: PlayerId,
        visibility: Visibility,
        controller: Option<PlayerId>,
    ) -> Result<(), GameStateError> {
        let current = {
            let instance =
                self.instances.get(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
            instance.location.ok_or(GameStateError::NotInZone(instance_id))?
        };

        if current.zone == Zone::Play {
            let object_id = self
                .object_for_instance(instance_id)
                .ok_or(GameStateError::UnknownCard(instance_id))?;
            let object =
                self.objects.get(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;

            if object.stack.depth() > 1 {
                return self.move_object_in_place(
                    object_id,
                    destination,
                    destination_owner,
                    visibility,
                );
            }

            let object = self.take_object_for_instance(instance_id)?;
            self.cleanup_object_abilities(&object);
            self.cleanup_object_gained_effects(object.id);
            self.cleanup_object_location_relations(&object);
        } else {
            self.zones.remove_card_from_zone(instance_id, current.zone, current.owner)?;
            if current.zone == Zone::Inkwell {
                // Leaving the inkwell ends the card's role as ink; a card
                // that returns later enters ready (CR 7.5.2).
                self.resources.exerted_ink.remove(&instance_id);
            }
        }

        let instance =
            self.instances.get_mut(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.location = None;

        self.place_instance(instance_id, destination, destination_owner, visibility, controller)
    }

    pub(super) fn can_see_face(viewer: PlayerId, instance: &CardInstance) -> bool {
        match instance.visibility {
            Visibility::FaceUp | Visibility::Revealed => true,
            Visibility::PrivatelyKnown(p) => p == viewer,
            // A deck is count-only knowledge even to its owner (CR 7.2.2);
            // its faces stay redacted unless a look effect set the
            // instance's visibility above. A hand's faces stay owner-known.
            Visibility::FaceDown => {
                instance.location.map(|l| l.zone) == Some(Zone::Hand) && instance.owner == viewer
            }
        }
    }

    /// Moves an entire in-play stack out of play.
    ///
    /// All cards in the stack go to `destination` with `visibility`. This is the
    /// default stack move; use [`GameState::extract_top_card`] to remove only
    /// the top card instead.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the object does not exist, `destination`
    /// is [`Zone::Play`], or a card cannot be placed.
    pub fn move_object(
        &mut self,
        object_id: ObjectInstanceId,
        destination: Zone,
        destination_owner: PlayerId,
        visibility: Visibility,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.move_object_in_place(object_id, destination, destination_owner, visibility)?;
        *self = candidate;
        Ok(())
    }

    /// In-place version of [`GameState::move_object`] used inside atomic
    /// batches; callers must guarantee atomicity.
    fn move_object_in_place(
        &mut self,
        object_id: ObjectInstanceId,
        destination: Zone,
        destination_owner: PlayerId,
        visibility: Visibility,
    ) -> Result<(), GameStateError> {
        if destination == Zone::Play {
            return Err(GameStateError::InvalidMove(
                "move_object cannot target Play; use shift or extract",
            ));
        }

        let object =
            self.objects.remove(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        self.zones.remove_from_play(object_id)?;
        self.cleanup_object_abilities(&object);
        self.cleanup_object_gained_effects(object_id);
        self.cleanup_object_location_relations(&object);

        for entry in object.stack.entries() {
            let instance_id = entry.instance_id;
            let instance = self
                .instances
                .get_mut(&instance_id)
                .ok_or(GameStateError::UnknownCard(instance_id))?;
            instance.location = None;

            let visibility =
                if destination == Zone::Inkwell { Visibility::FaceDown } else { visibility };
            self.place_instance(instance_id, destination, destination_owner, visibility, None)?;
        }
        Ok(())
    }

    /// Explicitly extracts the top card of a stack and moves it elsewhere.
    ///
    /// If the stack becomes empty it is removed from play. If `destination` is
    /// [`Zone::Play`] a new object is created for the extracted card.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the object does not exist, is empty, or
    /// the extracted card cannot be placed.
    pub fn extract_top_card(
        &mut self,
        object_id: ObjectInstanceId,
        destination: Zone,
        destination_owner: PlayerId,
        visibility: Visibility,
        controller: Option<PlayerId>,
    ) -> Result<CardInstanceId, GameStateError> {
        let mut candidate = self.clone();
        let extracted = candidate.extract_top_card_in_place(
            object_id,
            destination,
            destination_owner,
            visibility,
            controller,
        )?;
        *self = candidate;
        Ok(extracted)
    }

    /// In-place version of [`GameState::extract_top_card`] used inside atomic
    /// batches; callers must guarantee atomicity.
    fn extract_top_card_in_place(
        &mut self,
        object_id: ObjectInstanceId,
        destination: Zone,
        destination_owner: PlayerId,
        visibility: Visibility,
        controller: Option<PlayerId>,
    ) -> Result<CardInstanceId, GameStateError> {
        let (instance_id, became_empty) = {
            let object =
                self.objects.get_mut(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
            let entry = object.stack.pop_top().ok_or(GameStateError::InvalidMove("empty stack"))?;
            (entry.instance_id, object.stack.depth() == 0)
        };

        if became_empty {
            let removed =
                self.objects.remove(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
            self.zones.remove_from_play(object_id)?;
            self.cleanup_object_abilities(&removed);
            self.cleanup_object_gained_effects(object_id);
            self.cleanup_object_location_relations(&removed);
        } else {
            self.refresh_printed_replacements(object_id)?;
        }

        let instance =
            self.instances.get_mut(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.location = None;

        self.place_instance(instance_id, destination, destination_owner, visibility, controller)?;
        Ok(instance_id)
    }

    /// Shifts `instance_id` from its current zone onto `object_id`.
    ///
    /// The shifted card becomes the new top card of the existing object and
    /// inherits the object's ready/exerted and drying state.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the card or object is not found, the
    /// card is already in play, or the source zone removal fails.
    pub fn shift_card_onto_object(
        &mut self,
        object_id: ObjectInstanceId,
        instance_id: CardInstanceId,
        visibility: Visibility,
        controller: PlayerId,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.shift_card_onto_object_in_place(
            object_id,
            instance_id,
            visibility,
            controller,
        )?;
        *self = candidate;
        Ok(())
    }

    /// In-place version of [`GameState::shift_card_onto_object`]; validates
    /// everything before the first mutation.
    fn shift_card_onto_object_in_place(
        &mut self,
        object_id: ObjectInstanceId,
        instance_id: CardInstanceId,
        visibility: Visibility,
        controller: PlayerId,
    ) -> Result<(), GameStateError> {
        let instance =
            self.instances.get(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        let location = instance.location.ok_or(GameStateError::NotInZone(instance_id))?;
        if location.zone == Zone::Play {
            return Err(GameStateError::InvalidMove("cannot shift a card that is already in play"));
        }
        if !self.players.contains(controller) {
            return Err(GameStateError::UnknownPlayer(controller));
        }
        if !self.objects.contains_key(&object_id) {
            return Err(GameStateError::UnknownObject(object_id));
        }
        let definition_id = instance.definition_id.clone();
        self.zones.remove_card_from_zone(instance_id, location.zone, location.owner)?;
        if location.zone == Zone::Inkwell {
            self.resources.exerted_ink.remove(&instance_id);
        }

        let object =
            self.objects.get_mut(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        object.stack.push_top(StackEntry::new(instance_id, visibility, definition_id));
        object.controller = controller;

        let instance =
            self.instances.get_mut(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.controller = controller;
        instance.location = Some(ZoneLocation { zone: Zone::Play, owner: controller });
        instance.visibility = visibility;
        self.refresh_printed_replacements(object_id)?;
        Ok(())
    }

    /// The top card of `player`'s deck, without moving it.
    ///
    /// The end of the deck zone's list is the top of the deck.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` has no zones.
    pub fn deck_top(&self, player: PlayerId) -> Result<Option<CardInstanceId>, GameStateError> {
        Ok(self.zones.cards_in_zone(Zone::Deck, player)?.last().copied())
    }

    /// Draws the top card of `player`'s deck into their hand.
    ///
    /// Returns `Ok(None)` when the deck is empty; drawing from an empty deck
    /// is a legal recorded outcome, not an error. This primitive moves the
    /// card only; the resolver records the draw event with its provenance.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the move fails; the state is left
    /// unchanged.
    pub fn draw_from_deck(
        &mut self,
        player: PlayerId,
    ) -> Result<Option<CardInstanceId>, GameStateError> {
        let Some(top) = self.deck_top(player)? else { return Ok(None) };
        let mut candidate = self.clone();
        candidate.move_card_in_place(top, Zone::Hand, player, Visibility::FaceDown, None)?;
        *self = candidate;
        Ok(Some(top))
    }

    /// Shuffles `player`'s deck with the seeded RNG.
    ///
    /// The RNG state advances deterministically, so the same seed and command
    /// sequence reproduce the same deck order during replay.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when `player` has no zones; the state is
    /// left unchanged.
    pub fn shuffle_deck(&mut self, player: PlayerId) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        let mut rng = candidate.rng.clone();
        candidate.zones.shuffle_deck(player, &mut rng)?;
        candidate.rng = rng;
        *self = candidate;
        Ok(())
    }

    /// Sets a card's visibility without moving it.
    ///
    /// For a card in a stack the stack entry's visibility is updated too, so
    /// in-play status (a facedown object is not in play) and views stay
    /// consistent.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownCard`] when the card does not exist.
    /// A failed call leaves the state unchanged.
    pub fn set_visibility(
        &mut self,
        instance_id: CardInstanceId,
        visibility: Visibility,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        let instance = candidate
            .instances
            .get_mut(&instance_id)
            .ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.visibility = visibility;
        if let Some(object_id) = candidate.object_for_instance(instance_id) {
            let object = candidate
                .objects
                .get_mut(&object_id)
                .ok_or(GameStateError::UnknownObject(object_id))?;
            if let Some(entry) =
                object.stack.entries_mut().iter_mut().find(|e| e.instance_id == instance_id)
            {
                entry.visibility = visibility;
            }
        }
        *self = candidate;
        Ok(())
    }

    /// Reveals a card without moving it: publicly when `viewer` is `None`,
    /// otherwise only to that player (CR 7.1 visibility).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownCard`] when the card does not exist.
    pub fn reveal(
        &mut self,
        instance_id: CardInstanceId,
        viewer: Option<PlayerId>,
    ) -> Result<(), GameStateError> {
        let visibility = match viewer {
            None => Visibility::Revealed,
            Some(viewer) => Visibility::PrivatelyKnown(viewer),
        };
        self.set_visibility(instance_id, visibility)
    }

    /// Whether `name` is part of any loaded definition's namespace: a main
    /// name or an additional matching name.
    #[must_use]
    pub fn known_card_name(&self, name: &str) -> bool {
        self.definitions.values().any(|definition| definition.name.matches_any_name(name))
    }

    /// Applies a single transition for [`super::ZoneTransitionBatch`].
    pub(super) fn apply_transition(
        &mut self,
        transition: &ZoneTransition,
    ) -> Result<(), GameStateError> {
        match transition {
            ZoneTransition::MoveObject {
                object_id,
                destination,
                destination_owner,
                visibility,
            } => {
                self.move_object_in_place(*object_id, *destination, *destination_owner, *visibility)
            }
            ZoneTransition::MoveCard {
                instance_id,
                destination,
                destination_owner,
                visibility,
                controller,
            } => self.move_card_in_place(
                *instance_id,
                *destination,
                *destination_owner,
                *visibility,
                *controller,
            ),
            ZoneTransition::ExtractTop {
                object_id,
                destination,
                destination_owner,
                visibility,
                controller,
            } => {
                self.extract_top_card_in_place(
                    *object_id,
                    *destination,
                    *destination_owner,
                    *visibility,
                    *controller,
                )?;
                Ok(())
            }
        }
    }
}
