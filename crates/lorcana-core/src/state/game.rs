//! The game state container and the operations that mutate it.
//!
//! [`GameState`] owns cards, objects, zones, ability instances, and generated
//! effects. Mutations are deterministic and validate before committing; this
//! module does not implement turn actions or the resolution machine.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::expression::ability::{AbilityExpr, AbilityId, TriggeredAbility};
use crate::expression::effects::EffectExpr;
use crate::expression::keyword::Keyword;
use crate::expression::values::{
    Characteristic, ConditionExpr, Duration, EventKind, ValueExpr, Zone,
};
use crate::schema::{CardDefinition, CardDefinitionId};

use super::events::{
    CardInstanceView, Command, EventCause, EventRecord, GameView, ModifierView, ObjectView,
};
use super::id::{
    AbilityInstanceId, CardInstanceId, EffectInstanceId, EventId, IdGenerator, KeywordGrantId,
    ModifierId, ObjectInstanceId, PaymentId, PaymentModifierId, PlayerId,
};
use super::keyword::KeywordGrant;
use super::modifier::{AmountTiming, ApplicationMode, Modifier, ModifierOperation, RuleModifier};
use super::payment::{PaymentModifier, PaymentModifierScope, PaymentProvenance};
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
    /// The turn the effect was created, for turn-relative durations.
    pub created_turn: u32,
    /// The event sequence position when the effect was created, forming the
    /// watermark for `UntilEvent` durations with
    /// [`GeneratedEffect::created_turn`] when `generation_event` is absent.
    pub created_sequence: u32,
    /// The recorded event whose resolution created the effect, if any. Its
    /// position is the watermark for `UntilEvent` durations, matching the
    /// modifier semantics.
    pub generation_event: Option<EventId>,
    /// The triggered ability this effect resolves, for floating and delayed
    /// triggers. The payload travels with the effect so it stays resolvable
    /// after the source card has left play.
    pub trigger: Option<TriggeredAbility>,
}

#[derive(Clone, Copy)]
enum ReplacementOrigin {
    Printed,
    Generated,
}

/// A stored replacement effect. It rewrites a proposed event node before
/// the node occurs; it is never applied as a post-event undo (CR 6.5).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReplacementEffect {
    /// The replacement instance identifier.
    pub id: EffectInstanceId,
    /// The object that created the replacement, if any.
    pub source: Option<ObjectInstanceId>,
    /// Whether this is a printed ability whose lifetime always ends with its
    /// source object, independently of its configured duration.
    pub from_printed_ability: bool,
    /// The controller of the replacement.
    pub controller: PlayerId,
    /// The proposed events this replacement may rewrite.
    pub applies_to: ConditionExpr,
    /// The rewriting clause; the affected player chooses whether it applies.
    pub effect: EffectExpr,
    /// How long the replacement exists.
    pub duration: Duration,
    /// The turn the replacement was created, for turn-relative durations.
    pub created_turn: u32,
    /// The event sequence position when the replacement was created.
    pub created_sequence: u32,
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
    /// A deck definition still carries an unencoded placeholder, so no
    /// game state can be created for it.
    UnencodedAbility {
        /// The card that still carries the placeholder.
        definition: CardDefinitionId,
        /// The printed ability or effect name that is not encoded.
        ability: String,
    },
    /// The value expression cannot be evaluated in the current engine state.
    UnsupportedValue(&'static str),
    /// The referenced event does not exist in the event log.
    UnknownEvent(EventId),
    /// A payment requested more ink drop counters than the player holds.
    InsufficientInkDropCounters {
        /// The counters the player actually holds.
        available: u32,
        /// The counters the payment requested.
        requested: u32,
    },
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
            Self::UnencodedAbility { definition, ability } => {
                write!(f, "card {definition} still has an unencoded placeholder for {ability:?}")
            }
            Self::UnsupportedValue(msg) => write!(f, "unsupported value: {msg}"),
            Self::UnknownEvent(id) => write!(f, "unknown event {id}"),
            Self::InsufficientInkDropCounters { available, requested } => write!(
                f,
                "insufficient ink drop counters: requested {requested}, available {available}"
            ),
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

/// Why the game ended (CR 2.3.3).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameEndReason {
    /// A player reached 20 or more lore at a game-state check
    /// (CR 1.8.1.1).
    LoreReached20,
    /// The active player ended their turn with no cards in their deck
    /// (CR 1.8.1.2).
    DeckOut,
}

/// The recorded end of the game. When several players' results are met in
/// the same check, turn order picks the winner (CR 1.8.4); for a deck-out,
/// the winner is the first remaining player in turn order (CR 2.3.3.2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameResult {
    /// The player who won.
    pub winner: PlayerId,
    /// Why the game ended.
    pub reason: GameEndReason,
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
    /// Replacement effects that rewrite proposed event nodes before they
    /// occur.
    pub replacements: BTreeMap<EffectInstanceId, ReplacementEffect>,
    /// Active characteristic modifiers.
    pub modifiers: BTreeMap<ModifierId, Modifier>,
    /// Active generated preventions of rules-governed actions.
    pub rule_modifiers: BTreeMap<ModifierId, RuleModifier>,
    /// Keywords granted to in-play objects by effects.
    pub keyword_grants: BTreeMap<KeywordGrantId, KeywordGrant>,
    /// Exerted ink cards; absent means the inkwell card is ready.
    pub exerted_ink: BTreeSet<CardInstanceId>,
    /// Ink drop counters held in each player's inkwell.
    pub ink_drop_counters: BTreeMap<PlayerId, u32>,
    /// Stored payment modifiers that adjust quoted costs.
    pub payment_modifiers: BTreeMap<PaymentModifierId, PaymentModifier>,
    /// Completed payments, in payment order.
    pub payment_history: Vec<super::planner::PaymentRecord>,
    /// Usage receipts that outlive a single resolution, keyed per ability or
    /// generated trigger. Once-per-turn receipts store the turn of their last
    /// successful resolution; exhaustion is observable by state checks.
    pub usage_receipts: BTreeMap<super::context::UsageKey, u32>,
    /// Current lore totals per player.
    pub lore: BTreeMap<PlayerId, u32>,
    /// The end of the game, once a state-based result has occurred. Terminal:
    /// the turn machine rejects every command afterwards.
    pub result: Option<GameResult>,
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
    keyword_grant_id_gen: IdGenerator<KeywordGrantId>,
    payment_id_gen: IdGenerator<PaymentId>,
    payment_modifier_id_gen: IdGenerator<PaymentModifierId>,
}

impl GameState {
    /// Creates a new game state for the given players.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Player`] when the player list is empty.
    pub fn new(seed: u64, players: &[Player]) -> Result<Self, GameStateError> {
        let player_ids: Vec<PlayerId> = players.iter().map(Player::id).collect();
        let lore = player_ids.iter().map(|&id| (id, 0)).collect();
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
            replacements: BTreeMap::new(),
            modifiers: BTreeMap::new(),
            rule_modifiers: BTreeMap::new(),
            keyword_grants: BTreeMap::new(),
            exerted_ink: BTreeSet::new(),
            ink_drop_counters: BTreeMap::new(),
            payment_modifiers: BTreeMap::new(),
            payment_history: Vec::new(),
            usage_receipts: BTreeMap::new(),
            lore,
            result: None,
            event_log: Vec::new(),
            event_sequence: 0,
            rng: DeterministicRng::new(seed),
            card_id_gen: IdGenerator::new(),
            object_id_gen: IdGenerator::new(),
            ability_id_gen: IdGenerator::new(),
            effect_id_gen: IdGenerator::new(),
            event_id_gen: IdGenerator::new(),
            modifier_id_gen: IdGenerator::new(),
            keyword_grant_id_gen: IdGenerator::new(),
            payment_id_gen: IdGenerator::new(),
            payment_modifier_id_gen: IdGenerator::new(),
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
        } else {
            self.zones.remove_card_from_zone(instance_id, current.zone, current.owner)?;
            if current.zone == Zone::Inkwell {
                // Leaving the inkwell ends the card's role as ink; a card
                // that returns later enters ready (CR 7.5.2).
                self.exerted_ink.remove(&instance_id);
            }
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
            self.refresh_printed_replacements(object_id)?;
            return Ok(());
        }

