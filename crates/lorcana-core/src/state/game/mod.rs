//! The game state container and the operations that mutate it.
//!
//! [`GameState`] owns cards, objects, zones, ability instances, and generated
//! effects. Mutations are deterministic and validate before committing; this
//! module does not implement turn actions or the resolution machine.

use serde::{Deserialize, Serialize};

mod effects;
mod events;
mod objects;
mod payment;
mod resources;
mod turn;
mod zones;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use crate::expression::ability::{AbilityId, TriggeredAbility};
use crate::expression::effects::EffectExpr;
use crate::expression::values::{ConditionExpr, Duration, Zone};
use crate::schema::{CardDefinition, CardDefinitionId};

use super::events::EventRecord;
use super::id::{
    AbilityInstanceId, CardInstanceId, EffectInstanceId, EventId, IdGenerator, KeywordGrantId,
    ModifierId, ObjectInstanceId, PaymentId, PaymentModifierId, PlayerId,
};
use super::keyword::KeywordGrant;
use super::modifier::{Modifier, RuleModifier};
use super::payment::PaymentModifier;
use super::player::{Player, PlayerOrder, PlayerOrderError};
use super::rng::DeterministicRng;
use super::stack::Object;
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
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct ZoneLocation {
    /// The zone the card occupies.
    pub zone: Zone,
    /// The player whose copy of the zone holds the card.
    pub owner: PlayerId,
}

/// The challenge currently in progress, recorded from its declaration to
/// its end step (CR 4.6.4-4.6.7) so state-driven evaluation can see the
/// window the machine's stage alone cannot expose.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActiveChallenge {
    /// The object that declared the challenge.
    pub challenger: ObjectInstanceId,
    /// The object being challenged.
    pub defender: ObjectInstanceId,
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
    /// The granted ability's full definition, when the instance was created
    /// by a grant rather than read from a printed card. The granting card's
    /// definition supplies it at grant time, so the granted ability keeps
    /// resolving after its granter leaves play.
    pub granted: Option<crate::expression::ability::AbilityExpr>,
    /// The generated effect anchoring the grant's duration, when the
    /// instance came from a grant. The instance dies with it; printed
    /// triggers carry no anchor and die with their object.
    pub grant_effect: Option<EffectInstanceId>,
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
    /// The bindings the created trigger snapshots at creation, for delayed
    /// wordings whose "them" must outlive the creating resolution. Queued
    /// trigger contexts carry this map; resolution seeds it.
    pub bindings: BTreeMap<crate::expression::values::BindingId, crate::state::context::Binding>,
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
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnPhase {
    /// Start-of-turn ready, set, and draw.
    StartOfTurn,
    /// Main phase, where most actions happen.
    Main,
    /// End-of-turn triggers, expiry, and final checks.
    EndOfTurn,
}

/// Current turn and phase.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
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
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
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
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameResult {
    /// The player who won.
    pub winner: PlayerId,
    /// Why the game ended.
    pub reason: GameEndReason,
}

/// The nine private ID generators, grouped for construction.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct IdGenerators {
    card: IdGenerator<CardInstanceId>,
    object: IdGenerator<ObjectInstanceId>,
    ability: IdGenerator<AbilityInstanceId>,
    effect: IdGenerator<EffectInstanceId>,
    event: IdGenerator<EventId>,
    modifier: IdGenerator<ModifierId>,
    keyword_grant: IdGenerator<KeywordGrantId>,
    payment: IdGenerator<PaymentId>,
    payment_modifier: IdGenerator<PaymentModifierId>,
}

/// Stored payment modifiers and completed payments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentLedger {
    /// Stored payment modifiers that adjust quoted costs.
    pub modifiers: BTreeMap<PaymentModifierId, PaymentModifier>,
    /// Completed payments, in payment order.
    pub history: Vec<super::planner::PaymentRecord>,
}

/// Per-player lore totals and inkwell resources.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerResources {
    /// Current lore totals per player.
    pub lore: BTreeMap<PlayerId, u32>,
    /// Ink drop counters held in each player's inkwell.
    pub ink_drop_counters: BTreeMap<PlayerId, u32>,
    /// Exerted ink cards; absent means the inkwell card is ready.
    pub exerted_ink: BTreeSet<CardInstanceId>,
}

