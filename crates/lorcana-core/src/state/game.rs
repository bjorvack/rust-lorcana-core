//! The game state container and the operations that mutate it.
//!
//! [`GameState`] owns cards, objects, zones, ability instances, and generated
//! effects. Mutations are deterministic and validate before committing; this
//! module does not implement turn actions or the resolution machine.

use std::collections::BTreeMap;
use std::fmt;

use crate::expression::ability::AbilityId;
use crate::expression::values::{
    CardQuery, Characteristic, ConditionExpr, CountSource, Duration, EventKind, EventQuery,
    KindFilter, PlayerRef, Predicate, ReferenceExpr, ValueExpr, Zone,
};
use crate::schema::{CardDefinition, CardDefinitionId, CardKind};

use super::events::{
    CardInstanceView, Command, EventCause, EventRecord, GameView, ModifierView, ObjectView,
};
use super::id::{
    AbilityInstanceId, CardInstanceId, EffectInstanceId, EventId, IdGenerator, ModifierId,
    ObjectInstanceId, PlayerId,
};
use super::modifier::{AmountTiming, ApplicationMode, Modifier, ModifierOperation};
use super::player::{Player, PlayerOrder, PlayerOrderError};
use super::rng::DeterministicRng;
use super::stack::{Object, StackEntry};
use super::zone::{Visibility, ZoneError, ZoneState};

/// A physical card somewhere in the game.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CardInstance {
    /// The configured definition for this physical card.
    pub definition_id: CardDefinitionId,
    /// The card's owner.
    pub owner: PlayerId,
    /// The card's current controller.
    pub controller: PlayerId,
    /// Where the card currently is, if it has been placed.
    pub location: Option<ZoneLocation>,
    /// How the card's face is currently visible.
    pub visibility: Visibility,
}

impl CardInstance {
    /// Creates a card instance not yet in any zone.
    #[must_use]
    pub fn new(definition_id: CardDefinitionId, owner: PlayerId) -> Self {
        Self {
            definition_id,
            owner,
            controller: owner,
            location: None,
            visibility: Visibility::FaceDown,
        }
    }
}

/// Which zone and which player owns that zone copy of a card.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ZoneLocation {
    /// The zone the card occupies.
    pub zone: Zone,
    /// The player whose copy of the zone holds the card.
    pub owner: PlayerId,
}

/// An instance of an ability on an in-play object.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AbilityInstance {
    /// The ability instance identifier.
    pub id: AbilityInstanceId,
    /// The object carrying the ability.
    pub source: ObjectInstanceId,
    /// The stable ability ID this is an instance of.
    pub ability_id: AbilityId,
    /// The controller of the ability.
    pub controller: PlayerId,
}

/// A generated modifier, floating trigger, or delayed trigger.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeneratedEffect {
    /// The effect instance identifier.
    pub id: EffectInstanceId,
    /// The object that created the effect, if any.
    pub source: Option<ObjectInstanceId>,
    /// The controller of the effect.
    pub controller: PlayerId,
    /// How long the effect lasts.
    pub duration: Duration,
}

/// One phase of a turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnPhase {
    /// Start-of-turn ready, set, and draw.
    StartOfTurn,
    /// Main phase, where most actions happen.
    Main,
    /// End-of-turn triggers, expiry, and final checks.
    EndOfTurn,
}

/// Current turn and phase.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnState {
    /// The active player.
    pub active_player: PlayerId,
    /// Turn number, starting at `1`.
    pub number: u32,
    /// Current phase.
    pub phase: TurnPhase,
}

impl TurnState {
    /// Creates a main-phase turn for `active_player`.
    #[must_use]
    pub fn new(active_player: PlayerId) -> Self {
        Self { active_player, number: 1, phase: TurnPhase::Main }
    }
}

impl Default for TurnState {
    fn default() -> Self {
        Self::new(PlayerId::new(1))
    }
}

/// Something went wrong while mutating the game state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GameStateError {
    /// The ID generator has exhausted its space.
    Id(super::id::IdExhausted),
    /// The player order is invalid.
    Player(PlayerOrderError),
    /// A zone operation failed.
    Zone(ZoneError),
    /// The referenced card instance does not exist.
    UnknownCard(CardInstanceId),
    /// The referenced in-play object does not exist.
    UnknownObject(ObjectInstanceId),
    /// The card is not currently in a zone.
    NotInZone(CardInstanceId),
    /// The requested move is not legal in the current state.
    InvalidMove(&'static str),
    /// The referenced player is not in the game.
    UnknownPlayer(PlayerId),
    /// An arithmetic result does not fit in the target type.
    IntegerOverflow,
    /// The card definition is not loaded in this game state.
    UnknownDefinition(CardDefinitionId),
    /// The value expression cannot be evaluated in the current engine state.
    UnsupportedValue(&'static str),
}

impl fmt::Display for GameStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(_) => f.write_str("identifier space exhausted"),
            Self::Player(e) => e.fmt(f),
            Self::Zone(e) => e.fmt(f),
            Self::UnknownCard(id) => write!(f, "unknown card instance {id}"),
            Self::UnknownObject(id) => write!(f, "unknown object {id}"),
            Self::NotInZone(id) => write!(f, "card {id} is not in a zone"),
            Self::InvalidMove(msg) => write!(f, "invalid move: {msg}"),
            Self::UnknownPlayer(id) => write!(f, "unknown player {id}"),
            Self::IntegerOverflow => f.write_str("integer overflow"),
            Self::UnknownDefinition(id) => write!(f, "unknown definition {id}"),
            Self::UnsupportedValue(msg) => write!(f, "unsupported value: {msg}"),
        }
    }
}

impl std::error::Error for GameStateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Id(e) => Some(e),
            Self::Player(e) => Some(e),
            Self::Zone(e) => Some(e),
            _ => None,
        }
    }
}

impl From<super::id::IdExhausted> for GameStateError {
    fn from(err: super::id::IdExhausted) -> Self {
        Self::Id(err)
    }
}

impl From<PlayerOrderError> for GameStateError {
    fn from(err: PlayerOrderError) -> Self {
        Self::Player(err)
    }
}

impl From<ZoneError> for GameStateError {
    fn from(err: ZoneError) -> Self {
        Self::Zone(err)
    }
}

