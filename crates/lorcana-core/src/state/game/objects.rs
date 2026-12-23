//! Card instance, object, and ability-instance lifecycle: creation,
//! placement, lookup, cleanup, and exert/ready state.

use crate::expression::ability::AbilityId;
use crate::expression::values::{Duration, Zone};
use crate::schema::{CardDefinitionId, CardKind};

use crate::state::id::{
    AbilityInstanceId, CardInstanceId, EffectInstanceId, ObjectInstanceId, PlayerId,
};
use crate::state::stack::{Object, StackEntry};
use crate::state::zone::Visibility;

use super::{AbilityInstance, CardInstance, GameState, GameStateError, ZoneLocation};

impl GameState {
    /// Creates a card instance and returns its physical identity.
    ///
    /// The instance is not in any zone until [`GameState::place_card`] is
    /// called.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `owner` is not in the
    /// game, or [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_instance(
        &mut self,
        definition_id: CardDefinitionId,
        owner: PlayerId,
    ) -> Result<CardInstanceId, GameStateError> {
        if !self.players.contains(owner) {
            return Err(GameStateError::UnknownPlayer(owner));
        }
        let id = self.id_gens.card.next_id()?;
        let instance = CardInstance::new(definition_id, owner);
        self.instances.insert(id, instance);
        Ok(id)
    }

    /// Places an instance that is not currently in any zone.
    ///
    /// `controller` is required when `zone` is [`Zone::Play`].
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the card is already in a zone, the
    /// player is unknown, or the zone move is otherwise illegal.
    pub fn place_card(
        &mut self,
        instance_id: CardInstanceId,
        zone: Zone,
        zone_owner: PlayerId,
        visibility: Visibility,
        controller: Option<PlayerId>,
    ) -> Result<(), GameStateError> {
        {
            let instance =
                self.instances.get(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
            if instance.location.is_some() {
                return Err(GameStateError::InvalidMove(
                    "card is already in a zone; use move_card",
                ));
            }
        }
        let mut candidate = self.clone();
        candidate.place_instance(instance_id, zone, zone_owner, visibility, controller)?;
        *self = candidate;
        Ok(())
    }

    /// Places a card instance that is not currently in any zone.
    pub(super) fn place_instance(
        &mut self,
        instance_id: CardInstanceId,
        destination: Zone,
        destination_owner: PlayerId,
        visibility: Visibility,
        controller: Option<PlayerId>,
    ) -> Result<(), GameStateError> {
        let instance =
            self.instances.get(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;

        if destination == Zone::Play {
            let Some(controller) = controller else {
                return Err(GameStateError::InvalidMove(
                    "controller is required when moving into play",
                ));
            };
            if !self.players.contains(controller) {
                return Err(GameStateError::UnknownPlayer(controller));
            }
            let object_id = self.id_gens.object.next_id()?;
            let entry = StackEntry::new(instance_id, visibility, instance.definition_id.clone());
            let object = Object::new(object_id, controller, entry, true);
            self.objects.insert(object_id, object);
            self.zones.add_to_play(object_id);

            let instance = self
                .instances
                .get_mut(&instance_id)
                .ok_or(GameStateError::UnknownCard(instance_id))?;
            instance.controller = controller;
            instance.location = Some(ZoneLocation { zone: Zone::Play, owner: controller });
            instance.visibility = visibility;
            self.refresh_printed_replacements(object_id)?;
            return Ok(());
        }

        self.zones.add_card_to_zone(instance_id, destination, destination_owner)?;
        if destination == Zone::Inkwell {
            // Ink enters facedown and ready (CR 7.5.2).
            self.resources.exerted_ink.remove(&instance_id);
        }

        let instance =
            self.instances.get_mut(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.controller = instance.owner;
        instance.location = Some(ZoneLocation { zone: destination, owner: destination_owner });
        instance.visibility =
            if destination == Zone::Inkwell { Visibility::FaceDown } else { visibility };
        Ok(())
    }

    /// Finds the object that contains `instance_id`.
    #[must_use]
    pub fn object_for_instance(&self, instance_id: CardInstanceId) -> Option<ObjectInstanceId> {
        self.objects.iter().find_map(|(object_id, object)| {
            if object.stack.entries().iter().any(|entry| entry.instance_id == instance_id) {
                Some(*object_id)
            } else {
                None
            }
        })
    }

    /// Removes the singleton object containing `instance_id`.
    pub(super) fn take_object_for_instance(
        &mut self,
        instance_id: CardInstanceId,
    ) -> Result<Object, GameStateError> {
        let object_id = self
            .object_for_instance(instance_id)
            .ok_or(GameStateError::UnknownCard(instance_id))?;
        let object =
            self.objects.remove(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        self.zones.remove_from_play(object_id)?;

        if object.stack.depth() != 1 {
            // Put the object back so the state is unchanged.
            self.objects.insert(object_id, object);
            self.zones.add_to_play(object_id);
            return Err(GameStateError::InvalidMove(
                "card is part of a stack; use object move or extraction",
            ));
        }

        Ok(object)
    }

    /// Clears the character-to-location relation when an object leaves play:
    /// the departing character is no longer at any location, and characters
    /// at a departing location remain in play but are no longer at a location
    /// (CR 5.6.6).
    pub(super) fn cleanup_object_location_relations(&mut self, object: &Object) {
        let leaving = object.id;
        if let Some(character) = self.objects.get_mut(&leaving) {
            character.at_location = None;
        }
        for candidate in self.objects.values_mut() {
            if candidate.at_location == Some(leaving) {
                candidate.at_location = None;
            }
        }
    }

    /// Records that `character` is at `location` (CR 4.7.4). Both objects
    /// must be in play with the printed kinds, and the relation is only ever
    /// stored on character objects.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when an object is unknown or the relation
    /// does not describe a character at a location.
    pub fn set_character_location(
        &mut self,
        character: ObjectInstanceId,
        location: ObjectInstanceId,
    ) -> Result<(), GameStateError> {
        let character_object =
            self.objects.get(&character).ok_or(GameStateError::UnknownObject(character))?;
        let location_object =
            self.objects.get(&location).ok_or(GameStateError::UnknownObject(location))?;
        if !self.object_is_kind(character_object, |kind| matches!(kind, CardKind::Character { .. }))
        {
            return Err(GameStateError::InvalidMove("only characters can be at a location"));
        }
        if !location_object.is_in_play()
            || !self
                .object_is_kind(location_object, |kind| matches!(kind, CardKind::Location { .. }))
        {
            return Err(GameStateError::InvalidMove("characters can be at in-play locations only"));
        }
        // The checks above proved the object exists, but the borrow
        // checker still needs an explicit lookup for the mutation.
        match self.objects.get_mut(&character) {
            Some(object) => {
                object.at_location = Some(location);
                Ok(())
            }
            None => Err(GameStateError::UnknownObject(character)),
        }
    }

    fn object_is_kind(&self, object: &Object, predicate: impl FnOnce(&CardKind) -> bool) -> bool {
        object
            .top_instance()
            .and_then(|id| self.instances.get(&id))
            .and_then(|instance| self.definitions.get(&instance.definition_id))
            .is_some_and(|definition| predicate(&definition.kind))
    }

    /// The in-play character objects currently at `location`, in object-ID
    /// order (CR 5.6.6).
    #[must_use]
    pub fn characters_at_location(&self, location: ObjectInstanceId) -> Vec<ObjectInstanceId> {
        self.objects
            .iter()
            .filter(|(_, object)| object.at_location == Some(location))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Removes all ability instances tied to an object, except granted
    /// instances: a granted ability's trigger must still see its bearer's
    /// banishment after the object left play, so granted instances are
    /// swept with their expired grant effect instead.
    pub(super) fn cleanup_object_abilities(&mut self, object: &Object) {
        for ability_id in &object.abilities {
            if self
                .ability_instances
                .get(ability_id)
                .is_some_and(|instance| instance.granted.is_some())
            {
                continue;
            }
            self.ability_instances.remove(ability_id);
            // Receipts die with their ability instance so storage stays
            // bounded by live abilities.
            self.usage_receipts.remove(&crate::state::context::UsageKey::Ability(*ability_id));
        }
    }

    /// Removes gained effects targeting an object that left play, plus
    /// replacements whose source lifetime ended. Generated replacements with
    /// an independent duration may outlive their source.
    pub(super) fn cleanup_object_gained_effects(&mut self, object_id: ObjectInstanceId) {
        self.modifier_registry.characteristic.retain(|_, modifier| modifier.target != object_id);
        self.modifier_registry.rule.retain(|_, modifier| modifier.target != object_id);
        self.modifier_registry.keyword_grants.retain(|_, grant| grant.target != object_id);
        self.durations.replacements.retain(|_, replacement| {
            !(replacement.source == Some(object_id)
                && (replacement.from_printed_ability
                    || replacement.duration == Duration::IndefiniteWhileSourceInPlay))
        });
    }

    /// Finds the ability instance for `ability_id` on `source`, creating it
    /// if the object carries none yet, so usage receipts stay stable across
    /// trigger occurrences.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `source` is not in play,
    /// or [`GameStateError::Id`] when identifiers are exhausted.
    pub fn ability_instance_for(
        &mut self,
        source: ObjectInstanceId,
        ability_id: AbilityId,
        controller: PlayerId,
    ) -> Result<AbilityInstanceId, GameStateError> {
        if let Some(object) = self.objects.get(&source) {
            if let Some(&existing) = object.abilities.iter().find(|&&id| {
                self.ability_instances.get(&id).is_some_and(|a| a.ability_id == ability_id)
            }) {
                return Ok(existing);
            }
        }
        self.create_ability_instance(source, ability_id, controller)
    }

    /// Finds or creates the ability instance for a leaves-play trigger
    /// whose source object has just left play. The object identity still
    /// keys usage receipts even though the object itself is gone, which is
    /// what CR 1.8.2 leaves-play checks require.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn leaves_play_ability_instance(
        &mut self,
        source: ObjectInstanceId,
        ability_id: AbilityId,
        controller: PlayerId,
    ) -> Result<AbilityInstanceId, GameStateError> {
        if let Some((&existing, _)) = self
            .ability_instances
            .iter()
            .find(|(_, instance)| instance.source == source && instance.ability_id == ability_id)
        {
            return Ok(existing);
        }
        let id = self.id_gens.ability.next_id()?;
        let instance = AbilityInstance {
            id,
            source,
            ability_id,
            controller,
            granted: None,
            grant_effect: None,
        };
        self.ability_instances.insert(id, instance);
        Ok(id)
    }

    /// Creates an ability instance carrying a granted complete ability,
    /// anchored to the generated effect that tracks the grant's duration.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `source` is not in play,
    /// or [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_granted_ability_instance(
        &mut self,
        source: ObjectInstanceId,
        ability_id: AbilityId,
        payload: crate::expression::ability::AbilityExpr,
        controller: PlayerId,
        grant_effect: EffectInstanceId,
    ) -> Result<AbilityInstanceId, GameStateError> {
        if !self.objects.contains_key(&source) {
            return Err(GameStateError::UnknownObject(source));
        }
        let id = self.id_gens.ability.next_id()?;
        let instance = AbilityInstance {
            id,
            source,
            ability_id,
            controller,
            granted: Some(payload),
            grant_effect: Some(grant_effect),
        };
        self.ability_instances.insert(id, instance);
        if let Some(object) = self.objects.get_mut(&source) {
            object.abilities.push(id);
        }
        Ok(id)
    }

    /// Creates an ability instance on an in-play object.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `source` is not in play,
    /// or [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_ability_instance(
        &mut self,
        source: ObjectInstanceId,
        ability_id: AbilityId,
        controller: PlayerId,
    ) -> Result<AbilityInstanceId, GameStateError> {
        if !self.objects.contains_key(&source) {
            return Err(GameStateError::UnknownObject(source));
        }
        let id = self.id_gens.ability.next_id()?;
        let instance = AbilityInstance {
            id,
            source,
            ability_id,
            controller,
            granted: None,
            grant_effect: None,
        };
        self.ability_instances.insert(id, instance);
        if let Some(object) = self.objects.get_mut(&source) {
            object.abilities.push(id);
        }
        Ok(id)
    }

    /// Returns the ready ink cards of `player`, in inkwell order.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` has no zones.
    pub fn ready_ink_cards(
        &self,
        player: PlayerId,
    ) -> Result<impl Iterator<Item = CardInstanceId> + '_, GameStateError> {
        let inkwell = self.zones.cards_in_zone(Zone::Inkwell, player)?;
        Ok(inkwell.iter().copied().filter(move |id| !self.resources.exerted_ink.contains(id)))
    }

    /// Exerts an in-play object, marking it not ready.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when the object does not
    /// exist. A failed call leaves the state unchanged.
    pub fn exert_object(&mut self, object_id: ObjectInstanceId) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.set_object_ready_in_place(object_id, false)?;
        *self = candidate;
        Ok(())
    }

    /// Readies an exerted in-play object.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when the object does not
    /// exist. A failed call leaves the state unchanged.
    pub fn ready_object(&mut self, object_id: ObjectInstanceId) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.set_object_ready_in_place(object_id, true)?;
        *self = candidate;
        Ok(())
    }

    /// In-place version of [`GameState::exert_object`] and
    /// [`GameState::ready_object`] used inside payment transactions; callers
    /// must guarantee atomicity.
    pub(crate) fn set_object_ready_in_place(
        &mut self,
        object_id: ObjectInstanceId,
        ready: bool,
    ) -> Result<(), GameStateError> {
        let object =
            self.objects.get_mut(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        object.ready = ready;
        Ok(())
    }

    /// Exerts a ready ink card. The card stays in the inkwell and is simply
    /// unavailable as payment until readied again (CR 4.3.2.4).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownCard`] when the card does not exist,
    /// or [`GameStateError::InvalidMove`] when the card is not in an inkwell.
    /// A failed call leaves the state unchanged.
    pub fn exert_ink(&mut self, instance_id: CardInstanceId) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.set_ink_ready_in_place(instance_id, false)?;
        *self = candidate;
        Ok(())
    }

    /// Readies an exerted ink card.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownCard`] when the card does not exist,
    /// or [`GameStateError::InvalidMove`] when the card is not in an inkwell.
    /// A failed call leaves the state unchanged.
    pub fn ready_ink(&mut self, instance_id: CardInstanceId) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.set_ink_ready_in_place(instance_id, true)?;
        *self = candidate;
        Ok(())
    }

    /// In-place version of [`GameState::exert_ink`] and
    /// [`GameState::ready_ink`] used inside payment transactions; callers
    /// must guarantee atomicity.
    pub(crate) fn set_ink_ready_in_place(
        &mut self,
        instance_id: CardInstanceId,
        ready: bool,
    ) -> Result<(), GameStateError> {
        let in_inkwell = self
            .instances
            .get(&instance_id)
            .ok_or(GameStateError::UnknownCard(instance_id))?
            .location
            .is_some_and(|location| location.zone == Zone::Inkwell);
        if !in_inkwell {
            return Err(GameStateError::InvalidMove(
                "ink readiness applies only to cards in an inkwell",
            ));
        }
        if ready {
            self.resources.exerted_ink.remove(&instance_id);
        } else {
            self.resources.exerted_ink.insert(instance_id);
        }
        Ok(())
    }
}