/// Generated and replacement effects with bounded lifetimes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DurationRegistry {
    /// Generated effects that may outlive their source.
    pub generated: BTreeMap<EffectInstanceId, GeneratedEffect>,
    /// Replacement effects that rewrite proposed event nodes before they
    /// occur.
    pub replacements: BTreeMap<EffectInstanceId, ReplacementEffect>,
}

/// Active characteristic modifiers, rule modifiers, and granted keywords.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModifierRegistry {
    /// Active characteristic modifiers.
    pub characteristic: BTreeMap<ModifierId, Modifier>,
    /// Active generated preventions of rules-governed actions.
    pub rule: BTreeMap<ModifierId, RuleModifier>,
    /// Active generated permissions on normally-illegal actions.
    pub permission_grants: BTreeMap<ModifierId, crate::state::modifier::PermissionModifier>,
    /// Keywords granted to in-play objects by effects.
    pub keyword_grants: BTreeMap<KeywordGrantId, KeywordGrant>,
}

/// Committed events and the per-turn event sequence.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct EventLog {
    /// Committed event log.
    pub log: Vec<EventRecord>,
    /// Event sequence number within the turn.
    pub sequence: u32,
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
    /// Loaded card definitions. Shared (`Arc`) so cloning the state, which
    /// the arena does for every action probe, never deep-copies the
    /// catalog; [`GameState::add_definition`] copies on write.
    pub definitions: Arc<BTreeMap<CardDefinitionId, CardDefinition>>,
    /// Physical card instances.
    pub instances: BTreeMap<CardInstanceId, CardInstance>,
    /// In-play objects.
    pub objects: BTreeMap<ObjectInstanceId, Object>,
    /// Zone contents.
    pub zones: ZoneState,
    /// Ability instances currently on objects.
    pub ability_instances: BTreeMap<AbilityInstanceId, AbilityInstance>,
    /// Active characteristic modifiers, rule modifiers, and granted keywords.
    pub modifier_registry: ModifierRegistry,
    /// Generated and replacement effects that may outlive their source.
    pub durations: DurationRegistry,
    /// Per-player lore totals and inkwell resources.
    pub resources: PlayerResources,
    /// Payment modifiers and completed payments.
    pub payments: PaymentLedger,
    /// Usage receipts that outlive a single resolution, keyed per ability or
    /// generated trigger. Once-per-turn receipts store the turn of their last
    /// successful resolution; exhaustion is observable by state checks.
    pub usage_receipts: BTreeMap<super::context::UsageKey, u32>,
    /// The end of the game, once a state-based result has occurred. Terminal:
    /// the turn machine rejects every command afterwards.
    pub result: Option<GameResult>,
    /// The challenge currently in progress, from its declaration to its end
    /// step (CR 4.6.4-4.6.7); `None` outside that window.
    pub challenge: Option<ActiveChallenge>,
    /// Objects that were challenged this turn as the defender of a
    /// declared challenge (CR 4.6.4), read by "was challenged this turn"
    /// wordings; cleared when the turn advances.
    pub challenged_this_turn: BTreeSet<ObjectInstanceId>,
    /// Committed events and the event sequence within the turn.
    pub events: EventLog,
    /// Seeded random source.
    pub rng: DeterministicRng,
    /// ID generators.
    id_gens: IdGenerators,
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
            definitions: Arc::new(BTreeMap::new()),
            instances: BTreeMap::new(),
            objects: BTreeMap::new(),
            zones,
            ability_instances: BTreeMap::new(),
            challenge: None,
            challenged_this_turn: BTreeSet::new(),
            durations: DurationRegistry {
                generated: BTreeMap::new(),
                replacements: BTreeMap::new(),
            },
            modifier_registry: ModifierRegistry {
                characteristic: BTreeMap::new(),
                rule: BTreeMap::new(),
                permission_grants: BTreeMap::new(),
                keyword_grants: BTreeMap::new(),
            },
            resources: PlayerResources {
                lore,
                ink_drop_counters: BTreeMap::new(),
                exerted_ink: BTreeSet::new(),
            },
            payments: PaymentLedger { modifiers: BTreeMap::new(), history: Vec::new() },
            usage_receipts: BTreeMap::new(),
            result: None,
            events: EventLog { log: Vec::new(), sequence: 0 },
            rng: DeterministicRng::new(seed),
            id_gens: IdGenerators::default(),
        })
    }
}

impl GameState {
    /// Loads a card definition into the state.
    pub fn add_definition(&mut self, definition: CardDefinition) {
        Arc::make_mut(&mut self.definitions).insert(definition.id.clone(), definition);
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
mod tests;