/// The full deterministic game state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    /// Ordered players with the active-player cursor.
    pub players: PlayerOrder,
    /// Current turn and phase.
    pub turn: TurnState,
    /// Seed used to initialize the random source.
    pub seed: u64,
    /// Loaded card definitions.
    pub definitions: BTreeMap<CardDefinitionId, CardDefinition>,
    /// Physical card instances.
    pub instances: BTreeMap<CardInstanceId, CardInstance>,
    /// In-play objects.
    pub objects: BTreeMap<ObjectInstanceId, Object>,
    /// Zone contents.
    pub zones: ZoneState,
    /// Ability instances currently on objects.
    pub ability_instances: BTreeMap<AbilityInstanceId, AbilityInstance>,
    /// Generated effects that may outlive their source.
    pub generated_effects: BTreeMap<EffectInstanceId, GeneratedEffect>,
    /// Active characteristic modifiers.
    pub modifiers: BTreeMap<ModifierId, Modifier>,
    /// Committed event log.
    pub event_log: Vec<EventRecord>,
    /// Event sequence number within the turn.
    pub event_sequence: u32,
    /// Seeded random source.
    pub rng: DeterministicRng,
    /// ID generators.
    card_id_gen: IdGenerator<CardInstanceId>,
    object_id_gen: IdGenerator<ObjectInstanceId>,
    ability_id_gen: IdGenerator<AbilityInstanceId>,
    effect_id_gen: IdGenerator<EffectInstanceId>,
    event_id_gen: IdGenerator<EventId>,
    modifier_id_gen: IdGenerator<ModifierId>,
}

