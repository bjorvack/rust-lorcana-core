//! Event identity and recording, command application and replay, and the
//! per-player view of the state.

use std::collections::{BTreeMap, BTreeSet};

use crate::expression::ability::AbilityId;
use crate::expression::cost::PlayOptionKind;
use crate::expression::keyword::{Keyword, KeywordKind};
use crate::expression::values::{Characteristic, EventKind, Zone};
use crate::schema::{CardDefinition, CardDefinitionId};

use crate::state::events::{
    CardInstanceView, Command, EventCause, EventRecord, GameView, ModifierView, ObjectView,
};
use crate::state::id::{CardInstanceId, EffectInstanceId, EventId, ObjectInstanceId, PlayerId};
use crate::state::modifier::AmountTiming;
use crate::state::payment::PaymentProvenance;
use crate::state::player::Player;

use super::{
    CardInstance, GameState, GameStateError, ZoneLocation, ZoneTransition, ZoneTransitionBatch,
};
use crate::state::Object;

impl GameState {
    /// Issues the next event identifier.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn next_event_id(&mut self) -> Result<EventId, GameStateError> {
        Ok(self.id_gens.event.next_id()?)
    }

    /// Issues the next effect identifier for queued resolution work.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn next_effect_id(&mut self) -> Result<EffectInstanceId, GameStateError> {
        Ok(self.id_gens.effect.next_id()?)
    }

    /// Applies `command` atomically and returns the event identifiers produced.
    ///
    /// The state is cloned before any mutation so a validation or event-recording
    /// failure leaves the original unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the command is illegal or the state
    /// cannot be mutated.
    pub fn apply_command(&mut self, command: &Command) -> Result<Vec<EventId>, GameStateError> {
        let mut candidate = self.clone();
        let event_ids = candidate.execute_command(command)?;
        *self = candidate;
        Ok(event_ids)
    }

    /// Replays `commands` deterministically from `seed` and `players`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] for invalid player lists or illegal commands.
    pub fn replay(
        seed: u64,
        players: &[Player],
        definitions: BTreeMap<CardDefinitionId, CardDefinition>,
        commands: &[Command],
    ) -> Result<GameState, GameStateError> {
        let mut state = GameState::new(seed, players)?;
        state.definitions = std::sync::Arc::new(definitions);
        for command in commands {
            state.apply_command(command)?;
        }
        Ok(state)
    }

    /// Returns a redacted view for `viewer`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `viewer` is not in the
    /// game, or a characteristic, cost, or modifier evaluation error when a
    /// visible object's effective values cannot be computed.
    pub fn view_for(&self, viewer: PlayerId) -> Result<GameView, GameStateError> {
        if !self.players.contains(viewer) {
            return Err(GameStateError::UnknownPlayer(viewer));
        }
        let instances = self.instance_views(viewer);
        let objects = self.object_views(viewer)?;
        let modifiers = self.visible_modifier_views(viewer)?;
        Ok(GameView {
            players: self.players.clone(),
            turn: self.turn.clone(),
            lore: self.resources.lore.clone(),
            instances,
            objects,
            modifiers,
        })
    }

    /// The redacted card-instance views for `viewer`: faces hidden per the
    /// visibility states, inkwell faces per the knowledge tiers, and
    /// exertion as public status.
    fn instance_views(&self, viewer: PlayerId) -> BTreeMap<CardInstanceId, CardInstanceView> {
        let mut instances = BTreeMap::new();
        for (id, instance) in &self.instances {
            let visible = if instance.location.map(|l| l.zone) == Some(Zone::Inkwell) {
                self.can_see_inkwell_face(viewer, *id, instance)
            } else {
                Self::can_see_face(viewer, instance)
            };
            instances.insert(
                *id,
                CardInstanceView {
                    owner: instance.owner,
                    controller: instance.controller,
                    location: instance.location,
                    definition_id: visible.then(|| instance.definition_id.clone()),
                    visibility: instance.visibility,
                    exerted: self.resources.exerted_ink.contains(id),
                },
            );
        }
        instances
    }

    /// The object views for `viewer`: public status for every object, and
    /// effective characteristics and keyword families only where the top
    /// face is visible.
    fn object_views(
        &self,
        viewer: PlayerId,
    ) -> Result<BTreeMap<ObjectInstanceId, ObjectView>, GameStateError> {
        let mut objects = BTreeMap::new();
        for (id, object) in &self.objects {
            let face_visible = object
                .top_instance()
                .and_then(|top| self.instances.get(&top))
                .is_some_and(|instance| Self::can_see_face(viewer, instance));
            let (effective_strength, effective_willpower, effective_lore, effective_cost) =
                if face_visible {
                    let strength = self.effective_characteristic(*id, Characteristic::Strength)?;
                    let willpower =
                        self.effective_characteristic(*id, Characteristic::Willpower)?;
                    let lore = self.effective_characteristic(*id, Characteristic::Lore)?;
                    let cost = self.object_view_cost(object)?;
                    (strength, willpower, lore, cost)
                } else {
                    (0, 0, 0, 0)
                };
            let (printed_keywords, granted_keywords) = if face_visible {
                self.object_view_keywords(*id)?
            } else {
                (Vec::new(), Vec::new())
            };
            objects.insert(
                *id,
                ObjectView {
                    controller: object.controller,
                    ready: object.ready,
                    drying: object.drying,
                    damage: object.damage,
                    top_instance: object.top_instance(),
                    depth: object.stack.depth(),
                    effective_strength,
                    effective_willpower,
                    effective_lore,
                    effective_cost,
                    printed_keywords,
                    granted_keywords,
                    at_location: object.at_location,
                },
            );
        }
        Ok(objects)
    }

    /// The modifier views for `viewer`: modifiers whose target's top face
    /// is visible, with the amount reported.
    fn visible_modifier_views(
        &self,
        viewer: PlayerId,
    ) -> Result<Vec<ModifierView>, GameStateError> {
        let mut modifiers = Vec::new();
        for modifier in self.modifier_registry.characteristic.values() {
            let Some(object) = self.objects.get(&modifier.target) else {
                continue;
            };
            let visible = object
                .stack
                .top()
                .and_then(|entry| self.instances.get(&entry.instance_id))
                .is_some_and(|instance| Self::can_see_face(viewer, instance));
            if !visible {
                continue;
            }
            let amount = match modifier.timing {
                AmountTiming::ResolvedOnce => modifier.resolved_amount,
                // Continuous and historical amounts are evaluated on each
                // query; the target's visibility already gates the whole
                // entry, so the amount is not a hidden leak.
                AmountTiming::Continuous | AmountTiming::Historical => {
                    Some(self.modifier_display_amount(modifier)?)
                }
            };
            modifiers.push(ModifierView {
                target: modifier.target,
                characteristic: modifier.characteristic,
                operation: modifier.operation,
                amount,
            });
        }
        Ok(modifiers)
    }

    /// The cost the object's controller would pay today for its top card
    /// (CR 1.5.4): the printed cost plus applicable payment modifiers and
    /// static adjustments, floored at zero.
    fn object_view_cost(&self, object: &Object) -> Result<i32, GameStateError> {
        let Some(top) = object.top_instance() else { return Ok(0) };
        let Some(instance) = self.instances.get(&top) else {
            return Err(GameStateError::UnknownCard(top));
        };
        let definition = self
            .definitions
            .get(&instance.definition_id)
            .ok_or_else(|| GameStateError::UnknownDefinition(instance.definition_id.clone()))?;
        self.quoted_cost(object.controller, top, definition)
    }

    /// The keyword families of the object's top card, split into printed
    /// (definition) and granted (active effect grants and continuous
    /// statics). A family granted on top of a printed copy reports only as
    /// printed.
    fn object_view_keywords(
        &self,
        object_id: ObjectInstanceId,
    ) -> Result<(Vec<KeywordKind>, Vec<KeywordKind>), GameStateError> {
        let object =
            self.objects.get(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        let mut printed = BTreeSet::new();
        if let Some(top) = object.top_instance() {
            if let Some(instance) = self.instances.get(&top) {
                if let Some(definition) = self.definitions.get(&instance.definition_id) {
                    printed.extend(definition.keywords.iter().map(Keyword::kind));
                }
            }
        }
        let mut granted: Vec<KeywordKind> = self
            .effect_keyword_families(object_id)?
            .into_iter()
            .filter(|kind| !printed.contains(kind))
            .collect();
        granted.sort_unstable();
        Ok((printed.into_iter().collect(), granted))
    }

    /// Whether `viewer` may know the face of the inkwell card `id`.
    ///
    /// Inkwell knowledge follows the CR tiers: a card inked by the turn
    /// action is public (CR 4.2.1.1); a card an effect put into the inkwell
    /// from a hand stays known to that hand's owner (CR 4.2.3.2); a card
    /// inked from another zone is known only to viewers who saw it in that
    /// source zone (CR 7.5.6). Look effects keep working through the
    /// instance's own visibility state. A card with no recorded ink event
    /// is anonymous to everyone: no query path performs a free look at
    /// inkwell faces (CR 7.5.4).
    fn can_see_inkwell_face(
        &self,
        viewer: PlayerId,
        id: CardInstanceId,
        instance: &CardInstance,
    ) -> bool {
        if Self::can_see_face(viewer, instance) {
            return true;
        }
        // The card's most recent entry into the inkwell: the turn action
        // records an InkedCard event; effect-initiated moves record
        // CardMoved (or CardLeftPlay when leaving play) with an inkwell
        // destination.
        let Some(event) = self.events.log.iter().rev().find(|event| {
            event.destination.as_ref().is_some_and(|dest| dest.zone == Zone::Inkwell)
                && event.affected_cards.contains(&id)
        }) else {
            return false;
        };
        match event.cause {
            // The turn action's ink is announced openly (CR 4.2.1.1).
            EventCause::Command => true,
            // An effect's ink keeps the source-zone knowledge (CR 4.2.3.2,
            // CR 7.5.6): a hand's owner keeps knowing their own card; a
            // public source zone was seen by everyone; a deck or unknown
            // origin was seen by nobody.
            EventCause::Ability | EventCause::Replacement => match &event.origin {
                Some(ZoneLocation { zone: Zone::Hand, owner }) => viewer == *owner,
                Some(ZoneLocation { zone: Zone::Play | Zone::Discard | Zone::Bag, .. }) => true,
                _ => false,
            },
            // No rule ink exists; unknown provenance stays hidden.
            EventCause::Rule => false,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn execute_command(&mut self, command: &Command) -> Result<Vec<EventId>, GameStateError> {
        match command {
            Command::CreateInstance { definition_id, owner } => {
                self.create_instance(definition_id.clone(), *owner)?;
                Ok(Vec::new())
            }
            Command::PlaceCard { instance_id, zone, zone_owner, visibility, controller } => {
                self.place_card(*instance_id, *zone, *zone_owner, *visibility, *controller)?;
                Ok(Vec::new())
            }
            Command::MoveCard {
                instance_id,
                destination,
                destination_owner,
                visibility,
                controller,
            } => {
                let origin = self
                    .instances
                    .get(instance_id)
                    .ok_or(GameStateError::UnknownCard(*instance_id))?
                    .location;
                // A departure from play names the departed object, matching
                // whole-object moves, so a leaving card's abilities stay
                // findable after the move (CR 1.8.2 scan).
                let departed = if origin.map(|l| l.zone) == Some(Zone::Play) {
                    self.object_for_instance(*instance_id)
                } else {
                    None
                };
                let mut affected = vec![*instance_id];
                let mut event_controller = self
                    .instances
                    .get(instance_id)
                    .ok_or(GameStateError::UnknownCard(*instance_id))?
                    .controller;
                if let Some(ZoneLocation { zone: Zone::Play, .. }) = origin {
                    if let Some(object_id) = self.object_for_instance(*instance_id) {
                        if let Some(object) = self.objects.get(&object_id) {
                            affected =
                                object.stack.entries().iter().map(|e| e.instance_id).collect();
                            event_controller = object.controller;
                        }
                    }
                }
                let mut batch = ZoneTransitionBatch::new();
                batch.push(ZoneTransition::MoveCard {
                    instance_id: *instance_id,
                    destination: *destination,
                    destination_owner: *destination_owner,
                    visibility: *visibility,
                    controller: *controller,
                });
                batch.apply(self)?;
                // Kinds follow the destination for now; distinguishing game
                // actions such as banishing from plain moves is deferred to
                // the turn-action layer, which knows why the move happened.
                let kind = match destination {
                    Zone::Play => EventKind::PlayedCard,
                    Zone::Inkwell => EventKind::InkedCard,
                    _ => EventKind::CardLeftPlay,
                };
                // A play's event provenance names the in-play object created
                // for the card, so triggers match event-time data even after
                // the card later leaves play; a departure names the departed
                // object.
                let event_source = if *destination == Zone::Play {
                    self.object_for_instance(*instance_id)
                } else {
                    departed
                };
                // A card entering play is controlled by its new controller at
                // event time; departures keep the pre-move controller for
                // last-known information.
                let event_controller = match destination {
                    Zone::Play => controller.unwrap_or(event_controller),
                    _ => event_controller,
                };
                let event_id = self.record_event(
                    kind,
                    event_source,
                    EventCause::Command,
                    event_controller,
                    affected,
                    Vec::new(),
                    origin,
                    Some(ZoneLocation { zone: *destination, owner: *destination_owner }),
                    None,
                    None,
                    None,
                )?;
                Ok(vec![event_id])
            }
            Command::MoveObject { object_id, destination, destination_owner, visibility } => {
                let object = self
                    .objects
                    .get(object_id)
                    .cloned()
                    .ok_or(GameStateError::UnknownObject(*object_id))?;
                let affected: Vec<CardInstanceId> =
                    object.stack.entries().iter().map(|e| e.instance_id).collect();
                let origin = Some(ZoneLocation { zone: Zone::Play, owner: object.controller });
                let mut batch = ZoneTransitionBatch::new();
                batch.push(ZoneTransition::MoveObject {
                    object_id: *object_id,
                    destination: *destination,
                    destination_owner: *destination_owner,
                    visibility: *visibility,
                });
                batch.apply(self)?;
                let event_id = self.record_event(
                    EventKind::CardLeftPlay,
                    Some(*object_id),
                    EventCause::Command,
                    object.controller,
                    affected,
                    Vec::new(),
                    origin,
                    Some(ZoneLocation { zone: *destination, owner: *destination_owner }),
                    None,
                    None,
                    None,
                )?;
                Ok(vec![event_id])
            }
            Command::ExtractTop {
                object_id,
                destination,
                destination_owner,
                visibility,
                controller,
            } => {
                let object = self
                    .objects
                    .get(object_id)
                    .cloned()
                    .ok_or(GameStateError::UnknownObject(*object_id))?;
                let Some(top) = object.stack.top() else {
                    return Err(GameStateError::InvalidMove("empty stack"));
                };
                let affected = vec![top.instance_id];
                let origin = Some(ZoneLocation { zone: Zone::Play, owner: object.controller });
                let mut batch = ZoneTransitionBatch::new();
                batch.push(ZoneTransition::ExtractTop {
                    object_id: *object_id,
                    destination: *destination,
                    destination_owner: *destination_owner,
                    visibility: *visibility,
                    controller: *controller,
                });
                batch.apply(self)?;
                let kind = match destination {
                    Zone::Play => EventKind::PlayedCard,
                    Zone::Inkwell => EventKind::InkedCard,
                    _ => EventKind::CardLeftPlay,
                };
                let event_controller = match destination {
                    Zone::Play => controller.unwrap_or(object.controller),
                    _ => object.controller,
                };
                let event_id = self.record_event(
                    kind,
                    Some(*object_id),
                    EventCause::Command,
                    event_controller,
                    affected,
                    Vec::new(),
                    origin,
                    Some(ZoneLocation { zone: *destination, owner: *destination_owner }),
                    None,
                    None,
                    None,
                )?;
                Ok(vec![event_id])
            }
            Command::AdvanceTurn => {
                let event_id = self.advance_turn()?;
                Ok(vec![event_id])
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_event(
        &mut self,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        cause: EventCause,
        controller: PlayerId,
        affected_cards: Vec<CardInstanceId>,
        affected_players: Vec<PlayerId>,
        origin: Option<ZoneLocation>,
        destination: Option<ZoneLocation>,
        ability: Option<AbilityId>,
        effect: Option<EffectInstanceId>,
        payment: Option<PaymentProvenance>,
    ) -> Result<EventId, GameStateError> {
        self.record_event_with_amount(
            kind,
            source,
            cause,
            controller,
            affected_cards,
            affected_players,
            origin,
            destination,
            ability,
            effect,
            payment,
            None,
        )
    }

    /// Records an event carrying a damage amount (CR 1.9): the amount a
    /// [`EventKind::DamageDealt`] event applied before Resist, so a
    /// "the same amount of damage" trigger can read it back.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_event_with_amount(
        &mut self,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        cause: EventCause,
        controller: PlayerId,
        affected_cards: Vec<CardInstanceId>,
        affected_players: Vec<PlayerId>,
        origin: Option<ZoneLocation>,
        destination: Option<ZoneLocation>,
        ability: Option<AbilityId>,
        effect: Option<EffectInstanceId>,
        payment: Option<PaymentProvenance>,
        amount: Option<u32>,
    ) -> Result<EventId, GameStateError> {
        self.record_event_parts(
            kind,
            source,
            cause,
            controller,
            affected_cards,
            affected_players,
            origin,
            destination,
            ability,
            effect,
            payment,
            None,
            None,
            Vec::new(),
            None,
            None,
            amount,
        )
    }

    /// Records a challenge damage deal carrying both the pre-Resist dealt
    /// amount and the banisher/victim-role provenance (CR 4.6.6), so a
    /// "whenever this character deals damage to another character in a
    /// challenge" trigger can attribute the deal and a "the same amount"
    /// copy can read it back.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_event_with_amount_and_challenge(
        &mut self,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        cause: EventCause,
        controller: PlayerId,
        affected_cards: Vec<CardInstanceId>,
        affected_players: Vec<PlayerId>,
        origin: Option<ZoneLocation>,
        destination: Option<ZoneLocation>,
        ability: Option<AbilityId>,
        effect: Option<EffectInstanceId>,
        payment: Option<PaymentProvenance>,
        challenge: Option<crate::state::events::ChallengeDamageMark>,
        amount: Option<u32>,
    ) -> Result<EventId, GameStateError> {
        self.record_event_parts(
            kind,
            source,
            cause,
            controller,
            affected_cards,
            affected_players,
            origin,
            destination,
            ability,
            effect,
            payment,
            challenge,
            None,
            Vec::new(),
            None,
            None,
            amount,
        )
    }

    /// Records a card play with its announced play option as provenance
    /// (CR 4.3.2.2).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_played_event(
        &mut self,
        source: Option<ObjectInstanceId>,
        cause: EventCause,
        controller: PlayerId,
        affected_cards: Vec<CardInstanceId>,
        origin: Option<ZoneLocation>,
        destination: Option<ZoneLocation>,
        effect: Option<EffectInstanceId>,
        play_option: Option<PlayOptionKind>,
    ) -> Result<EventId, GameStateError> {
        self.record_event_parts(
            EventKind::PlayedCard,
            source,
            cause,
            controller,
            affected_cards,
            Vec::new(),
            origin,
            destination,
            None,
            effect,
            None,
            None,
            play_option,
            Vec::new(),
            None,
            None,
            None,
        )
    }

    /// Records a banishment with its subject's effective keyword snapshot
    /// and the location the subject was at (CR 5.6.6): the subject's
    /// object dissolves when it leaves play, so a "while here" trigger
    /// reads the banished character's location from this snapshot.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_event_with_banishment_details(
        &mut self,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        cause: EventCause,
        controller: PlayerId,
        affected_cards: Vec<CardInstanceId>,
        challenge: Option<crate::state::events::ChallengeDamageMark>,
        subject_keywords: Vec<KeywordKind>,
        subject_at_location: Option<ObjectInstanceId>,
    ) -> Result<EventId, GameStateError> {
        self.record_event_parts(
            kind,
            source,
            cause,
            controller,
            affected_cards,
            Vec::new(),
            None,
            None,
            None,
            None,
            None,
            challenge,
            None,
            subject_keywords,
            subject_at_location,
            None,
            None,
        )
    }

    /// Records a character's move to a location, carrying the destination
    /// object as provenance (CR 4.7.4).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_location_move_event(
        &mut self,
        character: ObjectInstanceId,
        location: ObjectInstanceId,
        cause: EventCause,
        controller: PlayerId,
        character_card: CardInstanceId,
        location_card: CardInstanceId,
        payment: Option<PaymentProvenance>,
    ) -> Result<EventId, GameStateError> {
        self.record_event_parts(
            EventKind::CharacterMovedToLocation,
            Some(character),
            cause,
            controller,
            vec![character_card, location_card],
            Vec::new(),
            None,
            None,
            None,
            None,
            payment,
            None,
            None,
            Vec::new(),
            None,
            Some(location),
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn record_event_parts(
        &mut self,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        cause: EventCause,
        controller: PlayerId,
        affected_cards: Vec<CardInstanceId>,
        affected_players: Vec<PlayerId>,
        origin: Option<ZoneLocation>,
        destination: Option<ZoneLocation>,
        ability: Option<AbilityId>,
        effect: Option<EffectInstanceId>,
        payment: Option<PaymentProvenance>,
        challenge: Option<crate::state::events::ChallengeDamageMark>,
        play_option: Option<PlayOptionKind>,
        subject_keywords: Vec<KeywordKind>,
        subject_at_location: Option<ObjectInstanceId>,
        location: Option<ObjectInstanceId>,
        amount: Option<u32>,
    ) -> Result<EventId, GameStateError> {
        let id = self.next_event_id()?;
        self.events.sequence += 1;
        let event = EventRecord {
            id,
            kind,
            source,
            cause,
            controller,
            affected_cards,
            affected_players,
            origin,
            destination,
            ability,
            effect,
            payment,
            play_option,
            challenge,
            subject_keywords,
            subject_at_location,
            location,
            amount,
            turn_number: self.turn.number,
            sequence: self.events.sequence,
        };
        self.events.log.push(event);
        Ok(id)
    }
}