        self.zones.add_card_to_zone(instance_id, destination, destination_owner)?;
        if destination == Zone::Inkwell {
            // Ink enters facedown and ready (CR 7.5.2).
            self.exerted_ink.remove(&instance_id);
        }

        let instance =
            self.instances.get_mut(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        instance.controller = instance.owner;
        instance.location = Some(ZoneLocation { zone: destination, owner: destination_owner });
        instance.visibility =
            if destination == Zone::Inkwell { Visibility::FaceDown } else { visibility };
        Ok(())
    }

    /// Rebuilds printed replacements when an object's top card changes. Only
    /// the current top card supplies rules text; generated replacements are
    /// independent and may outlive that object.
    fn refresh_printed_replacements(
        &mut self,
        object_id: ObjectInstanceId,
    ) -> Result<(), GameStateError> {
        let controller = self
            .objects
            .get(&object_id)
            .ok_or(GameStateError::UnknownObject(object_id))?
            .controller;
        self.replacements.retain(|_, replacement| {
            !(replacement.from_printed_ability && replacement.source == Some(object_id))
        });
        let abilities = self.definition_of_object(object_id).map_or_else(Vec::new, |definition| {
            definition
                .abilities
                .iter()
                .filter_map(|expression| match expression {
                    AbilityExpr::Replacement(ability) => Some((**ability).clone()),
                    _ => None,
                })
                .collect()
        });
        for ability in abilities {
            self.create_replacement_with_origin(
                Some(object_id),
                controller,
                ability.applies_to,
                ability.effect,
                ability.duration,
                ReplacementOrigin::Printed,
            )?;
        }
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
            // Receipts die with their ability instance so storage stays
            // bounded by live abilities.
            self.usage_receipts.remove(&super::context::UsageKey::Ability(*ability_id));
        }
    }

    /// Removes gained effects targeting an object that left play, plus
    /// replacements whose source lifetime ended. Generated replacements with
    /// an independent duration may outlive their source.
    fn cleanup_object_gained_effects(&mut self, object_id: ObjectInstanceId) {
        self.modifiers.retain(|_, modifier| modifier.target != object_id);
        self.rule_modifiers.retain(|_, modifier| modifier.target != object_id);
        self.keyword_grants.retain(|_, grant| grant.target != object_id);
        self.replacements.retain(|_, replacement| {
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
        let id = self.ability_id_gen.next_id()?;
        let instance = AbilityInstance { id, source, ability_id, controller };
        self.ability_instances.insert(id, instance);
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
    /// `trigger` carries the ability the effect resolves when the effect is a
    /// floating or delayed trigger; pass `None` for modifiers and other
    /// payload-free generated effects.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] for durations whose
    /// expiry driver is not modeled (`While`, `UntilConsumed`), or
    /// [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_generated_effect(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        duration: Duration,
        trigger: Option<TriggeredAbility>,
        generation_event: Option<EventId>,
    ) -> Result<EffectInstanceId, GameStateError> {
        if matches!(duration, Duration::While(_) | Duration::UntilConsumed) {
            // Neither expiry driver exists: condition evaluation and
            // consumption tracking are not modeled for generated effects,
            // so creating one would silently never expire.
            return Err(GameStateError::UnsupportedValue(
                "duration is not yet modeled for generated effects",
            ));
        }
        if duration == Duration::DuringNextTurnOfTargetController {
            return Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.event_log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        let id = self.effect_id_gen.next_id()?;
        let effect = GeneratedEffect {
            id,
            source,
            controller,
            duration,
            created_turn: self.turn.number,
            created_sequence: self.event_sequence,
            generation_event,
            trigger,
        };
        self.generated_effects.insert(id, effect);
        Ok(id)
    }

    /// Stores a replacement effect that rewrites proposed event nodes
    /// before they occur (CR 6.5).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_replacement(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        applies_to: ConditionExpr,
        effect: EffectExpr,
        duration: Duration,
    ) -> Result<EffectInstanceId, GameStateError> {
        self.create_replacement_with_origin(
            source,
            controller,
            applies_to,
            effect,
            duration,
            ReplacementOrigin::Generated,
        )
    }

    fn create_replacement_with_origin(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        applies_to: ConditionExpr,
        effect: EffectExpr,
        duration: Duration,
        origin: ReplacementOrigin,
    ) -> Result<EffectInstanceId, GameStateError> {
        if duration == Duration::DuringNextTurnOfTargetController {
            return Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            ));
        }
        let id = self.effect_id_gen.next_id()?;
        let replacement = ReplacementEffect {
            id,
            source,
            from_printed_ability: matches!(origin, ReplacementOrigin::Printed),
            controller,
            applies_to,
            effect,
            duration,
            created_turn: self.turn.number,
            created_sequence: self.event_sequence,
        };
        self.replacements.insert(id, replacement);
        Ok(id)
    }

    /// The completed payment with `id`, if recorded.
    #[must_use]
    pub fn payment_record(&self, id: PaymentId) -> Option<&super::planner::PaymentRecord> {
        self.payment_history.iter().find(|record| record.id == id)
    }

    /// Issues the next event identifier.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn next_event_id(&mut self) -> Result<EventId, GameStateError> {
        Ok(self.event_id_gen.next_id()?)
    }

    /// Issues the next effect identifier for queued resolution work.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn next_effect_id(&mut self) -> Result<EffectInstanceId, GameStateError> {
        Ok(self.effect_id_gen.next_id()?)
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

    /// Returns the definition of the top card of an in-play object.
    #[must_use]
    pub fn definition_of_object(&self, object: ObjectInstanceId) -> Option<&CardDefinition> {
        let instance_id = self.objects.get(&object)?.top_instance()?;
        let instance = self.instances.get(&instance_id)?;
        self.definitions.get(&instance.definition_id)
    }

    /// Adds a characteristic modifier to `target`.
    ///
    /// `generation_event` is the recorded event whose resolution created the
    /// modifier; pass `None` for direct setup outside effect resolution.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in play,
    /// [`GameStateError::UnsupportedValue`] when `duration` needs turn
    /// sequencing or consumption tracking, [`GameStateError::UnknownEvent`]
    /// when `generation_event` is not in the event log, or
    /// [`GameStateError::Id`] when identifiers are exhausted.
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
        generation_event: Option<EventId>,
    ) -> Result<ModifierId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        if duration == Duration::UntilConsumed {
            // Consumption tracking belongs to the payment layer; a
            // characteristic modifier has no use count to exhaust.
            return Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for modifiers",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.event_log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        let id = self.modifier_id_gen.next_id()?;
        let source_object =
            source.and_then(|s| self.generated_effects.get(&s)).and_then(|e| e.source);
        let controller = source
            .and_then(|s| self.generated_effects.get(&s))
            .map_or(self.players.active(), |e| e.controller);
        let resolved = if timing == AmountTiming::ResolvedOnce {
            Some(
                i32::try_from(
                    self.evaluate_value_with(
                        &amount,
                        &super::eval::EvalScope::state_only(
                            source_object,
                            Some(target),
                            controller,
                        )
                        .with_excluded(&[id]),
                    )?,
                )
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
            generation_event,
            controller,
            self.turn.number,
            self.event_sequence,
        );
        self.modifiers.insert(id, modifier);
        Ok(id)
    }

    /// Adds a generated prevention of a rules-governed action on `target`.
    ///
    /// Rule modifiers are target-captured at resolution and carry no amount:
    /// while one is active, the action is prevented regardless of effects or
    /// rules that would otherwise permit it (CR 1.2.2).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in
    /// play, [`GameStateError::UnsupportedValue`] for consumption-tracked
    /// durations, [`GameStateError::UnknownEvent`] when `generation_event`
    /// is absent, or [`GameStateError::Id`] when identifiers are exhausted.
    pub fn add_rule_modifier(
        &mut self,
        target: ObjectInstanceId,
        permission: crate::expression::ability::Permission,
        source: Option<EffectInstanceId>,
        duration: Duration,
        generation_event: Option<EventId>,
    ) -> Result<ModifierId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        if duration == Duration::UntilConsumed {
            return Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for rule modifiers",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.event_log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        let id = self.modifier_id_gen.next_id()?;
        let controller = source
            .and_then(|source| self.generated_effects.get(&source))
            .map_or(self.players.active(), |effect| effect.controller);
        self.rule_modifiers.insert(
            id,
            RuleModifier {
                id,
                target,
                permission,
                source,
                duration,
                generation_event,
                controller,
                generation_turn: self.turn.number,
                generation_sequence: self.event_sequence,
            },
        );
        Ok(id)
    }

    /// Whether any active generated prevention denies `permission` to
    /// `object`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated.
    pub fn rule_modifier_prevents(
        &self,
        object: ObjectInstanceId,
        permission: crate::expression::ability::Permission,
    ) -> Result<bool, GameStateError> {
        for modifier in self.rule_modifiers.values() {
            if modifier.target == object
                && modifier.permission == permission
                && self.is_rule_modifier_active(modifier)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Grants a keyword instance to an in-play object.
    ///
    /// Duplicate grants of a non-valued keyword do not stack (CR 8.1.2):
    /// every grant is recorded, the keyword applies while any active grant
    /// covers it, and the longer duration therefore controls expiry. Valued
    /// keywords such as Challenger keep every instance, each contributing
    /// its own parameter.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in
    /// play, [`GameStateError::UnsupportedValue`] for
    /// [`Duration::UntilConsumed`], [`GameStateError::UnknownEvent`] when
    /// `generation_event` is not in the event log, or
    /// [`GameStateError::Id`] when identifiers are exhausted.
    #[allow(clippy::too_many_arguments)]
    pub fn grant_keyword(
        &mut self,
        target: ObjectInstanceId,
        keyword: Keyword,
        source: Option<ObjectInstanceId>,
        duration: Duration,
        controller: PlayerId,
        generation_event: Option<EventId>,
    ) -> Result<KeywordGrantId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        if duration == Duration::UntilConsumed {
            // Consumption tracking belongs to the payment layer; a keyword
            // grant has no use count to exhaust.
            return Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for keyword grants",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.event_log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        // CR 8.1.2: a non-valued keyword does not stack. When a duplicate
        // grant applies, the longer-duration instance applies and the other
        // ceases to exist; equal durations keep the incumbent grant.
        if !keyword.is_valued() {
            let incumbent = self.keyword_grants.values().find_map(|grant| {
                (grant.target == target && grant.keyword.kind() == keyword.kind())
                    .then_some((grant.id, grant.duration.clone()))
            });
            if let Some((incumbent_id, incumbent_duration)) = incumbent {
                if super::keyword::duration_outlasts(&duration, &incumbent_duration) {
                    self.keyword_grants.remove(&incumbent_id);
                } else {
                    return Ok(incumbent_id);
                }
            }
        }
        let id = self.keyword_grant_id_gen.next_id()?;
        self.keyword_grants.insert(
            id,
            KeywordGrant {
                id,
                target,
                keyword,
                source,
                duration,
                controller,
                created_turn: self.turn.number,
                created_sequence: self.event_sequence,
                generation_event,
            },
        );
        Ok(id)
    }

    /// Whether a generated effect's duration has ended.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the duration cannot be evaluated.
    pub(crate) fn is_generated_effect_expired(
        &self,
        effect: &GeneratedEffect,
    ) -> Result<bool, GameStateError> {
        match &effect.duration {
            // Active through the whole turn, including the End-of-Turn
            // phase; removal happens at the turn boundary per CR 3.4.
            Duration::ThisTurn => Ok(effect.created_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, effect.controller)?;
                Ok(self.turn.number > self.next_turn_of(target, effect.created_turn)?)
            }
            Duration::UntilStartOfNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, effect.controller)?;
                let next = self.next_turn_of(target, effect.created_turn)?;
                Ok(self.turn.number > next
                    || (self.turn.number == next && self.turn.phase != TurnPhase::StartOfTurn))
            }
            Duration::UntilEvent(query) => {
                // Same watermark rule as modifiers: the generating event's
                // position when known, otherwise creation — only events
                // strictly after the watermark can end the duration.
                let watermark = match effect.generation_event {
                    Some(event_id) => self
                        .event_log
                        .iter()
                        .find(|event| event.id == event_id)
                        .map_or((effect.created_turn, effect.created_sequence), |event| {
                            (event.turn_number, event.sequence)
                        }),
                    None => (effect.created_turn, effect.created_sequence),
                };
                Ok(self.event_occurs_after(query, effect.controller, watermark)?)
            }
            Duration::IndefiniteWhileSourceInPlay => Ok(match effect.source {
                Some(object) => !self.objects.contains_key(&object),
                None => false,
            }),
            Duration::DuringNextTurnOfTargetController => Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            )),
            Duration::UntilConsumed | Duration::While(_) => Ok(false),
        }
    }

    /// Removes generated effects whose durations have ended at the turn
    /// boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// effect set is left unchanged.
    pub(crate) fn expire_generated_effects(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for effect in self.generated_effects.values() {
            if !self.is_generated_effect_expired(effect)? {
                alive.insert(effect.id);
            }
        }
        self.generated_effects.retain(|id, _| alive.contains(id));
        // A removed effect can never resolve again, so its usage receipt is
        // dead weight. Receipts for live effects stay: they are the
        // historical record `usage_turn` queries.
        self.usage_receipts.retain(
            |key, _| !matches!(key, super::context::UsageKey::Effect(id) if !alive.contains(id)),
        );
        Ok(())
    }

    /// Removes replacement effects whose durations have ended at the turn
    /// boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// replacement set is left unchanged.
    pub(crate) fn expire_replacements(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for replacement in self.replacements.values() {
            let expired = match &replacement.duration {
                Duration::ThisTurn => replacement.created_turn != self.turn.number,
                Duration::DuringNextTurn(player_ref) => {
                    let target =
                        self.resolve_duration_player(*player_ref, replacement.controller)?;
                    self.turn.number > self.next_turn_of(target, replacement.created_turn)?
                }
                Duration::UntilStartOfNextTurn(player_ref) => {
                    let target =
                        self.resolve_duration_player(*player_ref, replacement.controller)?;
                    let next = self.next_turn_of(target, replacement.created_turn)?;
                    self.turn.number > next
                        || (self.turn.number == next && self.turn.phase != TurnPhase::StartOfTurn)
                }
                Duration::UntilEvent(query) => self.event_occurs_after(
                    query,
                    replacement.controller,
                    (replacement.created_turn, replacement.created_sequence),
                )?,
                Duration::IndefiniteWhileSourceInPlay => match replacement.source {
                    Some(object) => !self.objects.contains_key(&object),
                    None => false,
                },
                Duration::DuringNextTurnOfTargetController => {
                    return Err(GameStateError::UnsupportedValue(
                        "target-controller durations require an affected object",
                    ));
                }
                Duration::UntilConsumed | Duration::While(_) => false,
            };
            if !expired {
                alive.insert(replacement.id);
            }
        }
        self.replacements.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Removes modifiers whose durations have ended.
    ///
    /// Expiry differs from current application: a `DuringNextTurn` modifier
    /// applies nothing before its target turn without having ended, so this
    /// evaluates the duration's end rather than the current contribution.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// modifier set is left unchanged.
    pub fn expire_modifiers(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for modifier in self.modifiers.values() {
            if !self.is_modifier_expired(modifier)? {
                alive.insert(modifier.id);
            }
        }
        self.modifiers.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Removes rule modifiers whose durations have ended.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// modifier set is left unchanged.
    pub fn expire_rule_modifiers(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for modifier in self.rule_modifiers.values() {
            if !self.is_rule_modifier_expired(modifier)? {
                alive.insert(modifier.id);
            }
        }
        self.rule_modifiers.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Removes keyword grants whose durations have ended at the turn
    /// boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// grant set is left unchanged.
    pub fn expire_keyword_grants(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for grant in self.keyword_grants.values() {
            if !self.is_keyword_grant_expired(grant)? {
                alive.insert(grant.id);
            }
        }
        self.keyword_grants.retain(|id, _| alive.contains(id));
        Ok(())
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
    /// Returns [`GameStateError::Id`] when event identifiers are exhausted, or
    /// when a modifier duration cannot be evaluated during expiry. A failed
    /// advance leaves the state unchanged.
    pub fn advance_turn(&mut self) -> Result<EventId, GameStateError> {
        let mut candidate = self.clone();
        let event_id = candidate.advance_turn_in_place()?;
        *self = candidate;
        Ok(event_id)
    }

    fn advance_turn_in_place(&mut self) -> Result<EventId, GameStateError> {
        let previous = self.players.active();
        self.players.advance();
        let new_active = self.players.active();
        self.turn.active_player = new_active;
        self.turn.number += 1;
        self.turn.phase = TurnPhase::StartOfTurn;
        self.expire_modifiers()?;
        self.expire_rule_modifiers()?;
        self.expire_keyword_grants()?;
        self.expire_payment_modifiers()?;
        self.expire_generated_effects()?;
        self.expire_replacements()?;
        self.event_sequence = 0;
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
                // the card later leaves play.
                let event_source = if *destination == Zone::Play {
                    self.object_for_instance(*instance_id)
                } else {
                    None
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
            Vec::new(),
        )
    }

    /// Records a banishment with its subject's effective keyword snapshot.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_event_with_banishment_details(
        &mut self,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        cause: EventCause,
        controller: PlayerId,
        affected_cards: Vec<CardInstanceId>,
        challenge: Option<crate::state::events::ChallengeDamageMark>,
        subject_keywords: Vec<crate::expression::keyword::KeywordKind>,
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
            subject_keywords,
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
        subject_keywords: Vec<crate::expression::keyword::KeywordKind>,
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
            payment,
            challenge,
            subject_keywords,
            turn_number: self.turn.number,
            sequence: self.event_sequence,
        };
        self.event_log.push(event);
        Ok(id)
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
            self.exerted_ink.remove(&instance_id);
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
        Ok(inkwell.iter().copied().filter(move |id| !self.exerted_ink.contains(id)))
    }

    /// The number of ink drop counters in `player`'s inkwell.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub fn ink_drop_counter_count(&self, player: PlayerId) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        Ok(self.ink_drop_counters.get(&player).copied().unwrap_or(0))
    }

    /// The player's current lore total.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub fn lore_of(&self, player: PlayerId) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        Ok(self.lore.get(&player).copied().unwrap_or(0))
    }

    /// Adds lore to `player`, capped at `u32::MAX`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub fn gain_lore(&mut self, player: PlayerId, amount: u32) -> Result<(), GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        let current = self.lore.get(&player).copied().unwrap_or(0);
        self.lore.insert(player, current.saturating_add(amount));
        Ok(())
    }

    /// In-place version of lore loss used inside payment transactions;
    /// returns the amount actually lost, floored at zero. Callers must
    /// guarantee atomicity.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub(crate) fn remove_lore_in_place(
        &mut self,
        player: PlayerId,
        amount: u32,
    ) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        let current = self.lore.get(&player).copied().unwrap_or(0);
        let lost = current.min(amount);
        self.lore.insert(player, current - lost);
        Ok(lost)
    }

    /// The ink `player` can currently pay with: ready ink cards plus
    /// removable ink drop counters (CR 4.3.2.4).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game, or [`GameStateError::IntegerOverflow`] when the combined count
    /// does not fit in `u32`.
    pub fn available_ink(&self, player: PlayerId) -> Result<u32, GameStateError> {
        let ready = u32::try_from(self.ready_ink_cards(player)?.count())
            .map_err(|_| GameStateError::IntegerOverflow)?;
        let counters = self.ink_drop_counter_count(player)?;
        ready.checked_add(counters).ok_or(GameStateError::IntegerOverflow)
    }

    /// Adds `count` ink drop counters to `player`'s inkwell.
    ///
    /// Ink drop counters are a payment resource distinct from ink cards
    /// (CR 1.13.1.2).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game, or [`GameStateError::IntegerOverflow`] when the total would not
    /// fit in `u32`. A failed call leaves the state unchanged.
    pub fn add_ink_drop_counters(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.add_ink_drop_counters_in_place(player, count)?;
        *self = candidate;
        Ok(())
    }

    fn add_ink_drop_counters_in_place(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let current = self.ink_drop_counter_count(player)?;
        let total = current.checked_add(count).ok_or(GameStateError::IntegerOverflow)?;
        self.ink_drop_counters.insert(player, total);
        Ok(())
    }

    /// Removes `count` ink drop counters from `player`'s inkwell as a payment.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game, or [`GameStateError::InsufficientInkDropCounters`] when `player`
    /// holds fewer than `count` counters. A failed call leaves the state
    /// unchanged.
    pub fn remove_ink_drop_counters(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.remove_ink_drop_counters_in_place(player, count)?;
        *self = candidate;
        Ok(())
    }

    /// In-place version of [`GameState::remove_ink_drop_counters`] used inside
    /// payment transactions; callers must guarantee atomicity.
    pub(crate) fn remove_ink_drop_counters_in_place(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let current = self.ink_drop_counter_count(player)?;
        if current < count {
            return Err(GameStateError::InsufficientInkDropCounters {
                available: current,
                requested: count,
            });
        }
        self.ink_drop_counters.insert(player, current - count);
        Ok(())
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
            self.exerted_ink.remove(&instance_id);
        } else {
            self.exerted_ink.insert(instance_id);
        }
        Ok(())
    }

    /// Adds a payment modifier that adjusts the amount paid for matching
    /// costs.
    ///
    /// Negative adjustments reduce the quoted total. Payment modifiers never
    /// rewrite a declared cost (CR 1.5.4).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `controller` is not in
    /// the game, [`GameStateError::UnknownCard`] when a
    /// [`PaymentModifierScope::SpecificCard`] scope references an unknown
    /// instance, [`GameStateError::UnsupportedValue`] when `duration` needs
    /// turn sequencing, condition evaluation, or event tracking not yet
    /// modeled for payment modifiers, or [`GameStateError::Id`] when
    /// identifiers are exhausted.
    pub fn add_payment_modifier(
        &mut self,
        adjustment: i32,
        scope: PaymentModifierScope,
        controller: PlayerId,
        source: Option<EffectInstanceId>,
        duration: Duration,
    ) -> Result<PaymentModifierId, GameStateError> {
        if !self.players.contains(controller) {
            return Err(GameStateError::UnknownPlayer(controller));
        }
        if let PaymentModifierScope::SpecificCard { instance } = &scope {
            if !self.instances.contains_key(instance) {
                return Err(GameStateError::UnknownCard(*instance));
            }
        }
        if matches!(duration, Duration::While(_)) {
            // Evaluating a condition for a payment modifier needs a scope the
            // payment layer does not model yet.
            return Err(GameStateError::UnsupportedValue(
                "condition evaluation is not yet modeled for payment modifiers",
            ));
        }
        if duration == Duration::DuringNextTurnOfTargetController {
            return Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            ));
        }
        let id = self.payment_modifier_id_gen.next_id()?;
        let modifier = PaymentModifier {
            id,
            adjustment,
            scope,
            controller,
            source,
            duration,
            created_turn: self.turn.number,
            created_sequence: self.event_sequence,
        };
        self.payment_modifiers.insert(id, modifier);
        Ok(id)
    }

    /// Whether `modifier` currently applies.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_payment_modifier_active(
        &self,
        modifier: &PaymentModifier,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            // Active through the whole turn, including end-of-turn triggers;
            // removal happens at the turn boundary per CR 3.4.
            Duration::ThisTurn => Ok(modifier.created_turn == self.turn.number),
            // Consumption is the payment layer's decision when a quoted cost
            // is actually paid.
            Duration::UntilConsumed => Ok(true),
            Duration::UntilStartOfNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                let next = self.next_turn_of(target, modifier.created_turn)?;
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                Ok(self.turn.number == self.next_turn_of(target, modifier.created_turn)?)
            }
            Duration::UntilEvent(query) => {
                let watermark = (modifier.created_turn, modifier.created_sequence);
                Ok(!self.event_occurs_after(query, modifier.controller, watermark)?)
            }
            Duration::IndefiniteWhileSourceInPlay => Ok(match modifier.source {
                Some(effect_id) => match self.generated_effects.get(&effect_id) {
                    Some(effect) => match effect.source {
                        Some(object_id) => self.objects.contains_key(&object_id),
                        None => true,
                    },
                    None => false,
                },
                None => true,
            }),
            Duration::DuringNextTurnOfTargetController => Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            )),
            Duration::While(_) => Err(GameStateError::UnsupportedValue(
                "condition evaluation is not yet modeled for payment modifiers",
            )),
        }
    }

    /// Removes payment modifiers whose durations have ended.
    ///
    /// Like [`GameState::expire_modifiers`], this evaluates the duration's
    /// end rather than the current contribution.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// modifier set is left unchanged.
    fn expire_payment_modifiers(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for modifier in self.payment_modifiers.values() {
            if !self.is_payment_modifier_expired(modifier)? {
                alive.insert(modifier.id);
            }
        }
        self.payment_modifiers.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Whether a payment modifier's duration has ended, which differs from
    /// whether it currently applies for turn-relative durations.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_payment_modifier_expired(
        &self,
        modifier: &PaymentModifier,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            Duration::ThisTurn => Ok(modifier.created_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                Ok(self.turn.number > self.next_turn_of(target, modifier.created_turn)?)
            }
            Duration::UntilConsumed => Ok(false),
            Duration::IndefiniteWhileSourceInPlay
            | Duration::While(_)
            | Duration::UntilStartOfNextTurn(_)
            | Duration::UntilEvent(_) => Ok(!self.is_payment_modifier_active(modifier)?),
            Duration::DuringNextTurnOfTargetController => Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            )),
        }
    }

    /// Returns the payment modifiers that apply to `controller` playing
    /// `instance`, whose definition is `definition`, in identifier order.
    ///
    /// Expired or non-matching modifiers are skipped.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a modifier duration cannot be
    /// evaluated.
    pub fn applicable_payment_modifiers(
        &self,
        controller: PlayerId,
        instance: CardInstanceId,
        definition: &CardDefinition,
    ) -> Result<Vec<&PaymentModifier>, GameStateError> {
        let mut matching = Vec::new();
        for modifier in self.payment_modifiers.values() {
            if modifier.controller != controller {
                continue;
            }
            let scope_matches = match &modifier.scope {
                PaymentModifierScope::SpecificCard { instance: scoped } => *scoped == instance,
                PaymentModifierScope::NextCardPlayed { filter } => {
                    filter.map_or(true, |f| self.kind_matches(&definition.id, f))
                }
            };
            if scope_matches && self.is_payment_modifier_active(modifier)? {
                matching.push(modifier);
            }
        }
        Ok(matching)
    }

    /// The quoted total cost for `controller` playing `instance`: the
    /// declared cost plus every applicable payment modifier, floored at
    /// zero.
    ///
    /// The declared cost on `definition` is never rewritten (CR 1.5.4).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a modifier duration cannot be
    /// evaluated.
    pub fn quoted_cost(
        &self,
        controller: PlayerId,
        instance: CardInstanceId,
        definition: &CardDefinition,
    ) -> Result<i32, GameStateError> {
        let mut total = i32::from(definition.cost);
        for modifier in self.applicable_payment_modifiers(controller, instance, definition)? {
            total = total.saturating_add(modifier.adjustment);
        }
        let static_adjustment =
            i32::try_from(self.static_payment_adjustment(controller, instance, definition)?)
                .unwrap_or(i32::MIN);
        total = total.saturating_add(static_adjustment);
        Ok(total.max(0))
    }

    /// Issues the next payment identifier for the payment layer.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn next_payment_id(&mut self) -> Result<PaymentId, GameStateError> {
        Ok(self.payment_id_gen.next_id()?)
    }

    /// The player whose turn `turn_number` is, derived from turn order and
    /// the 1-based turn counter.
    ///
    /// # Panics
    ///
    /// Panics when `turn_number` is 0; turns are 1-based.
    #[must_use]
    pub fn turn_active_player(&self, turn_number: u32) -> PlayerId {
        assert!(turn_number > 0, "turn numbers are 1-based");
        let players = self.players.all();
        let offset = u64::from(turn_number - 1);
        let index =
            usize::try_from(offset % u64::try_from(players.len()).unwrap_or(u64::MAX)).unwrap_or(0);
        players[index]
    }

    /// The first turn after `after_turn` whose active player is `player`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// turn order.
    pub fn next_turn_of(&self, player: PlayerId, after_turn: u32) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        let total =
            u32::try_from(self.players.len()).map_err(|_| GameStateError::IntegerOverflow)?;
        let mut candidate = after_turn.checked_add(1).ok_or(GameStateError::IntegerOverflow)?;
        for _ in 0..total {
            if self.turn_active_player(candidate) == player {
                return Ok(candidate);
            }
            candidate = candidate.checked_add(1).ok_or(GameStateError::IntegerOverflow)?;
        }
        Err(GameStateError::UnknownPlayer(player))
    }

    /// Resolves the player a turn-relative duration refers to.
    ///
    /// `You` is the duration's controller; `Opponent` is the first opponent
    /// in turn order. Player sets and iteration have no meaning for a
    /// single-turn deadline.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] for player references
    /// that cannot name exactly one player for a duration.
    pub(crate) fn resolve_duration_player(
        &self,
        player_ref: crate::expression::values::PlayerRef,
        controller: PlayerId,
    ) -> Result<PlayerId, GameStateError> {
        use crate::expression::values::PlayerRef;
        match player_ref {
            PlayerRef::You => Ok(controller),
            PlayerRef::Opponent => {
                let opponents = self.players.opponents_of(controller)?;
                opponents
                    .first()
                    .copied()
                    .ok_or(GameStateError::UnsupportedValue("duration opponent has no player"))
            }
            PlayerRef::Any | PlayerRef::Iterated => Err(GameStateError::UnsupportedValue(
                "player reference not supported in turn-relative durations",
            )),
        }
    }

    /// Whether any event matching `query` was recorded strictly after the
    /// `(turn, sequence)` watermark.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the query cannot be evaluated.
    pub(crate) fn event_occurs_after(
        &self,
        query: &crate::expression::values::EventQuery,
        controller: PlayerId,
        watermark: (u32, u32),
    ) -> Result<bool, GameStateError> {
        for event in &self.event_log {
            if (event.turn_number, event.sequence) <= watermark {
                continue;
            }
            if self.event_satisfies(event, query, controller)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Enters the Main Phase from the Start-of-Turn Phase (CR 3.2 → 3.3).
    ///
    /// The turn machine drives this after the ready, set, and draw steps.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::InvalidMove`] when the current phase is not
    /// the Start-of-Turn Phase.
    pub fn begin_main_phase(&mut self) -> Result<(), GameStateError> {
        if self.turn.phase != TurnPhase::StartOfTurn {
            return Err(GameStateError::InvalidMove(
                "the Main Phase begins only from the Start-of-Turn Phase",
            ));
        }
        self.turn.phase = TurnPhase::Main;
        Ok(())
    }

    /// Enters the End-of-Turn Phase from the Main Phase (CR 3.3 → 3.4).
    ///
    /// The turn machine drives this when the active player ends their turn;
    /// `ThisTurn` modifiers stay active through the whole phase and are
    /// removed at the turn boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::InvalidMove`] when the current phase is not
    /// the Main Phase.
    pub fn begin_end_of_turn_phase(&mut self) -> Result<(), GameStateError> {
        if self.turn.phase != TurnPhase::Main {
            return Err(GameStateError::InvalidMove(
                "the End-of-Turn Phase begins only from the Main Phase",
            ));
        }
        self.turn.phase = TurnPhase::EndOfTurn;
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

    /// Marks a usage receipt as used, recording the current turn.
    ///
    /// Called by the resolver after a successful full resolution consumed
    /// the receipt; queueing does not consume usage receipts.
    pub fn mark_usage_used(&mut self, key: super::context::UsageKey) {
        self.usage_receipts.insert(key, self.turn.number);
    }

    /// Whether a once-per-turn usage receipt is spent this turn.
    #[must_use]
    pub fn usage_used_this_turn(&self, key: super::context::UsageKey) -> bool {
        self.usage_receipts.get(&key).is_some_and(|&turn| turn == self.turn.number)
    }

    /// The turn a usage receipt was last consumed, if it ever was.
    #[must_use]
    pub fn usage_turn(&self, key: super::context::UsageKey) -> Option<u32> {
        self.usage_receipts.get(&key).copied()
    }

    /// Applies a single transition for [`ZoneTransitionBatch`].
    fn apply_transition(&mut self, transition: &ZoneTransition) -> Result<(), GameStateError> {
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
    use crate::expression::ability::{ConditionTiming, TriggeredAbility};
    use crate::expression::effects::EffectExpr;
    use crate::expression::values::{
        CardQuery, ConditionExpr, CountSource, EventQuery, KindFilter, PaymentKind, PaymentPurpose,
        PlayerRef, Predicate, ReferenceExpr, TriggerExpr, UsagePolicy, ValueExpr,
    };
    use crate::schema::CardKind;
    use crate::state::eval::EvalScope;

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
            .create_generated_effect(Some(object), PlayerId::new(1), Duration::ThisTurn, None, None)
            .expect("effect");

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        assert!(!state.ability_instances.contains_key(&ability));
        assert!(state.generated_effects.contains_key(&effect));
    }

    #[test]
    fn generated_effects_reject_durations_without_an_expiry_driver() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");

        for duration in
            [Duration::UntilConsumed, Duration::While(Box::new(ConditionExpr::All(Vec::new())))]
        {
            assert!(
                matches!(
                    state.create_generated_effect(None, PlayerId::new(1), duration, None, None),
                    Err(GameStateError::UnsupportedValue(_))
                ),
                "a generated effect without an expiry driver must fail loudly"
            );
        }
        assert!(state.generated_effects.is_empty());
    }

    #[test]
    fn expiring_a_generated_effect_sweeps_its_usage_receipt() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");

        let effect = state
            .create_generated_effect(None, PlayerId::new(1), Duration::ThisTurn, None, None)
            .expect("create effect");
        let key = crate::state::context::UsageKey::Effect(effect);
        state.mark_usage_used(key);
        assert_eq!(state.usage_turn(key), Some(1));

        state.advance_turn().expect("turn boundary sweeps the effect");
        assert!(state.generated_effects.is_empty(), "the effect expired");
        assert_eq!(
            state.usage_turn(key),
            None,
            "a dead effect's receipt can never matter again and is swept with it",
        );
    }

    #[test]
    fn floating_trigger_keeps_its_payload_after_source_leaves_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-source", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create card");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let object = state.object_for_instance(card).expect("in play");

        let trigger = TriggeredAbility {
            id: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            usage_policy: UsagePolicy::OncePerTurn,
        };
        let effect = state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                Duration::ThisTurn,
                Some(trigger.clone()),
                None,
            )
            .expect("floating trigger");

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        // The payload travels with the generated effect; resolution must not
        // depend on the source card still being in play.
        let stored = state.generated_effects.get(&effect).expect("effect survives");
        assert_eq!(stored.trigger.as_ref().expect("payload"), &trigger);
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
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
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

    use crate::expression::keyword::KeywordKind;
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
                None,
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
            .create_generated_effect(
                Some(source_object),
                PlayerId::new(1),
                Duration::ThisTurn,
                None,
                None,
            )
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
                None,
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
                None,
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
                None,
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
                None,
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
            .create_generated_effect(
                Some(source_object),
                PlayerId::new(1),
                Duration::ThisTurn,
                None,
                None,
            )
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
                None,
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
                None,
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
                None,
            )
            .expect("add");

        let view = state.view_for(PlayerId::new(1)).expect("view");
        assert_eq!(view.modifiers.len(), 1);
        assert_eq!(view.modifiers[0].amount, Some(3));
    }

    fn card_query(zone: Zone, owner: PlayerRef, card_type: KindFilter) -> CardQuery {
        CardQuery {
            keyword: None,
            zone,
            owner,
            card_type,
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
        }
    }

    fn count_for(
        state: &GameState,
        query: CardQuery,
        controller: PlayerId,
        target: ObjectInstanceId,
    ) -> Result<i64, GameStateError> {
        state.evaluate_value(
            &ValueExpr::Count(Box::new(CountSource::Query(Box::new(query)))),
            None,
            Some(target),
            controller,
        )
    }

    /// Sets up a two-player game with one face-up character per player, each
    /// controlling their own object. Returns the state and both objects.
    fn two_player_play_state() -> (GameState, ObjectInstanceId, ObjectInstanceId) {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        for player in [PlayerId::new(1), PlayerId::new(2)] {
            let card = state.create_instance(def.id.clone(), player).expect("create");
            state
                .place_card(card, Zone::Play, player, Visibility::FaceUp, Some(player))
                .expect("play");
        }
        let first = state.objects.keys().next().copied().expect("one object");
        let second = state.objects.keys().nth(1).copied().expect("two objects");
        (state, first, second)
    }

    #[test]
    fn in_play_count_counts_stack_once_and_skips_facedown() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let facedown = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");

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
            .place_card(
                facedown,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play facedown");

        let object = state.object_for_instance(bottom).expect("object");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        // Two face-up cards in one stack count as a single in-play character;
        // the facedown object is not in play at all.
        let count = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::Any, KindFilter::Character),
            PlayerId::new(1),
            object,
        )
        .expect("count");
        assert_eq!(count, 1);
    }

    #[test]
    fn in_play_count_filters_by_controller() {
        let (state, first, _) = two_player_play_state();

        let yours = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::You, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count you");
        let opponents = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::Opponent, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count opponent");
        let any = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::Any, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count any");

        assert_eq!(yours, 1);
        assert_eq!(opponents, 1);
        assert_eq!(any, 2);
    }

    #[test]
    fn discard_count_filters_by_zone_owner() {
        let (mut state, first, _) = two_player_play_state();
        let def = character_definition("test-extra", 1, 1, 1);
        state.add_definition(def.clone());

        for player in [PlayerId::new(1), PlayerId::new(2)] {
            let card = state.create_instance(def.id.clone(), player).expect("create");
            state
                .place_card(card, Zone::Discard, player, Visibility::FaceUp, None)
                .expect("discard");
        }

        let yours = count_for(
            &state,
            card_query(Zone::Discard, PlayerRef::You, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count you");
        let any = count_for(
            &state,
            card_query(Zone::Discard, PlayerRef::Any, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count any");

        assert_eq!(yours, 1);
        assert_eq!(any, 2);
    }

    #[test]
    fn counting_cards_in_the_bag_is_rejected() {
        let (state, first, _) = two_player_play_state();
        let result = count_for(
            &state,
            card_query(Zone::Bag, PlayerRef::Any, KindFilter::Any),
            PlayerId::new(1),
            first,
        );
        assert!(matches!(result, Err(GameStateError::UnsupportedValue(_))));
    }

    #[test]
    fn until_consumed_modifiers_are_rejected_but_turn_durations_are_accepted() {
        let (mut state, first, _) = two_player_play_state();
        let result = state.add_modifier(
            first,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(1),
            AmountTiming::Continuous,
            None,
            Duration::UntilConsumed,
            ApplicationMode::AppliedAtResolution,
            None,
        );
        assert!(matches!(result, Err(GameStateError::UnsupportedValue(_))));
        assert!(state.modifiers.is_empty());

        // Turn-sequenced and event-scoped durations are created and evaluated
        // by the state engine now; see the duration expiry tests.
        for duration in [
            Duration::UntilStartOfNextTurn(PlayerRef::You),
            Duration::DuringNextTurn(PlayerRef::You),
            Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                kind: KindFilter::Character,
            })),
        ] {
            state
                .add_modifier(
                    first,
                    Characteristic::Strength,
                    ModifierOperation::Add,
                    ValueExpr::Fixed(1),
                    AmountTiming::Continuous,
                    None,
                    duration,
                    ApplicationMode::AppliedAtResolution,
                    None,
                )
                .expect("turn-sequenced duration is accepted");
        }
        assert_eq!(state.modifiers.len(), 3);
    }

    #[test]
    fn unsupported_while_condition_fails_loudly() {
        let (mut state, first, _) = two_player_play_state();
        let condition = ConditionExpr::Predicate(Predicate::CardExists(Box::new(card_query(
            Zone::Bag,
            PlayerRef::Any,
            KindFilter::Any,
        ))));
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::While(Box::new(condition)),
                ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("while durations are creatable");

        assert!(state.effective_characteristic(first, Characteristic::Strength).is_err());
        assert!(state.expire_modifiers().is_err());
        // The failed expiry leaves the modifier set unchanged.
        assert_eq!(state.modifiers.len(), 1);
    }

    #[test]
    fn this_turn_modifier_stays_active_through_end_of_turn() {
        let (mut state, first, _) = two_player_play_state();
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add");

        state.turn.phase = TurnPhase::EndOfTurn;
        // End-of-turn triggers may still read the modified value per CR 3.4.
        assert_eq!(
            state.effective_characteristic(first, Characteristic::Strength).expect("eff"),
            5
        );

        state.advance_turn().expect("advance");
        assert!(state.modifiers.is_empty());
        assert_eq!(
            state.effective_characteristic(first, Characteristic::Strength).expect("eff after"),
            3
        );
    }

    #[test]
    fn failed_move_object_leaves_state_unchanged() {
        let (mut state, first, _) = two_player_play_state();
        let before = state.clone();

        let result = state.move_object(first, Zone::Discard, PlayerId::new(99), Visibility::FaceUp);

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn failed_shift_leaves_state_unchanged() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let before = state.clone();

        let unknown_object = ObjectInstanceId::new(999);
        let result =
            state.shift_card_onto_object(unknown_object, top, Visibility::FaceUp, PlayerId::new(1));

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn shift_rejects_unknown_controller() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let object = state.object_for_instance(bottom).expect("object");

        let result =
            state.shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(99));
        assert!(matches!(result, Err(GameStateError::UnknownPlayer(_))));
    }

    #[test]
    fn keyword_grants_reject_unknown_targets_and_consumption_durations() {
        let (mut state, first, _) = two_player_play_state();

        let unknown = state.grant_keyword(
            ObjectInstanceId::new(999),
            Keyword::Evasive,
            None,
            Duration::ThisTurn,
            PlayerId::new(1),
            None,
        );
        assert!(matches!(unknown, Err(GameStateError::UnknownObject(_))));

        let consumed = state.grant_keyword(
            first,
            Keyword::Evasive,
            None,
            Duration::UntilConsumed,
            PlayerId::new(1),
            None,
        );
        assert!(matches!(consumed, Err(GameStateError::UnsupportedValue(_))));
        assert!(state.keyword_grants.is_empty());
    }

    #[test]
    fn granted_keywords_expire_at_the_turn_boundary() {
        let (mut state, first, _) = two_player_play_state();
        state
            .grant_keyword(
                first,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("grant");

        assert!(state.has_keyword(first, KeywordKind::Evasive).expect("query"));
        state.expire_keyword_grants().expect("expire");
        assert!(
            state.has_keyword(first, KeywordKind::Evasive).expect("query"),
            "a ThisTurn grant stays active through its turn"
        );

        state.advance_turn().expect("advance");
        assert!(!state.has_keyword(first, KeywordKind::Evasive).expect("query"));
        assert_eq!(
            state.active_keyword_grants(first).expect("grants"),
            Vec::<&KeywordGrant>::new()
        );
    }

    #[test]
    fn duplicate_non_numeric_grants_do_not_stack_and_the_longer_duration_controls_expiry() {
        let (mut state, first, second) = two_player_play_state();
        // Two Evasive grants: the first ends this turn, the second lasts
        // while the other character (the granting effect's source) stays in
        // play. CR 8.1.2: the longer duration applies, the other ceases to
        // exist.
        let short = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("short grant");
        let long = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                Some(second),
                Duration::IndefiniteWhileSourceInPlay,
                PlayerId::new(1),
                None,
            )
            .expect("long grant");
        assert_ne!(short, long, "the longer grant replaced the shorter one");
        assert_eq!(state.active_keyword_grants(first).expect("grants").len(), 1);

        state.advance_turn().expect("advance");
        assert!(state.has_keyword(first, KeywordKind::Evasive).expect("query"));
        assert_eq!(state.active_keyword_grants(first).expect("grants").len(), 1);

        // When the longer grant's source leaves play, the keyword ends.
        state
            .move_object(second, Zone::Discard, PlayerId::new(2), Visibility::FaceUp)
            .expect("remove source");
        assert!(!state.objects.contains_key(&second));
        assert!(!state.has_keyword(first, KeywordKind::Evasive).expect("query"));
    }

    #[test]
    fn a_shorter_duplicate_grant_ceases_to_exist() {
        let (mut state, first, second) = two_player_play_state();
        let indefinite = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                Some(second),
                Duration::IndefiniteWhileSourceInPlay,
                PlayerId::new(1),
                None,
            )
            .expect("indefinite grant");
        let short = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("short grant");

        assert_eq!(short, indefinite, "the shorter duplicate kept the incumbent");
        assert_eq!(state.active_keyword_grants(first).expect("grants").len(), 1);

        state.advance_turn().expect("advance");
        assert!(
            state.has_keyword(first, KeywordKind::Evasive).expect("query"),
            "the shorter grant did not shorten the keyword's lifetime"
        );
    }

    #[test]
    fn challenger_bonuses_stack_across_configured_and_granted_instances() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let mut def = character_definition("test-lion", 3, 4, 1);
        def.keywords = vec![Keyword::Challenger(2)];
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
            .grant_keyword(
                object,
                Keyword::Challenger(3),
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("grant three");
        state
            .grant_keyword(
                object,
                Keyword::Challenger(1),
                None,
                Duration::IndefiniteWhileSourceInPlay,
                PlayerId::new(1),
                None,
            )
            .expect("grant one");

        assert_eq!(state.challenger_bonus(object).expect("bonus"), 6);

        state.advance_turn().expect("advance");
        assert_eq!(
            state.challenger_bonus(object).expect("bonus"),
            3,
            "the configured +2 and the indefinite +1 remain"
        );
    }

    #[test]
    fn failed_extract_leaves_state_unchanged() {
        let (mut state, first, _) = two_player_play_state();
        let before = state.clone();

        let result = state.extract_top_card(
            first,
            Zone::Discard,
            PlayerId::new(99),
            Visibility::FaceUp,
            None,
        );

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn modifiers_do_not_outlive_their_target() {
        let (mut state, first, _) = two_player_play_state();
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::IndefiniteWhileSourceInPlay,
                ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add");
        assert_eq!(state.modifiers.len(), 1);

        state
            .move_object(first, Zone::Discard, PlayerId::new(1), Visibility::FaceUp)
            .expect("move");

        assert!(state.modifiers.is_empty());
    }

    #[test]
    fn generation_event_must_be_a_recorded_event() {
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
        let object = state.object_for_instance(card).expect("object");
        let recorded = state.event_log.last().expect("event").id;

        let bogus = state.add_modifier(
            object,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(1),
            AmountTiming::Continuous,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            Some(EventId::new(999)),
        );
        assert!(matches!(bogus, Err(GameStateError::UnknownEvent(_))));

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                Some(recorded),
            )
            .expect("recorded event is valid provenance");

        let modifier = state.modifiers.values().next().expect("modifier");
        assert_eq!(modifier.generation_event, Some(recorded));
    }

    #[test]
    fn add_modifier_does_not_consume_event_ids() {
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
        let object = state.object_for_instance(card).expect("object");
        let first_event = state.event_log.last().expect("event").id;

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add");

        state.advance_turn().expect("advance");
        let second_event = state.event_log.last().expect("event").id;
        assert_eq!(second_event.get(), first_event.get() + 1);
    }

    #[test]
    fn event_sequence_restarts_each_turn() {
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

        let first = state.event_log.last().expect("event");
        assert_eq!(first.turn_number, 1);
        assert_eq!(first.sequence, 1);

        state.advance_turn().expect("advance");
        let advanced = state.event_log.last().expect("event");
        assert_eq!(advanced.turn_number, 2);
        assert_eq!(advanced.sequence, 1);
    }

    #[test]
    fn failed_advance_turn_leaves_state_unchanged() {
        let (mut state, first, _) = two_player_play_state();
        let condition = ConditionExpr::Predicate(Predicate::CardExists(Box::new(card_query(
            Zone::Bag,
            PlayerRef::Any,
            KindFilter::Any,
        ))));
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::While(Box::new(condition)),
                ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add");
        let before = state.clone();

        assert!(state.advance_turn().is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn move_event_controller_is_the_cards_controller() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        // Player 2 controls the object even though player 1 is active.
        let card = state.create_instance(def.id.clone(), PlayerId::new(2)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(2),
                Visibility::FaceUp,
                Some(PlayerId::new(2)),
            )
            .expect("play");
        assert_eq!(state.players.active(), PlayerId::new(1));

        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Discard,
                destination_owner: PlayerId::new(2),
                visibility: Visibility::FaceUp,
                controller: None,
            })
            .expect("move");

        let event = state.event_log.last().expect("event");
        assert_eq!(event.controller, PlayerId::new(2));
    }

    #[test]
    fn play_event_controller_is_the_new_controller() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        // Player 1 owns the card but it enters play under player 2's control.
        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(2),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(2)),
            })
            .expect("play");

        let event = state.event_log.last().expect("event");
        assert_eq!(event.controller, PlayerId::new(2));
    }

    fn inked_state() -> (GameState, CardInstanceId, CardInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let first = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let second = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink card");
        }
        (state, first, second)
    }

    #[test]
    fn ink_enters_ready_and_exerted_ink_stays_in_the_inkwell() {
        let (mut state, first, _second) = inked_state();

        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 2);
        state.exert_ink(first).expect("exert ink");
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 1);
        assert_eq!(state.ready_ink_cards(PlayerId::new(1)).expect("ready").count(), 1);
        // The exerted card is still physically in the inkwell (CR 4.3.2.4).
        assert_eq!(
            state.zones.cards_in_zone(Zone::Inkwell, PlayerId::new(1)).expect("inkwell").len(),
            2
        );

        state.ready_ink(first).expect("ready ink");
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 2);
        assert!(state.exerted_ink.is_empty());
    }

    #[test]
    fn ink_leaving_the_inkwell_enters_ready_again_when_returned() {
        let (mut state, first, _) = inked_state();
        state.exert_ink(first).expect("exert ink");

        state
            .move_card(first, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("leave inkwell");
        state
            .move_card(first, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("return to inkwell");

        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 2);
        assert!(state.exerted_ink.is_empty());
    }

    #[test]
    fn ink_readiness_requires_a_card_in_the_inkwell() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        assert!(matches!(
            state.exert_ink(card),
            Err(GameStateError::InvalidMove("ink readiness applies only to cards in an inkwell"))
        ));
    }

    #[test]
    fn object_exertion_round_trips() {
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

        state.exert_object(object).expect("exert");
        assert!(!state.objects.get(&object).expect("object").ready);
        state.ready_object(object).expect("ready");
        assert!(state.objects.get(&object).expect("object").ready);
        assert!(matches!(
            state.exert_object(ObjectInstanceId::new(999)),
            Err(GameStateError::UnknownObject(_))
        ));
    }

    #[test]
    fn ink_drop_counters_reject_overdraw_without_losing_counters() {
        let (mut state, _, _) = inked_state();
        state.add_ink_drop_counters(PlayerId::new(1), 3).expect("add counters");

        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1)).expect("count"), 3);
        state.remove_ink_drop_counters(PlayerId::new(1), 2).expect("remove");
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1)).expect("count"), 1);

        let error = state
            .remove_ink_drop_counters(PlayerId::new(1), 2)
            .expect_err("cannot overdraw counters");
        assert_eq!(
            error,
            GameStateError::InsufficientInkDropCounters { available: 1, requested: 2 }
        );
        // A failed removal leaves the state unchanged.
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1)).expect("count"), 1);
        assert!(matches!(
            state.ink_drop_counter_count(PlayerId::new(2)),
            Err(GameStateError::UnknownPlayer(_))
        ));
    }

    #[test]
    fn available_ink_combines_ready_ink_cards_and_counters() {
        let (mut state, first, _) = inked_state();
        state.add_ink_drop_counters(PlayerId::new(1), 2).expect("add counters");
        state.exert_ink(first).expect("exert one ink card");

        // One ready ink card plus two ink drop counters.
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 3);
    }

    #[test]
    fn payment_modifier_reduces_quote_without_rewriting_declared_cost() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: Some(KindFilter::Character) },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
            )
            .expect("add modifier");

        assert_eq!(definition.cost, 3);
        let quoted = state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote");
        assert_eq!(quoted, 2);
        // The declared cost and the stored modifier are untouched by quoting.
        assert_eq!(state.definition(&definition.id).expect("definition").cost, 3);
        assert_eq!(state.payment_modifiers.len(), 1);
    }

    #[test]
    fn quoted_cost_floors_at_zero() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -5,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
            )
            .expect("add modifier");

        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 0);
    }

    #[test]
    fn this_turn_payment_modifier_expires_at_the_turn_boundary() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
            )
            .expect("add modifier");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 2);

        state.advance_turn().expect("advance");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 3);
        assert!(state.payment_modifiers.is_empty());
    }

    #[test]
    fn until_consumed_payment_modifier_survives_the_turn_boundary() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
            )
            .expect("add modifier");

        state.advance_turn().expect("advance");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 2);
        assert_eq!(state.payment_modifiers.len(), 1);
    }

    #[test]
    fn payment_modifier_scope_filters_controller_and_card() {
        let (mut state, card, other) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::SpecificCard { instance: card },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
            )
            .expect("add modifier");

        // Specific-card scope matches only that instance.
        let modifiers =
            state.applicable_payment_modifiers(PlayerId::new(1), card, &definition).expect("match");
        assert_eq!(modifiers.len(), 1);
        let modifiers = state
            .applicable_payment_modifiers(PlayerId::new(1), other, &definition)
            .expect("no match");
        assert_eq!(modifiers, Vec::<&PaymentModifier>::new());
        // Controller filtering: the modifier belongs to player 1 only.
        let modifiers = state
            .applicable_payment_modifiers(PlayerId::new(2), card, &definition)
            .expect("other controller");
        assert_eq!(modifiers, Vec::<&PaymentModifier>::new());
    }

    #[test]
    fn payment_modifier_rejects_unsupported_durations_and_unknown_cards() {
        let (mut state, _, _) = inked_state();
        assert!(matches!(
            state.add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::While(Box::new(ConditionExpr::All(Vec::new()))),
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.add_payment_modifier(
                -1,
                PaymentModifierScope::SpecificCard { instance: CardInstanceId::new(999) },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
            ),
            Err(GameStateError::UnknownCard(_))
        ));
    }

    #[test]
    fn payment_queries_distinguish_paid_ink_from_other_removal() {
        let (mut state, _, _) = inked_state();
        let payment_id = state.next_payment_id().expect("payment id");
        let first_event_id = state.next_event_id().expect("event id");
        let second_event_id = state.next_event_id().expect("event id");

        // Ink paid for playing an action.
        state.event_log.push(EventRecord {
            id: first_event_id,
            kind: EventKind::PlayedCard,
            source: None,
            cause: EventCause::Command,
            controller: PlayerId::new(1),
            affected_cards: Vec::new(),
            affected_players: Vec::new(),
            origin: None,
            destination: None,
            ability: None,
            effect: None,
            payment: Some(PaymentProvenance {
                id: payment_id,
                purpose: PaymentPurpose::PlayAction,
                used_ink_cards: true,
                used_ink_drop_counters: false,
            }),
            challenge: None,
            subject_keywords: Vec::new(),
            turn_number: 1,
            sequence: 1,
        });
        // Ink drop counters removed as part of an alternate cost.
        state.event_log.push(EventRecord {
            id: second_event_id,
            kind: EventKind::CardLeftPlay,
            source: None,
            cause: EventCause::Ability,
            controller: PlayerId::new(1),
            affected_cards: Vec::new(),
            affected_players: Vec::new(),
            origin: None,
            destination: None,
            ability: None,
            effect: None,
            payment: Some(PaymentProvenance {
                id: payment_id,
                purpose: PaymentPurpose::AlternateCost,
                used_ink_cards: false,
                used_ink_drop_counters: true,
            }),
            challenge: None,
            subject_keywords: Vec::new(),
            turn_number: 1,
            sequence: 2,
        });

        let ink_paid = ValueExpr::EventExists(EventQuery::WasPaymentUsed {
            payment: PaymentKind::Ink,
            purpose: PaymentPurpose::PlayAction,
        });
        let counters_for_play = ValueExpr::EventExists(EventQuery::WasPaymentUsed {
            payment: PaymentKind::InkDrop,
            purpose: PaymentPurpose::PlayAction,
        });
        let counters_for_shift = ValueExpr::EventExists(EventQuery::WasPaymentUsed {
            payment: PaymentKind::InkDrop,
            purpose: PaymentPurpose::AlternateCost,
        });

        assert_ne!(
            state
                .evaluate_value_with(
                    &ink_paid,
                    &EvalScope::state_only(None, Some(ObjectInstanceId::new(1)), PlayerId::new(1))
                )
                .expect("evaluate"),
            0
        );
        assert_eq!(
            state
                .evaluate_value_with(
                    &counters_for_play,
                    &EvalScope::state_only(None, Some(ObjectInstanceId::new(1)), PlayerId::new(1))
                )
                .expect("evaluate"),
            0
        );
        assert_ne!(
            state
                .evaluate_value_with(
                    &counters_for_shift,
                    &EvalScope::state_only(None, Some(ObjectInstanceId::new(1)), PlayerId::new(1))
                )
                .expect("evaluate"),
            0
        );
    }
}