impl GameState {
    /// Creates a new game state for the given players.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Player`] when the player list is empty.
    pub fn new(seed: u64, players: &[Player]) -> Result<Self, GameStateError> {
        let player_ids: Vec<PlayerId> = players.iter().map(Player::id).collect();
        let player_order = PlayerOrder::new(player_ids)?;
        let active = player_order.active();
        let zones = ZoneState::new(player_order.all());

        Ok(Self {
            players: player_order,
            turn: TurnState::new(active),
            seed,
            definitions: BTreeMap::new(),
            instances: BTreeMap::new(),
            objects: BTreeMap::new(),
            zones,
            ability_instances: BTreeMap::new(),
            generated_effects: BTreeMap::new(),
            modifiers: BTreeMap::new(),
            event_log: Vec::new(),
            event_sequence: 0,
            rng: DeterministicRng::new(seed),
            card_id_gen: IdGenerator::new(),
            object_id_gen: IdGenerator::new(),
            ability_id_gen: IdGenerator::new(),
            effect_id_gen: IdGenerator::new(),
            event_id_gen: IdGenerator::new(),
            modifier_id_gen: IdGenerator::new(),
        })
    }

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
        let id = self.card_id_gen.next_id()?;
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
        let instance =
            self.instances.get(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        if instance.location.is_some() {
            return Err(GameStateError::InvalidMove("card is already in a zone; use move_card"));
        }
        self.place_instance(instance_id, zone, zone_owner, visibility, controller)
    }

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
                return self.move_object(object_id, destination, destination_owner, visibility);
            }

            let object = self.take_object_for_instance(instance_id)?;
            self.cleanup_object_abilities(&object);
        } else {
            self.zones.remove_card_from_zone(instance_id, current.zone, current.owner)?;
        }

        let instance =
            self.instances.get_mut(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.location = None;

        self.place_instance(instance_id, destination, destination_owner, visibility, controller)
    }

    /// Places a card instance that is not currently in any zone.
    fn place_instance(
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
            let object_id = self.object_id_gen.next_id()?;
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
            return Ok(());
        }

        self.zones.add_card_to_zone(instance_id, destination, destination_owner)?;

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
    fn take_object_for_instance(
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

    /// Removes all ability instances tied to an object.
    fn cleanup_object_abilities(&mut self, object: &Object) {
        for ability_id in &object.abilities {
            self.ability_instances.remove(ability_id);
        }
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
        let id = self.ability_id_gen.next_id()?;
        let instance = AbilityInstance { id, source, ability_id, controller };
        self.ability_instances.insert(id, instance);
        if let Some(object) = self.objects.get_mut(&source) {
            object.abilities.push(id);
        }
        Ok(id)
    }

    /// Creates a generated effect that may outlive its source.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_generated_effect(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        duration: Duration,
    ) -> Result<EffectInstanceId, GameStateError> {
        let id = self.effect_id_gen.next_id()?;
        let effect = GeneratedEffect { id, source, controller, duration };
        self.generated_effects.insert(id, effect);
        Ok(id)
    }

    /// Issues the next event identifier.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn next_event_id(&mut self) -> Result<EventId, GameStateError> {
        Ok(self.event_id_gen.next_id()?)
    }

    /// Loads a card definition into the state.
    pub fn add_definition(&mut self, definition: CardDefinition) {
        self.definitions.insert(definition.id.clone(), definition);
    }

    /// Returns the definition with `id` if it has been loaded.
    #[must_use]
    pub fn definition(&self, id: &CardDefinitionId) -> Option<&CardDefinition> {
        self.definitions.get(id)
    }

    /// Adds a characteristic modifier to `target`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in play,
    /// or [`GameStateError::Id`] when identifiers are exhausted.
    #[allow(clippy::too_many_arguments)]
    pub fn add_modifier(
        &mut self,
        target: ObjectInstanceId,
        characteristic: Characteristic,
        operation: ModifierOperation,
        amount: ValueExpr,
        timing: AmountTiming,
        source: Option<EffectInstanceId>,
        duration: Duration,
        application_mode: ApplicationMode,
    ) -> Result<ModifierId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        let id = self.modifier_id_gen.next_id()?;
        let generation_event = self.next_event_id()?;
        let source_object =
            source.and_then(|s| self.generated_effects.get(&s)).and_then(|e| e.source);
        let controller = source
            .and_then(|s| self.generated_effects.get(&s))
            .map_or(self.players.active(), |e| e.controller);
        let resolved = if timing == AmountTiming::ResolvedOnce {
            Some(
                i32::try_from(self.evaluate_value_with(
                    &amount,
                    source_object,
                    target,
                    controller,
                    &[id],
                )?)
                .map_err(|_| GameStateError::IntegerOverflow)?,
            )
        } else {
            None
        };
        let modifier = Modifier::new(
            id,
            target,
            characteristic,
            operation,
            amount,
            resolved,
            timing,
            source,
            duration,
            application_mode,
            Some(generation_event),
            self.turn.number,
        );
        self.modifiers.insert(id, modifier);
        Ok(id)
    }

    /// Removes modifiers whose durations have expired.
    pub fn expire_modifiers(&mut self) {
        let active: std::collections::BTreeSet<ModifierId> =
            self.modifiers.values().filter(|m| self.is_modifier_active(m)).map(|m| m.id).collect();
        self.modifiers.retain(|id, _| active.contains(id));
    }

    /// The effective value of `characteristic` for `object_id`, clamped to
    /// non-negative gameplay values.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `object_id` is not in play,
    /// or other errors from value evaluation.
    pub fn effective_characteristic(
        &self,
        object_id: ObjectInstanceId,
        characteristic: Characteristic,
    ) -> Result<i32, GameStateError> {
        let raw = self.raw_characteristic_with(object_id, characteristic, &[])?;
        let clamped = raw.clamp(0, i64::from(i32::MAX));
        i32::try_from(clamped).map_err(|_| GameStateError::IntegerOverflow)
    }

    /// The raw signed value of `characteristic` for `object_id`, before
    /// clamping.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `object_id` is not in play.
    pub fn raw_characteristic(
        &self,
        object_id: ObjectInstanceId,
        characteristic: Characteristic,
    ) -> Result<i64, GameStateError> {
        self.raw_characteristic_with(object_id, characteristic, &[])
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

    /// Advances the active player and turn counter.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when event identifiers are exhausted.
    pub fn advance_turn(&mut self) -> Result<EventId, GameStateError> {
        let previous = self.players.active();
        self.players.advance();
        let new_active = self.players.active();
        self.turn.active_player = new_active;
        self.turn.number += 1;
        self.turn.phase = TurnPhase::StartOfTurn;
        self.expire_modifiers();
        self.record_event(
            EventKind::TurnAdvanced,
            None,
            EventCause::Rule,
            previous,
            Vec::new(),
            vec![previous, new_active],
            None,
            None,
            None,
            None,
        )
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
        state.definitions = definitions;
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
    /// game.
    pub fn view_for(&self, viewer: PlayerId) -> Result<GameView, GameStateError> {
        if !self.players.contains(viewer) {
            return Err(GameStateError::UnknownPlayer(viewer));
        }
        let mut instances = BTreeMap::new();
        for (id, instance) in &self.instances {
            let visible = Self::can_see_face(viewer, instance);
            instances.insert(
                *id,
                CardInstanceView {
                    owner: instance.owner,
                    controller: instance.controller,
                    location: instance.location,
                    definition_id: if visible {
                        Some(instance.definition_id.clone())
                    } else {
                        None
                    },
                    visibility: instance.visibility,
                },
            );
        }
        let mut objects = BTreeMap::new();
        for (id, object) in &self.objects {
            objects.insert(
                *id,
                ObjectView {
                    controller: object.controller,
                    ready: object.ready,
                    drying: object.drying,
                    damage: object.damage,
                    top_instance: object.top_instance(),
                    depth: object.stack.depth(),
                },
            );
        }
        let mut modifiers = Vec::new();
        for modifier in self.modifiers.values() {
            let Some(object) = self.objects.get(&modifier.target) else {
                continue;
            };
            let visible = object
                .stack
                .top()
                .and_then(|entry| self.instances.get(&entry.instance_id))
                .is_some_and(|instance| Self::can_see_face(viewer, instance));
            if visible {
                let amount = match modifier.timing {
                    AmountTiming::ResolvedOnce => modifier.resolved_amount,
                    _ => None,
                };
                modifiers.push(ModifierView {
                    target: modifier.target,
                    characteristic: modifier.characteristic,
                    operation: modifier.operation,
                    amount,
                });
            }
        }
        Ok(GameView {
            players: self.players.clone(),
            turn: self.turn.clone(),
            seed: self.seed,
            instances,
            objects,
            modifiers,
        })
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
                let mut affected = vec![*instance_id];
                if let Some(ZoneLocation { zone: Zone::Play, .. }) = origin {
                    if let Some(object_id) = self.object_for_instance(*instance_id) {
                        if let Some(object) = self.objects.get(&object_id) {
                            affected =
                                object.stack.entries().iter().map(|e| e.instance_id).collect();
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
                let kind = match destination {
                    Zone::Play => EventKind::PlayedCard,
                    Zone::Inkwell => EventKind::InkedCard,
                    Zone::Bag => EventKind::Banished,
                    _ => EventKind::CardLeftPlay,
                };
                let controller = controller.unwrap_or(self.players.active());
                let event_id = self.record_event(
                    kind,
                    None,
                    EventCause::Command,
                    controller,
                    affected,
                    Vec::new(),
                    origin,
                    Some(ZoneLocation { zone: *destination, owner: *destination_owner }),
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
                    Zone::Bag => EventKind::Banished,
                    _ => EventKind::CardLeftPlay,
                };
                let controller = controller.unwrap_or(self.players.active());
                let event_id = self.record_event(
                    kind,
                    Some(*object_id),
                    EventCause::Command,
                    controller,
                    affected,
                    Vec::new(),
                    origin,
                    Some(ZoneLocation { zone: *destination, owner: *destination_owner }),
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
    fn record_event(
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
    ) -> Result<EventId, GameStateError> {
        let id = self.next_event_id()?;
        self.event_sequence += 1;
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
            payment_id: None,
            turn_number: self.turn.number,
            sequence: self.event_sequence,
        };
        self.event_log.push(event);
        Ok(id)
    }

    fn raw_characteristic_with(
        &self,
        object_id: ObjectInstanceId,
        characteristic: Characteristic,
        excluded: &[ModifierId],
    ) -> Result<i64, GameStateError> {
        let object =
            self.objects.get(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        let top = object.stack.top().ok_or(GameStateError::InvalidMove("empty stack"))?;
        let instance = self
            .instances
            .get(&top.instance_id)
            .ok_or(GameStateError::UnknownCard(top.instance_id))?;
        let printed = self.printed_characteristic(&instance.definition_id, characteristic)?;
        let mut current = printed;
        for modifier in self.modifiers.values() {
            if modifier.target != object_id || modifier.characteristic != characteristic {
                continue;
            }
            if !self.is_modifier_active(modifier) {
                continue;
            }
            if excluded.contains(&modifier.id) {
                continue;
            }
            let amount = self.modifier_amount(modifier, excluded)?;
            current = match modifier.operation {
                ModifierOperation::Add => {
                    current.checked_add(amount).ok_or(GameStateError::IntegerOverflow)?
                }
                ModifierOperation::Set => amount,
                ModifierOperation::Min => current.min(amount),
                ModifierOperation::Max => current.max(amount),
            };
        }
        Ok(current)
    }

    fn printed_characteristic(
        &self,
        definition_id: &CardDefinitionId,
        characteristic: Characteristic,
    ) -> Result<i64, GameStateError> {
        let definition = self
            .definitions
            .get(definition_id)
            .ok_or_else(|| GameStateError::UnknownDefinition(definition_id.clone()))?;
        match &definition.kind {
            CardKind::Character { strength, willpower, lore, .. } => match characteristic {
                Characteristic::Strength => Ok(i64::from(*strength)),
                Characteristic::Willpower => Ok(i64::from(*willpower)),
                Characteristic::Lore => Ok(i64::from(*lore)),
            },
            _ => Ok(0),
        }
    }

    fn modifier_amount(
        &self,
        modifier: &Modifier,
        excluded: &[ModifierId],
    ) -> Result<i64, GameStateError> {
        match modifier.timing {
            AmountTiming::ResolvedOnce => modifier
                .resolved_amount
                .map(i64::from)
                .ok_or(GameStateError::UnsupportedValue("resolved amount missing")),
            AmountTiming::Continuous | AmountTiming::Historical => {
                // Continuous and historical amounts are re-evaluated on each query;
                // historical expressions read from the event log.
                let source_object = modifier
                    .source
                    .and_then(|s| self.generated_effects.get(&s))
                    .and_then(|e| e.source);
                let controller = modifier
                    .source
                    .and_then(|s| self.generated_effects.get(&s))
                    .map_or(self.players.active(), |e| e.controller);
                let mut next_excluded = excluded.to_vec();
                next_excluded.push(modifier.id);
                self.evaluate_value_with(
                    &modifier.amount,
                    source_object,
                    modifier.target,
                    controller,
                    &next_excluded,
                )
            }
        }
    }

    /// Evaluates a value expression for `target` without excluding any modifiers.
    ///
    /// `source` is the object that produced the expression, if any.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] for unsupported sub-expressions or evaluation failures.
    pub fn evaluate_value(
        &self,
        expr: &ValueExpr,
        source: Option<ObjectInstanceId>,
        target: ObjectInstanceId,
        controller: PlayerId,
    ) -> Result<i64, GameStateError> {
        self.evaluate_value_with(expr, source, target, controller, &[])
    }

    fn evaluate_value_with(
        &self,
        expr: &ValueExpr,
        source: Option<ObjectInstanceId>,
        target: ObjectInstanceId,
        controller: PlayerId,
        excluded: &[ModifierId],
    ) -> Result<i64, GameStateError> {
        match expr {
            ValueExpr::Fixed(n) => Ok(i64::from(*n)),
            ValueExpr::Stat { characteristic, of } => {
                let object_id = Self::resolve_reference(of, source, target, controller)?;
                self.raw_characteristic_with(object_id, *characteristic, excluded)
            }
            ValueExpr::Add(left, right) => {
                let l = self.evaluate_value_with(left, source, target, controller, excluded)?;
                let r = self.evaluate_value_with(right, source, target, controller, excluded)?;
                l.checked_add(r).ok_or(GameStateError::IntegerOverflow)
            }
            ValueExpr::Subtract(left, right) => {
                let l = self.evaluate_value_with(left, source, target, controller, excluded)?;
                let r = self.evaluate_value_with(right, source, target, controller, excluded)?;
                l.checked_sub(r).ok_or(GameStateError::IntegerOverflow)
            }
            ValueExpr::Max(left, right) => {
                let l = self.evaluate_value_with(left, source, target, controller, excluded)?;
                let r = self.evaluate_value_with(right, source, target, controller, excluded)?;
                Ok(l.max(r))
            }
            ValueExpr::Min(left, right) => {
                let l = self.evaluate_value_with(left, source, target, controller, excluded)?;
                let r = self.evaluate_value_with(right, source, target, controller, excluded)?;
                Ok(l.min(r))
            }
            ValueExpr::Conditional { condition, then_value, else_value } => {
                if self.evaluate_condition_with(condition, source, target, controller, excluded)? {
                    self.evaluate_value_with(then_value, source, target, controller, excluded)
                } else {
                    self.evaluate_value_with(else_value, source, target, controller, excluded)
                }
            }
            ValueExpr::Count(source) => self.count_source(source, controller, excluded),
            ValueExpr::EventCount(query) => self.count_events(query, controller),
            ValueExpr::EventExists(query) => {
                self.count_events(query, controller).map(|count| i64::from(count > 0))
            }
            _ => Err(GameStateError::UnsupportedValue(
                "value expression not supported by the state engine",
            )),
        }
    }

    /// Evaluates a condition expression for `target` without excluding any modifiers.
    ///
    /// `source` is the object that produced the expression, if any.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] for unsupported sub-expressions or evaluation failures.
    pub fn evaluate_condition(
        &self,
        condition: &ConditionExpr,
        source: Option<ObjectInstanceId>,
        target: ObjectInstanceId,
        controller: PlayerId,
    ) -> Result<bool, GameStateError> {
        self.evaluate_condition_with(condition, source, target, controller, &[])
    }

    fn evaluate_condition_with(
        &self,
        condition: &ConditionExpr,
        source: Option<ObjectInstanceId>,
        target: ObjectInstanceId,
        controller: PlayerId,
        excluded: &[ModifierId],
    ) -> Result<bool, GameStateError> {
        match condition {
            ConditionExpr::All(conditions) => {
                for condition in conditions {
                    if !self
                        .evaluate_condition_with(condition, source, target, controller, excluded)?
                    {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            ConditionExpr::Any(conditions) => {
                for condition in conditions {
                    if self
                        .evaluate_condition_with(condition, source, target, controller, excluded)?
                    {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            ConditionExpr::Not(condition) => {
                let result =
                    self.evaluate_condition_with(condition, source, target, controller, excluded)?;
                Ok(!result)
            }
            ConditionExpr::Predicate(predicate) => {
                self.evaluate_predicate(predicate, source, target, controller, excluded)
            }
        }
    }

    fn evaluate_predicate(
        &self,
        predicate: &Predicate,
        source: Option<ObjectInstanceId>,
        target: ObjectInstanceId,
        controller: PlayerId,
        excluded: &[ModifierId],
    ) -> Result<bool, GameStateError> {
        match predicate {
            Predicate::ValueComparison { left, op, right } => {
                let l = self.evaluate_value_with(left, source, target, controller, excluded)?;
                let r = self.evaluate_value_with(right, source, target, controller, excluded)?;
                Ok(op.holds(l, r))
            }
            Predicate::CardExists(query) => Ok(self.count_query(query, controller, excluded)? > 0),
            Predicate::EventMatches(query) => self.event_matches(query, controller),
        }
    }

    fn count_source(
        &self,
        source: &CountSource,
        controller: PlayerId,
        excluded: &[ModifierId],
    ) -> Result<i64, GameStateError> {
        match source {
            CountSource::Query(query) => self.count_query(query, controller, excluded),
            CountSource::Group(_) => Err(GameStateError::UnsupportedValue(
                "group counts are not supported by the state engine",
            )),
        }
    }

    fn count_query(
        &self,
        query: &CardQuery,
        controller: PlayerId,
        _excluded: &[ModifierId],
    ) -> Result<i64, GameStateError> {
        if query.classifications.is_some()
            || query.name.is_some()
            || query.inks.is_some()
            || query.state.is_some()
            || query.stat.is_some()
            || query.group.is_some()
            || query.filter_group.is_some()
            || query.stack_position.is_some()
            || query.exclude.is_some()
        {
            return Err(GameStateError::UnsupportedValue(
                "card query filter not supported by the state engine",
            ));
        }
        let owners: Vec<PlayerId> = match query.owner {
            PlayerRef::You => vec![controller],
            PlayerRef::Opponent => self.players.opponents_of(controller)?,
            PlayerRef::Any => self.players.all().to_vec(),
            PlayerRef::Iterated => {
                return Err(GameStateError::UnsupportedValue(
                    "player reference not supported in card query",
                ))
            }
        };
        let mut count: i64 = 0;
        if query.zone == Zone::Play || query.zone == Zone::Bag || query.zone == Zone::Discard {
            for instance in self.instances.values() {
                if instance.location.map(|l| l.zone) != Some(query.zone) {
                    continue;
                }
                if self.kind_matches(&instance.definition_id, query.card_type) {
                    count += 1;
                }
            }
        } else {
            for owner in owners {
                for instance in self.instances.values() {
                    if instance.location.map(|l| l.zone) != Some(query.zone) {
                        continue;
                    }
                    if let Some(location) = instance.location {
                        if location.owner != owner {
                            continue;
                        }
                    }
                    if self.kind_matches(&instance.definition_id, query.card_type) {
                        count += 1;
                    }
                }
            }
        }
        Ok(count)
    }

    fn kind_matches(&self, definition_id: &CardDefinitionId, filter: KindFilter) -> bool {
        let Some(definition) = self.definitions.get(definition_id) else {
            return false;
        };
        match filter {
            KindFilter::Any => true,
            KindFilter::Character => matches!(definition.kind, CardKind::Character { .. }),
            KindFilter::Action => matches!(definition.kind, CardKind::Action { .. }),
            KindFilter::Song => matches!(definition.kind, CardKind::Action { song: true }),
            KindFilter::Item => matches!(definition.kind, CardKind::Item),
        }
    }

    fn resolve_reference(
        reference: &ReferenceExpr,
        source: Option<ObjectInstanceId>,
        target: ObjectInstanceId,
        _controller: PlayerId,
    ) -> Result<ObjectInstanceId, GameStateError> {
        match reference {
            ReferenceExpr::Source => source
                .ok_or(GameStateError::UnsupportedValue("source reference with no source object")),
            ReferenceExpr::ThisCard => Ok(target),
            _ => {
                Err(GameStateError::UnsupportedValue("reference not supported by the state engine"))
            }
        }
    }

    fn is_modifier_active(&self, modifier: &Modifier) -> bool {
        match &modifier.duration {
            Duration::ThisTurn => {
                modifier.generation_turn == self.turn.number
                    && self.turn.phase != TurnPhase::EndOfTurn
            }
            Duration::IndefiniteWhileSourceInPlay => match modifier.source {
                Some(effect_id) => match self.generated_effects.get(&effect_id) {
                    Some(effect) => match effect.source {
                        Some(object_id) => self.objects.contains_key(&object_id),
                        None => true,
                    },
                    None => false,
                },
                None => true,
            },
            Duration::While(condition) => {
                let source_object = modifier
                    .source
                    .and_then(|s| self.generated_effects.get(&s))
                    .and_then(|e| e.source);
                let controller = modifier
                    .source
                    .and_then(|s| self.generated_effects.get(&s))
                    .map_or(self.players.active(), |e| e.controller);
                self.evaluate_condition_with(
                    condition,
                    source_object,
                    modifier.target,
                    controller,
                    &[modifier.id],
                )
                .unwrap_or(false)
            }
            _ => true,
        }
    }

    fn can_see_face(viewer: PlayerId, instance: &CardInstance) -> bool {
        match instance.visibility {
            Visibility::FaceUp | Visibility::Revealed => true,
            Visibility::PrivatelyKnown(p) => p == viewer,
            Visibility::FaceDown => match instance.location.map(|l| l.zone) {
                Some(Zone::Hand | Zone::Deck) => instance.owner == viewer,
                _ => false,
            },
        }
    }

    fn count_events(
        &self,
        query: &EventQuery,
        controller: PlayerId,
    ) -> Result<i64, GameStateError> {
        match query {
            EventQuery::CountEvents { kind, owner, this_turn } => {
                let opponents = self.players.opponents_of(controller)?;
                let mut count: i64 = 0;
                for event in &self.event_log {
                    if event.kind != *kind {
                        continue;
                    }
                    if *this_turn && event.turn_number != self.turn.number {
                        continue;
                    }
                    match owner {
                        PlayerRef::You => {
                            if event.controller != controller {
                                continue;
                            }
                        }
                        PlayerRef::Opponent => {
                            if !opponents.contains(&event.controller) {
                                continue;
                            }
                        }
                        PlayerRef::Any => {}
                        PlayerRef::Iterated => {
                            return Err(GameStateError::UnsupportedValue(
                                "player reference not supported in event query",
                            ))
                        }
                    }
                    count += 1;
                }
                Ok(count)
            }
            EventQuery::DidControllerPlayKindThisTurn { kind } => {
                let mut count: i64 = 0;
                for event in &self.event_log {
                    if event.kind != EventKind::PlayedCard {
                        continue;
                    }
                    if event.turn_number != self.turn.number {
                        continue;
                    }
                    if event.controller != controller {
                        continue;
                    }
                    for card_id in &event.affected_cards {
                        if let Some(instance) = self.instances.get(card_id) {
                            if self.kind_matches(&instance.definition_id, *kind) {
                                count += 1;
                                break;
                            }
                        }
                    }
                }
                Ok(count)
            }
            EventQuery::WasPaymentUsed { .. } => Err(GameStateError::UnsupportedValue(
                "payment queries are not supported by the state engine",
            )),
        }
    }

    fn event_matches(
        &self,
        query: &EventQuery,
        controller: PlayerId,
    ) -> Result<bool, GameStateError> {
        self.count_events(query, controller).map(|count| count > 0)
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
        if destination == Zone::Play {
            return Err(GameStateError::InvalidMove(
                "move_object cannot target Play; use shift or extract",
            ));
        }

        let object =
            self.objects.remove(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        self.zones.remove_from_play(object_id)?;
        self.cleanup_object_abilities(&object);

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
        let instance =
            self.instances.get(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        let location = instance.location.ok_or(GameStateError::NotInZone(instance_id))?;
        if location.zone == Zone::Play {
            return Err(GameStateError::InvalidMove("cannot shift a card that is already in play"));
        }
        let definition_id = instance.definition_id.clone();
        self.zones.remove_card_from_zone(instance_id, location.zone, location.owner)?;

        let object =
            self.objects.get_mut(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        object.stack.push_top(StackEntry::new(instance_id, visibility, definition_id));
        object.controller = controller;

        let instance =
            self.instances.get_mut(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.controller = controller;
        instance.location = Some(ZoneLocation { zone: Zone::Play, owner: controller });
        instance.visibility = visibility;
        Ok(())
    }

    /// Applies a single transition for [`ZoneTransitionBatch`].
    fn apply_transition(&mut self, transition: &ZoneTransition) -> Result<(), GameStateError> {
        match transition {
            ZoneTransition::MoveObject {
                object_id,
                destination,
                destination_owner,
                visibility,
            } => self.move_object(*object_id, *destination, *destination_owner, *visibility),
            ZoneTransition::MoveCard {
                instance_id,
                destination,
                destination_owner,
                visibility,
                controller,
            } => self.move_card(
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
                self.extract_top_card(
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

/// One atomic zone transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ZoneTransition {
    /// Move an entire in-play stack.
    MoveObject {
        /// The object to move.
        object_id: ObjectInstanceId,
        /// Where the stack goes.
        destination: Zone,
        /// The owner of the destination zone.
        destination_owner: PlayerId,
        /// The visibility of the moved cards.
        visibility: Visibility,
    },
    /// Move a single card instance.
    MoveCard {
        /// The card to move.
        instance_id: CardInstanceId,
        /// Where the card goes.
        destination: Zone,
        /// The owner of the destination zone.
        destination_owner: PlayerId,
        /// The visibility of the card.
        visibility: Visibility,
        /// The controller when `destination` is [`Zone::Play`].
        controller: Option<PlayerId>,
    },
    /// Remove the top card of a stack and move it elsewhere.
    ExtractTop {
        /// The stack to extract from.
        object_id: ObjectInstanceId,
        /// Where the extracted card goes.
        destination: Zone,
        /// The owner of the destination zone.
        destination_owner: PlayerId,
        /// The visibility of the extracted card.
        visibility: Visibility,
        /// The controller when `destination` is [`Zone::Play`].
        controller: Option<PlayerId>,
    },
}

/// A batch of zone transitions that is validated and applied atomically.
///
/// If any transition fails, the state is left unchanged.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ZoneTransitionBatch {
    transitions: Vec<ZoneTransition>,
}

impl ZoneTransitionBatch {
    /// Creates an empty batch.
    #[must_use]
    pub const fn new() -> Self {
        Self { transitions: Vec::new() }
    }

    /// Adds a transition to the batch.
    pub fn push(&mut self, transition: ZoneTransition) {
        self.transitions.push(transition);
    }

    /// Applies all transitions to `state` atomically.
    ///
    /// The batch clones the state, applies the transitions, and only replaces
    /// `state` when every transition succeeds.
    ///
    /// # Errors
    ///
    /// Returns the first [`GameStateError`] encountered. `state` is unchanged.
    pub fn apply(&self, state: &mut GameState) -> Result<(), GameStateError> {
        let mut candidate = state.clone();
        for transition in &self.transitions {
            candidate.apply_transition(transition)?;
        }
        *state = candidate;
        Ok(())
    }
}

impl Default for ZoneTransitionBatch {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_card_gets_fresh_object_lifetime() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let card = state.create_instance(def, PlayerId::new(1)).expect("create card");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal to hand");

        state
            .move_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let first_object = state.object_for_instance(card).expect("in play");

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");
        assert!(state.object_for_instance(card).is_none());

        state
            .move_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("return");
        let second_object = state.object_for_instance(card).expect("back in play");

        assert_ne!(first_object, second_object);
    }

    #[test]
    fn generated_effect_outlives_its_source() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let card = state.create_instance(def, PlayerId::new(1)).expect("create card");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal to hand");
        state
            .move_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let object = state.object_for_instance(card).expect("in play");

        let ability = state
            .create_ability_instance(
                object,
                AbilityId::new("sing").expect("valid ability id"),
                PlayerId::new(1),
            )
            .expect("ability");
        let effect = state
            .create_generated_effect(Some(object), PlayerId::new(1), Duration::ThisTurn)
            .expect("effect");

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        assert!(!state.ability_instances.contains_key(&ability));
        assert!(state.generated_effects.contains_key(&effect));
    }

    #[test]
    fn inkwell_faces_stay_hidden() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let card = state.create_instance(def, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .move_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::Revealed, None)
            .expect("ink");

        assert_eq!(
            state.instances.get(&card).expect("card exists").visibility,
            Visibility::FaceDown
        );
    }

    #[test]
    fn zone_transition_batch_applies_multiple_moves_atomically() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let c1 = state.create_instance(def.clone(), PlayerId::new(1)).expect("create c1");
        let c2 = state.create_instance(def, PlayerId::new(1)).expect("create c2");
        state
            .place_card(c1, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("hand c1");
        state
            .place_card(c2, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("hand c2");

        let mut batch = ZoneTransitionBatch::new();
        batch.push(ZoneTransition::MoveCard {
            instance_id: c1,
            destination: Zone::Deck,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });
        batch.push(ZoneTransition::MoveCard {
            instance_id: c2,
            destination: Zone::Deck,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });

        batch.apply(&mut state).expect("batch succeeds");
        let deck = state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("view deck");
        assert_eq!(deck, &[c1, c2]);
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("view hand"),
            [] as [CardInstanceId; 0]
        );

        let before = state.clone();
        let mut bad = ZoneTransitionBatch::new();
        bad.push(ZoneTransition::MoveCard {
            instance_id: CardInstanceId::new(999),
            destination: Zone::Hand,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });
        bad.push(ZoneTransition::MoveCard {
            instance_id: c1,
            destination: Zone::Hand,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });

        assert!(bad.apply(&mut state).is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn default_stack_move_is_atomic() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let bottom = state.create_instance(def.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def, PlayerId::new(1)).expect("create top");

        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bottom");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");

        let object = state.object_for_instance(bottom).expect("bottom in play");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        assert_eq!(state.zones.play().len(), 1);

        // Moving the top card out of play moves the whole stack.
        state
            .move_card(top, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("discard top");

        let discard = state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1)).expect("view");
        assert_eq!(discard.len(), 2);
        assert_eq!(state.zones.play(), [] as [ObjectInstanceId; 0]);
    }

    #[test]
    fn extract_top_card_leaves_remaining_object_in_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let bottom = state.create_instance(def.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def.clone(), PlayerId::new(1)).expect("create top");
        let replacer = state.create_instance(def, PlayerId::new(1)).expect("create replacer");

        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bottom");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");
        state
            .place_card(replacer, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal replacer");

        let object = state.object_for_instance(bottom).expect("bottom in play");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        let extracted = state
            .extract_top_card(object, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("extract");
        assert_eq!(extracted, top);

        let remaining = state.object_for_instance(bottom).expect("bottom still in play");
        assert_eq!(remaining, object);
        assert_eq!(state.objects.get(&remaining).expect("object").stack.depth(), 1);

        state
            .shift_card_onto_object(remaining, replacer, Visibility::FaceUp, PlayerId::new(1))
            .expect("replace");
        assert_eq!(
            state.objects.get(&remaining).expect("object").stack.top().expect("top").instance_id,
            replacer
        );
    }

    #[test]
    fn shift_onto_exerted_object_inherits_state() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let bottom = state.create_instance(def.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def, PlayerId::new(1)).expect("create top");

        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bottom");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");

        let object_id = state.object_for_instance(bottom).expect("object");
        state.objects.get_mut(&object_id).expect("object").ready = false;

        state
            .shift_card_onto_object(object_id, top, Visibility::FaceUp, PlayerId::new(2))
            .expect("shift");

        let object = state.objects.get(&object_id).expect("object");
        assert!(!object.ready);
        assert!(object.is_in_play());
        assert_eq!(object.controller, PlayerId::new(2));
        assert_eq!(object.stack.top().expect("top").instance_id, top);
        assert_eq!(state.instances.get(&top).expect("top instance").controller, PlayerId::new(2));
    }

    use crate::schema::{CardName, Ink, InkSet};

    fn character_definition(id: &str, strength: i32, willpower: i32, lore: i32) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 3,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower, lore },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn action_definition(id: &str, song: bool) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 1,
            inkable: true,
            kind: CardKind::Action { song },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    #[test]
    fn printed_value_preserved_and_modifier_changes_effective() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(card).expect("object");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff"),
            3
        );
        assert_eq!(state.raw_characteristic(object, Characteristic::Strength).expect("raw"), 3);

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("add");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff"),
            5
        );
        assert_eq!(state.raw_characteristic(object, Characteristic::Strength).expect("raw"), 5);

        if let CardKind::Character { strength, .. } = &state.definition(&def.id).expect("def").kind
        {
            assert_eq!(*strength, 3);
        } else {
            panic!("expected character");
        }
    }

    #[test]
    fn resolved_once_modifier_freezes_amount() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let source_def = character_definition("test-source", 3, 4, 1);
        let target_def = character_definition("test-target", 2, 4, 1);
        state.add_definition(source_def.clone());
        state.add_definition(target_def.clone());

        let source =
            state.create_instance(source_def.id.clone(), PlayerId::new(1)).expect("create source");
        let target =
            state.create_instance(target_def.id.clone(), PlayerId::new(1)).expect("create target");
        state
            .place_card(
                source,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play source");
        state
            .place_card(
                target,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play target");

        let source_object = state.object_for_instance(source).expect("source object");
        let target_object = state.object_for_instance(target).expect("target object");

        let effect = state
            .create_generated_effect(Some(source_object), PlayerId::new(1), Duration::ThisTurn)
            .expect("effect");
        let amount = ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(ReferenceExpr::Source),
        };
        state
            .add_modifier(
                target_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                amount,
                AmountTiming::ResolvedOnce,
                Some(effect),
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("add resolved");

        assert_eq!(
            state.effective_characteristic(target_object, Characteristic::Strength).expect("eff"),
            5
        );

        state
            .add_modifier(
                source_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(5),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("buff source");

        assert_eq!(
            state
                .effective_characteristic(source_object, Characteristic::Strength)
                .expect("source eff"),
            8
        );
        assert_eq!(
            state
                .effective_characteristic(target_object, Characteristic::Strength)
                .expect("target eff"),
            5
        );
    }

    #[test]
    fn historical_modifier_amount_reads_event_history() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let character_def = character_definition("test-bear", 3, 4, 1);
        let song_def = action_definition("test-song", true);
        state.add_definition(character_def.clone());
        state.add_definition(song_def.clone());

        let character = state
            .create_instance(character_def.id.clone(), PlayerId::new(1))
            .expect("create character");
        state
            .place_card(
                character,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play character");
        let object = state.object_for_instance(character).expect("object");

        let amount = ValueExpr::EventCount(EventQuery::DidControllerPlayKindThisTurn {
            kind: KindFilter::Song,
        });
        state
            .add_modifier(
                object,
                Characteristic::Lore,
                ModifierOperation::Add,
                amount,
                AmountTiming::Historical,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("add historical modifier");

        assert_eq!(state.effective_characteristic(object, Characteristic::Lore).expect("lore"), 1);

        let song =
            state.create_instance(song_def.id.clone(), PlayerId::new(1)).expect("create song");
        state
            .place_card(song, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal song");
        state
            .apply_command(&Command::MoveCard {
                instance_id: song,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play song");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Lore).expect("lore after song"),
            2
        );
    }

    #[test]
    fn expired_modifier_stops_contributing() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(card).expect("object");

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("add");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff before"),
            5
        );

        state.advance_turn().expect("advance");
        assert!(state.modifiers.is_empty());
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff after"),
            3
        );
    }

    #[test]
    fn continuous_modifier_rereads_source_strength() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let source_def = character_definition("test-source", 3, 4, 1);
        let target_def = character_definition("test-target", 2, 4, 1);
        state.add_definition(source_def.clone());
        state.add_definition(target_def.clone());

        let source =
            state.create_instance(source_def.id.clone(), PlayerId::new(1)).expect("create source");
        let target =
            state.create_instance(target_def.id.clone(), PlayerId::new(1)).expect("create target");
        state
            .place_card(
                source,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play source");
        state
            .place_card(
                target,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play target");

        let source_object = state.object_for_instance(source).expect("source object");
        let target_object = state.object_for_instance(target).expect("target object");

        let effect = state
            .create_generated_effect(Some(source_object), PlayerId::new(1), Duration::ThisTurn)
            .expect("effect");
        let amount = ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(ReferenceExpr::Source),
        };
        state
            .add_modifier(
                target_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                amount,
                AmountTiming::Continuous,
                Some(effect),
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("add");

        assert_eq!(
            state
                .effective_characteristic(target_object, Characteristic::Strength)
                .expect("eff before"),
            5
        );

        state
            .add_modifier(
                source_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(5),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("buff");

        assert_eq!(
            state
                .effective_characteristic(target_object, Characteristic::Strength)
                .expect("eff after"),
            10
        );
    }

    #[test]
    fn advance_turn_cycles_and_increments() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let c = Player::new(PlayerId::new(3));
        let mut state = GameState::new(0, &[a, b, c]).expect("valid state");

        assert_eq!(state.turn.active_player, PlayerId::new(1));
        assert_eq!(state.turn.number, 1);

        state.advance_turn().expect("advance");
        assert_eq!(state.turn.active_player, PlayerId::new(2));
        assert_eq!(state.turn.number, 2);
        assert_eq!(state.turn.phase, TurnPhase::StartOfTurn);

        state.advance_turn().expect("advance");
        assert_eq!(state.turn.active_player, PlayerId::new(3));
        assert_eq!(state.turn.number, 3);

        state.advance_turn().expect("advance");
        assert_eq!(state.turn.active_player, PlayerId::new(1));
        assert_eq!(state.turn.number, 4);
    }

    #[test]
    fn move_card_event_records_entire_stack() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom =
            state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create top");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bottom");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");

        let object = state.object_for_instance(bottom).expect("object");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        state
            .apply_command(&Command::MoveCard {
                instance_id: top,
                destination: Zone::Discard,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: None,
            })
            .expect("move");

        let event = state.event_log.last().expect("event");
        assert_eq!(event.kind, EventKind::CardLeftPlay);
        assert_eq!(event.affected_cards.len(), 2);
        assert!(event.affected_cards.contains(&bottom));
        assert!(event.affected_cards.contains(&top));
    }

    #[test]
    fn illegal_command_leaves_state_and_events_unchanged() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let before = state.clone();

        let result = state.apply_command(&Command::MoveCard {
            instance_id: CardInstanceId::new(999),
            destination: Zone::Discard,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceUp,
            controller: None,
        });

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn replay_reconstructs_state() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let commands = vec![
            Command::CreateInstance { definition_id: def.id.clone(), owner: PlayerId::new(1) },
            Command::PlaceCard {
                instance_id: CardInstanceId::new(1),
                zone: Zone::Hand,
                zone_owner: PlayerId::new(1),
                visibility: Visibility::FaceDown,
                controller: None,
            },
            Command::MoveCard {
                instance_id: CardInstanceId::new(1),
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            },
            Command::AdvanceTurn,
        ];

        for cmd in &commands {
            state.apply_command(cmd).expect("apply");
        }

        let replayed =
            GameState::replay(0, &[a, b], state.definitions.clone(), &commands).expect("replay");
        assert_eq!(replayed, state);
    }

    #[test]
    fn private_view_hides_opponent_hand() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let view_p1 = state.view_for(PlayerId::new(1)).expect("view");
        assert_eq!(view_p1.instances[&card].definition_id, Some(def.id.clone()));

        let view_p2 = state.view_for(PlayerId::new(2)).expect("view");
        assert!(view_p2.instances[&card].definition_id.is_none());
    }

    #[test]
    fn public_zone_card_visible_to_both_players() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("discard");

        let view = state.view_for(PlayerId::new(2)).expect("view");
        assert_eq!(view.instances[&card].definition_id, Some(def.id.clone()));
    }

    #[test]
    fn facedown_in_play_is_hidden_from_opponent() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play");

        let view = state.view_for(PlayerId::new(2)).expect("view");
        assert!(view.instances[&card].definition_id.is_none());
    }

    #[test]
    fn card_cannot_occupy_two_zones() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        assert!(state
            .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .is_err());
    }

    #[test]
    fn player_order_resolves_opponents_for_three_players() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let c = Player::new(PlayerId::new(3));
        let state = GameState::new(0, &[a, b, c]).expect("valid state");

        let opponents = state.players.opponents_of(PlayerId::new(1)).expect("opponents");
        assert_eq!(opponents, vec![PlayerId::new(2), PlayerId::new(3)]);
    }

    #[test]
    fn move_event_records_origin_and_destination() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play");

        let event = state.event_log.last().expect("event");
        assert_eq!(event.kind, EventKind::PlayedCard);
        assert_eq!(event.origin, Some(ZoneLocation { zone: Zone::Hand, owner: PlayerId::new(1) }));
        assert_eq!(
            event.destination,
            Some(ZoneLocation { zone: Zone::Play, owner: PlayerId::new(1) })
        );
        assert_eq!(event.affected_cards, vec![card]);
    }

    #[test]
    fn banish_causes_are_distinguishable() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let challenge = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                challenge,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let challenge_object = state.object_for_instance(challenge).expect("object");
        state
            .record_event(
                EventKind::Banished,
                Some(challenge_object),
                EventCause::Command,
                PlayerId::new(1),
                vec![challenge],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Play, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Bag, owner: PlayerId::new(1) }),
                None,
                None,
            )
            .expect("command banish");

        let ability = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                ability,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let ability_object = state.object_for_instance(ability).expect("object");
        state
            .record_event(
                EventKind::Banished,
                Some(ability_object),
                EventCause::Ability,
                PlayerId::new(1),
                vec![ability],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Play, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Bag, owner: PlayerId::new(1) }),
                None,
                None,
            )
            .expect("ability banish");

        let by_command = state
            .event_log
            .iter()
            .find(|e| e.kind == EventKind::Banished && e.cause == EventCause::Command)
            .expect("command banish");
        let by_ability = state
            .event_log
            .iter()
            .find(|e| e.kind == EventKind::Banished && e.cause == EventCause::Ability)
            .expect("ability banish");
        assert_ne!(by_command.id, by_ability.id);
    }

    #[test]
    fn place_card_requires_controller_for_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        assert!(state
            .place_card(card, Zone::Play, PlayerId::new(1), Visibility::FaceUp, None)
            .is_err());
    }

    #[test]
    fn view_shows_resolved_modifier_amount() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(card).expect("object");

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(3),
                AmountTiming::ResolvedOnce,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
            )
            .expect("add");

        let view = state.view_for(PlayerId::new(1)).expect("view");
        assert_eq!(view.modifiers.len(), 1);
        assert_eq!(view.modifiers[0].amount, Some(3));
    }
}
