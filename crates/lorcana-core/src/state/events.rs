//! Commands, provenance-bearing events, and player-facing views.
//!
//! Commands validate before they commit; committed commands become event
//! records. Views redact hidden information so a UI cannot leak private-zone
//! card faces.

use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use crate::expression::ability::AbilityId;
use crate::expression::cost::PlayOptionKind;
use crate::expression::keyword::KeywordKind;
use crate::expression::values::{Characteristic, EventKind, Zone};
use crate::schema::CardDefinitionId;

use super::game::{TurnState, ZoneLocation};
use super::id::{CardInstanceId, EffectInstanceId, EventId, ObjectInstanceId, PlayerId};
use super::modifier::ModifierOperation;
use super::payment::PaymentProvenance;
use super::player::PlayerOrder;
use super::zone::Visibility;

/// Why an event happened.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventCause {
    /// A player command.
    Command,
    /// An ability or effect.
    Ability,
    /// A replacement effect.
    Replacement,
    /// A game rule.
    Rule,
}

/// A participant's role in a challenge: the challenging character or the
/// character being challenged (CR 4.6.1). Re-exported from the expression
/// layer, where conditions and triggers name it.
pub use crate::expression::values::ChallengeRole;

/// Provenance of challenge damage a victim took since the last game state
/// check, and of a banishment that damage caused (CR 1.8.1.4). Objects
/// carry this as a mark while the damage window is open; the banishment
/// event copies it so triggers can distinguish challenge banishment from
/// effect banishment and identify both participants.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChallengeDamageMark {
    /// The character whose challenge damage the victim took; when the
    /// victim is banished in the window, this is the character the victim
    /// is considered banished by.
    pub banisher: ObjectInstanceId,
    /// The victim's role in the challenge.
    pub victim_role: ChallengeRole,
}

/// One committed game occurrence.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct EventRecord {
    /// The event identifier.
    pub id: EventId,
    /// What happened.
    pub kind: EventKind,
    /// The object that caused the event, if any.
    pub source: Option<ObjectInstanceId>,
    /// Why the event happened.
    pub cause: EventCause,
    /// The controller of the source at the time.
    pub controller: PlayerId,
    /// Card instances affected by the event.
    pub affected_cards: Vec<CardInstanceId>,
    /// Players affected by the event.
    pub affected_players: Vec<PlayerId>,
    /// Where the affected cards came from, if any.
    pub origin: Option<ZoneLocation>,
    /// Where the affected cards went, if any.
    pub destination: Option<ZoneLocation>,
    /// The ability responsible, if any.
    pub ability: Option<AbilityId>,
    /// The generated effect responsible, if any.
    pub effect: Option<EffectInstanceId>,
    /// Payment provenance when the event was caused by a cost.
    pub payment: Option<PaymentProvenance>,
    /// The named play option a play used, when the event is a card play
    /// (CR 4.3.2.2): the announced option for a turn action, the cost mode
    /// for an effect-initiated play, and `None` for an unnamed configured
    /// alternate cost. `None` for every other event kind.
    pub play_option: Option<PlayOptionKind>,
    /// Challenge provenance when the event is a banishment caused by
    /// challenge damage (CR 1.8.1.4); empty for every other event.
    pub challenge: Option<ChallengeDamageMark>,
    /// The subject object's effective keyword families immediately before
    /// a banishment; empty for non-banishment events.
    pub subject_keywords: Vec<KeywordKind>,
    /// The in-play location the subject was at when the event happened
    /// (CR 5.6.6), snapshotted by the banishment seams because a
    /// banished subject's object dissolves before triggers scan it.
    /// `None` for every other event kind and for subjects that were not
    /// at a location. The event log is bincode-serialized into recorded
    /// shards, so this field carries no `skip_serializing_if`: a skipped
    /// field would shift every later field positionally.
    #[serde(default)]
    pub subject_at_location: Option<ObjectInstanceId>,
    /// The destination location for [`EventKind::CharacterMovedToLocation`]
    /// (CR 4.7.4); `None` for every other event kind.
    pub location: Option<ObjectInstanceId>,
    /// The amount a damage event applied, in damage counters (CR 1.9).
    /// Recorded by the challenge-damage and effect-damage seams so a
    /// "deal the same amount of damage" trigger can read it (CR 4.6.6);
    /// `None` for every other event kind.
    pub amount: Option<u32>,
    /// The turn number when the event happened.
    pub turn_number: u32,
    /// The sequence number within the turn.
    pub sequence: u32,
}

/// A high-level command issued by a player or the engine.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub enum Command {
    /// Create a card instance from a loaded definition.
    CreateInstance {
        /// The card definition to instantiate.
        definition_id: CardDefinitionId,
        /// The owner of the new instance.
        owner: PlayerId,
    },
    /// Place an instance that is not currently in any zone.
    PlaceCard {
        /// The instance to place.
        instance_id: CardInstanceId,
        /// The destination zone.
        zone: Zone,
        /// The owner of the destination zone.
        zone_owner: PlayerId,
        /// How the card's face should be visible.
        visibility: Visibility,
        /// The controller when `zone` is [`Zone::Play`].
        controller: Option<PlayerId>,
    },
    /// Move a single card instance.
    MoveCard {
        /// The card to move.
        instance_id: CardInstanceId,
        /// Where to move it.
        destination: Zone,
        /// The owner of the destination zone.
        destination_owner: PlayerId,
        /// How the face should be visible.
        visibility: Visibility,
        /// The controller when `destination` is [`Zone::Play`].
        controller: Option<PlayerId>,
    },
    /// Move an entire in-play stack.
    MoveObject {
        /// The object to move.
        object_id: ObjectInstanceId,
        /// Where to move it.
        destination: Zone,
        /// The owner of the destination zone.
        destination_owner: PlayerId,
        /// How the faces should be visible.
        visibility: Visibility,
    },
    /// Extract the top card of a stack and move it elsewhere.
    ExtractTop {
        /// The stack to extract from.
        object_id: ObjectInstanceId,
        /// Where the extracted card goes.
        destination: Zone,
        /// The owner of the destination zone.
        destination_owner: PlayerId,
        /// How the face should be visible.
        visibility: Visibility,
        /// The controller when `destination` is [`Zone::Play`].
        controller: Option<PlayerId>,
    },
    /// Pass priority or end the current phase/turn.
    AdvanceTurn,
}

/// A player-facing view of a card instance.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct CardInstanceView {
    /// The card's owner.
    pub owner: PlayerId,
    /// The card's current controller.
    pub controller: PlayerId,
    /// Where the card is, if placed.
    pub location: Option<ZoneLocation>,
    /// The card's definition, redacted when hidden from the viewer.
    pub definition_id: Option<CardDefinitionId>,
    /// How the card's face is visible.
    pub visibility: Visibility,
    /// Whether the card is exerted in its inkwell (CR 7.5.4). Exertion is
    /// public status, so it is reported for every viewer; always false
    /// outside the inkwell.
    pub exerted: bool,
}

/// A player-facing view of an in-play object.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ObjectView {
    /// The object's controller.
    pub controller: PlayerId,
    /// Whether the object is ready.
    pub ready: bool,
    /// Whether the object has dried this turn.
    pub drying: bool,
    /// Damage currently on the object.
    pub damage: u32,
    /// The top card instance, if any.
    pub top_instance: Option<CardInstanceId>,
    /// The number of cards in the stack.
    pub depth: usize,
    /// The effective strength of the top card, when the viewer can see its
    /// face; zero otherwise.
    pub effective_strength: i32,
    /// The effective willpower of the top card, when visible; zero otherwise.
    pub effective_willpower: i32,
    /// The effective lore of the top card, when visible; zero otherwise.
    pub effective_lore: i32,
    /// The cost the controller would pay to play the top card today: the
    /// printed cost plus every applicable cost adjustment, floored at zero
    /// (CR 1.5.4). Zero when the face is hidden.
    pub effective_cost: i32,
    /// The keyword families printed on the top card's definition, when the
    /// face is visible; empty otherwise.
    pub printed_keywords: Vec<KeywordKind>,
    /// The keyword families active on the object from effects — granted
    /// instances and continuous statics — distinct from the printed set;
    /// empty when the face is hidden.
    pub granted_keywords: Vec<KeywordKind>,
    /// The in-play location this character is at (CR 4.7, CR 5.6.6); `None`
    /// for non-characters and for characters not at a location.
    pub at_location: Option<ObjectInstanceId>,
}

/// A redacted view of an active modifier.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct ModifierView {
    /// The target object.
    pub target: ObjectInstanceId,
    /// The affected characteristic.
    pub characteristic: Characteristic,
    /// The modifier operation.
    pub operation: ModifierOperation,
    /// The resolved or continuous amount, if visible.
    pub amount: Option<i32>,
}

/// A redacted view of the game state for one player.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct GameView {
    /// Ordered players with the active-player cursor.
    pub players: PlayerOrder,
    /// Current turn and phase.
    pub turn: TurnState,
    /// Each player's lore total. Lore is public: both totals are tracked
    /// openly, so the view carries them for every player.
    pub lore: BTreeMap<PlayerId, u32>,
    /// Visible or redacted card instances.
    pub instances: BTreeMap<CardInstanceId, CardInstanceView>,
    /// In-play objects; face-down or private cards are redacted.
    pub objects: BTreeMap<ObjectInstanceId, ObjectView>,
    /// Active modifiers whose target is visible.
    pub modifiers: Vec<ModifierView>,
}
