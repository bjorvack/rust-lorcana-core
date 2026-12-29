//! Typed expression vocabulary: selections, references, values, conditions,
//! quantities, durations, triggers, and event queries.
//!
//! This is the data model of `docs/expression-semantics.md`: card
//! definitions describe behavior with these types, and the runtime
//! evaluates them without branching on card identity. The families are not
//! interchangeable; in particular a cost's unordered `All` is not an effect's
//! ordered `Sequence`.
//!
//! Effect primitives, abilities, costs, and keywords follow in a dedicated
//! module once their field shapes are validated against the golden
//! expression matrix sketches.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::expression::keyword::KeywordKind;
use crate::schema::{Classification, InkSet};

/// A play zone. Official rules [CR 7.1](https://lorcana.gg/rules/comprehensive-rules/#r-7-1)
/// define public and private zones; visibility is separate from zone.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum Zone {
    /// The player's deck (private).
    Deck,
    /// The player's hand (private).
    Hand,
    /// The play zone; a facedown or stacked card here is not necessarily in play.
    Play,
    /// The player's inkwell (private).
    Inkwell,
    /// The discard pile (public).
    Discard,
    /// The bag where resolving effects wait (public).
    Bag,
}

impl Zone {
    /// Whether the zone is private per [CR 7.1](https://lorcana.gg/rules/comprehensive-rules/#r-7-1):
    /// deck, hand, and inkwell are private; play, discard, and bag are public.
    #[must_use]
    pub const fn is_private(self) -> bool {
        matches!(self, Self::Deck | Self::Hand | Self::Inkwell)
    }
}

/// A relative player reference used by queries and event scopes.
///
/// Not `Copy`: [`PlayerRef::OwnerOf`] carries a binding identifier, so
/// reference-bound reads clone explicitly.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PlayerRef {
    /// The controller of the resolving effect.
    You,
    /// The opposing player(s).
    Opponent,
    /// Any player.
    Any,
    /// The player a per-player effect is currently iterating; valid only
    /// inside per-player effect iteration.
    Iterated,
    /// The owner of the single card bound to the named binding; valid only
    /// in effect player scopes that can read resolution bindings, never in
    /// trigger scopes.
    OwnerOf(BindingId),
}

/// Whose zone a shuffle acts on. Card-owner scopes resolve from bound
/// cards, so "shuffle it into its player's deck" reaches the card owner's
/// deck even when the owner is not the effect controller (CR 1.4.3,
/// CR 7.2).
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ShuffleScope {
    /// A player reference resolved like other effect players.
    Player(PlayerRef),
    /// The owners of the cards bound to the binding; each owner's zone is
    /// shuffled once, in ascending player order for determinism.
    BoundCardOwners(BindingId),
}

/// A reference to a group of objects: a bound group or an implicit
/// per-player group.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum GroupRef {
    /// A group bound by an earlier effect step or payment.
    Binding(BindingId),
    /// Every opponent of the effect controller.
    AllOpponents,
    /// Every player in turn order.
    AllPlayers,
}

/// Where a count or group operation reads its objects from.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CountSource {
    /// Cards matching a query right now.
    Query(Box<CardQuery>),
    /// A referenced group of objects, such as a payment binding.
    Group(Box<GroupRef>),
}

/// A quantity constraint shared by selections, modal counts, and values.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Quantity {
    /// Exactly `n` objects; equality, not "at least".
    Exactly(u32),
    /// Up to `n` objects, zero allowed.
    UpTo(u32),
    /// At least `n` objects.
    AtLeast(u32),
    /// Between `min` and `max` inclusive.
    Between {
        /// Lower bound, inclusive.
        min: u32,
        /// Upper bound, inclusive.
        max: u32,
    },
    /// Any number of objects, zero allowed.
    AnyNumber,
    /// All objects matching the query, however many that is.
    AllMatching,
}

impl Quantity {
    /// Whether selecting zero objects is a legal outcome.
    ///
    /// `AllMatching` allows zero when nothing matches the query.
    #[must_use]
    pub const fn allows_zero(self) -> bool {
        match self {
            Self::Exactly(n) | Self::AtLeast(n) => n == 0,
            Self::UpTo(_) | Self::AnyNumber | Self::AllMatching => true,
            Self::Between { min, .. } => min == 0,
        }
    }

    /// The smallest selection size this quantity accepts.
    #[must_use]
    pub const fn min_needed(self) -> u32 {
        match self {
            Self::Exactly(n) | Self::AtLeast(n) => n,
            Self::UpTo(_) | Self::AnyNumber | Self::AllMatching => 0,
            Self::Between { min, .. } => min,
        }
    }

    /// This quantity with its minimum clamped to `available`: a mandatory
    /// selection with fewer candidates than its printed amount resolves with
    /// the available candidates (CR 1.2.3, CR 6.1.2 "do as much as you
    /// can") instead of having no legal answer.
    #[must_use]
    pub const fn with_clamped_min(self, available: u32) -> Self {
        match self {
            Self::Exactly(n) => Self::Exactly(if n > available { available } else { n }),
            Self::AtLeast(n) => Self::AtLeast(if n > available { available } else { n }),
            Self::Between { min, max } => {
                Self::Between { min: if min > available { available } else { min }, max }
            }
            Self::UpTo(_) | Self::AnyNumber | Self::AllMatching => self,
        }
    }
}

/// How a name comparison is performed.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum NameMatchMode {
    /// Compare the main printed name and ignore version.
    PrintedName,
    /// Match against the main name plus all additional matching names.
    AnyName,
    /// Reference-derived any-name matching: a card matches when its any-name
    /// set intersects the any-name set of the referenced card, covering
    /// dual-named cards. The filter's `name` field is unused in this mode.
    AnyNameOf(Box<ReferenceExpr>),
}

/// A stable, author-chosen identifier for a bound value or group.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BindingId(String);

/// The reason a binding identifier is invalid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidBindingId;

impl fmt::Display for InvalidBindingId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("binding ID must be non-empty lowercase alphanumeric or underscore characters")
    }
}

impl std::error::Error for InvalidBindingId {}

impl BindingId {
    /// Builds a binding ID.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidBindingId`] when the string is empty or contains
    /// characters outside `a-z0-9_`.
    pub fn new(id: &str) -> Result<Self, InvalidBindingId> {
        if !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            Ok(Self(id.to_owned()))
        } else {
            Err(InvalidBindingId)
        }
    }

    /// The binding ID as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for BindingId {
    type Err = InvalidBindingId;

    /// # Errors
    ///
    /// Returns [`InvalidBindingId`] when the string is invalid.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl fmt::Display for BindingId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<BindingId> for String {
    fn from(binding: BindingId) -> Self {
        binding.0
    }
}

/// Identifies an earlier effect step inside the current effect sequence, so
/// later clauses can reference what an earlier step actually did.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EffectStepId(u32);

impl EffectStepId {
    /// Builds a step ID from its zero-based written position.
    #[must_use]
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The zero-based written position.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// A character statistic. Raw values are signed and preserved; gameplay
/// clamping applies only to effective values.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum Characteristic {
    /// Strength.
    Strength,
    /// Willpower.
    Willpower,
    /// Lore.
    Lore,
}

/// What a projection projects from a group of objects for counting or summing.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Projection {
    /// The card's ink cost.
    Cost,
    /// Current strength.
    Strength,
    /// Current willpower.
    Willpower,
    /// Current lore.
    Lore,
}

/// Which aspect of an effect's actual result a metric reads.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum OutcomeMetric {
    /// The amount actually removed (respecting zero floors), such as damage
    /// removed or lore lost.
    AmountRemoved,
    /// The amount actually gained.
    AmountGained,
    /// How many objects were successfully affected.
    ObjectsAffected,
    /// How many objects were selected.
    ObjectsSelected,
}

/// A lexical, typed reference to a game object, player, group, or payment.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ReferenceExpr {
    /// The card the ability or effect is on.
    Source,
    /// The controller of the resolving effect.
    Controller,
    /// The card that caused the ability to trigger.
    TriggeringCard,
    /// The player whose action caused the ability to trigger.
    TriggeringPlayer,
    /// The card instance carrying the ability.
    ThisCard,
    /// A bound selection, value, or group.
    Binding(BindingId),
    /// Objects that a previous effect step successfully affected, which may
    /// differ from the objects it selected.
    AffectedBy(EffectStepId),
    /// An earlier group minus objects subsequently removed from it.
    RemainderOf(BindingId),
    /// Resources that satisfied a named payment.
    PaidWith(BindingId),
    /// Cards underneath a referenced stack.
    CardsUnder(BindingId),
    /// The last-known characteristics of a reference that may have left view.
    LastKnown(Box<ReferenceExpr>),
}

/// A binary comparison.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ComparisonOp {
    /// Left equals right.
    Equal,
    /// Left differs from right.
    NotEqual,
    /// Left is greater than right.
    Greater,
    /// Left is greater than or equal to right.
    GreaterOrEqual,
    /// Left is less than right.
    Less,
    /// Left is less than or equal to right.
    LessOrEqual,
}

impl ComparisonOp {
    /// Whether the comparison holds for the two ordered values.
    #[must_use]
    pub const fn holds(self, left: i64, right: i64) -> bool {
        match self {
            Self::Equal => left == right,
            Self::NotEqual => left != right,
            Self::Greater => left > right,
            Self::GreaterOrEqual => left >= right,
            Self::Less => left < right,
            Self::LessOrEqual => left <= right,
        }
    }
}

/// The kind of a card used by queries and event filters.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum KindFilter {
    /// Any kind.
    Any,
    /// Characters.
    Character,
    /// Actions, including songs.
    Action,
    /// Actions where `song` is true.
    Song,
    /// Items.
    Item,
    /// Locations.
    Location,
}

/// How a character relates to a location (CR 4.7, CR 5.6.6).
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum AtLocationFilter {
    /// At any in-play location.
    Any,
    /// At no location.
    None,
    /// At the ability or effect's source object, which must be a location:
    /// the "while here" wording on a location.
    Source,
    /// At the location bound to the given binding: "chosen location".
    Bound(BindingId),
}

/// The kind of a recorded event, from event provenance.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    /// A card was played.
    PlayedCard,
    /// A card was placed in an inkwell as ink.
    InkedCard,
    /// A character was banished in a challenge.
    CharacterBanishedInChallenge,
    /// A character was banished by an effect other than a challenge.
    Banished,
    /// A card left play.
    CardLeftPlay,
    /// A card moved between zones without leaving or entering play.
    CardMoved,
    /// The active player or turn advanced.
    TurnAdvanced,
    /// A payment was applied; provenance identifies purpose and resources.
    PaymentApplied,
    /// A player gained lore.
    LoreGained,
    /// A player lost lore.
    LoreLost,
    /// A player drew a card from their deck.
    CardDrawn,
    /// A card was discarded from a hand.
    CardDiscarded,
    /// An object took damage; provenance identifies the source when one
    /// exists.
    DamageDealt,
    /// Damage was removed from an object.
    DamageRemoved,
    /// An in-play object was exerted.
    ObjectExerted,
    /// An exerted in-play object was readied.
    ObjectReadied,
    /// A character quested: declared, exerted, and lore gained (CR 4.5).
    CharacterQuested,
    /// A challenge was declared; damage follows after declaration triggers
    /// resolve (CR 4.6.4).
    ChallengeDeclared,
    /// The Start-of-Turn Phase began; "at the start of your turn" triggers
    /// queue during the Ready step (CR 3.2.1.4).
    StartOfTurnStarted,
    /// The End-of-Turn Phase began; "at the end of turn" triggers queue and
    /// resolve first (CR 3.4.1.1).
    EndOfTurnStarted,
    /// A player's deck was shuffled; provenance names the deck's owner
    /// (CR 1.4.3).
    DeckShuffled,
    /// Cards were revealed; private looks are not reveals and record no
    /// such event (CR 1.9).
    CardRevealed,
    /// A character moved to a location (CR 4.7.4); `location` in the event
    /// record identifies the destination.
    CharacterMovedToLocation,
    /// A card was chosen by an ability's selection, such as the character
    /// a Support ability adds its strength to (CR 8.13.1). The event's
    /// `ability` provenance names the choosing ability and its affected
    /// cards are the chosen cards.
    CardChosen,
    /// A character sang a song: the song was played through its Sing
    /// option (CR 5.4.4) and the exerted singer is the event's source.
    CharacterSangSong,
}

/// The kind of resource used for a payment.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PaymentKind {
    /// A ready ink card exerted from the inkwell (CR 4.3.2.4).
    Ink,
    /// An ink drop counter removed from the Inkwell to pay ink; a resource
    /// distinct from ink cards (CR 1.13.1.2).
    InkDrop,
}

/// The purpose a payment was recorded for.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PaymentPurpose {
    /// Paying a card's own play cost.
    PlayCard,
    /// Paying an action's play cost.
    PlayAction,
    /// Paying an activated ability's cost.
    ActivateAbility,
    /// Part of an alternate cost, such as Shift or singing. Resources
    /// recorded with this purpose were not paid toward the card's normal
    /// cost (CR 1.5.5).
    AlternateCost,
    /// An additional cost attached to a core turn action such as questing
    /// or challenging (CR 4.5.1.2, CR 4.6.4.3).
    TurnAction,
    /// A cost paid during effect resolution, such as a `PayThen` clause.
    EffectCost,
}

/// The bound a payment trigger places on the total ink a payment consumed.
///
/// A "pay N {I} or less" wording bounds the ink paid toward the play; the
/// bound reads the completed payment record's total (exerted ink cards plus
/// removed ink drop counters, CR 4.3.2.4), never a single resource kind's
/// subtotal, so a mixed payment cannot exceed the bound by hiding ink in
/// the other resource.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PaymentAmountBound {
    /// The payment consumed exactly this much ink.
    Exactly(u32),
    /// The payment consumed at most this much ink.
    AtMost(u32),
}

impl PaymentAmountBound {
    /// Whether `total` ink paid satisfies the bound.
    #[must_use]
    pub fn satisfied_by(self, total: u32) -> bool {
        match self {
            PaymentAmountBound::Exactly(n) => total == n,
            PaymentAmountBound::AtMost(n) => total <= n,
        }
    }
}

/// A query over recorded game events with provenance, used by historical
/// expressions.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum EventQuery {
    /// Whether the controller played a card of the filtered kind this turn.
    DidControllerPlayKindThisTurn {
        /// The card-kind filter.
        kind: KindFilter,
    },
    /// Counts the controller's plays of the filtered card kind this turn,
    /// one count per play event. Unlike [`EventQuery::CountEvents`] with
    /// [`EventKind::PlayedCard`], plays of other kinds never advance it.
    CountKindPlayedThisTurn {
        /// The card-kind filter.
        kind: KindFilter,
    },
    /// Counts matching events, optionally scoped to this turn and an owner.
    CountEvents {
        /// The event kind to count.
        kind: EventKind,
        /// Whose events to count.
        owner: PlayerRef,
        /// Whether to restrict to the current turn.
        this_turn: bool,
        /// Cards whose own events do not count: "if no OTHER character has
        /// quested this turn" excludes the source card's own events. The
        /// reference resolves through the evaluation scope; only value
        /// positions support it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        except: Option<Box<ReferenceExpr>>,
    },
    /// Whether a payment of the given kind was used for the given purpose.
    WasPaymentUsed {
        /// The resource kind.
        payment: PaymentKind,
        /// The recorded purpose.
        purpose: PaymentPurpose,
    },
}

/// A computed value usable for costs, quantities, damage, healing, draw
/// counts, lore changes, and stat modifiers.
///
/// Timing (current, resolved-once, continuous, historical) is decided by the
/// evaluating context; the schema does not make authors pick it per value.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ValueExpr {
    /// A constant; signed so intermediate arithmetic is representable.
    Fixed(i32),
    /// The number of cards matching a query right now, or the size of a
    /// referenced group such as a payment binding.
    Count(Box<CountSource>),
    /// The number of distinct projected values in a referenced group.
    CountDistinct {
        /// What to project from each object.
        projection: Projection,
        /// The referenced group.
        group: Box<GroupRef>,
    },
    /// The sum of projected values over a referenced group; per-player
    /// binding groups aggregate by player.
    Sum {
        /// What to project from each object.
        projection: Projection,
        /// The referenced group.
        group: Box<GroupRef>,
    },
    /// A characteristic of the referenced object, raw and signed.
    Stat {
        /// Which characteristic.
        characteristic: Characteristic,
        /// Whose characteristic.
        of: Box<ReferenceExpr>,
    },
    /// A player's current lore total. Only single-player scopes are legal —
    /// `You`, and `Iterated` inside per-player iteration — because a
    /// multi-player scope has no single answer; anything else fails loudly.
    PlayerLore(PlayerRef),
    /// The damage currently on the referenced objects, summed. Every
    /// referenced card must be in play; damage is not a modifiable
    /// characteristic, so it stays outside [`Characteristic`].
    DamageOn {
        /// Whose damage.
        of: Box<ReferenceExpr>,
    },
    /// The highest effective value of one characteristic among the cards
    /// matching a query, or zero when nothing matches. Encodes the
    /// comparative wordings whose ceiling is "each opposing character"
    /// ("more {S} than each opposing character"): compare the source's own
    /// stat against this maximum to require a strict lead over every
    /// candidate.
    MaxStatInQuery {
        /// Which characteristic to compare.
        characteristic: Characteristic,
        /// The cards whose highest stat is read; the query must scan the
        /// play zone.
        query: Box<CardQuery>,
    },
    /// The largest number of cards matching a query held by any single
    /// player the reference scopes to, or zero when no player is scoped.
    /// Encodes "more … than each opponent" comparisons: the query's owner
    /// must be [`PlayerRef::Opponent`], resolved per opponent of the
    /// evaluating controller, and the maximum across those players is the
    /// value.
    MaxPlayerCount {
        /// The cards counted per player; the query scans one zone and its
        /// `owner` must be [`PlayerRef::Opponent`].
        query: Box<CardQuery>,
    },
    /// The printed ink cost of the card a reference resolves to, read from
    /// its definition. Unlike a payment quote this never reflects
    /// modifiers: legality and "costs 3 or less" wordings read printed
    /// cost (CR 1.5.4, CR 4.3.5). The reference must resolve to exactly
    /// one card.
    PrintedCost(Box<ReferenceExpr>),
    /// The amount the triggering damage event applied, in damage counters
    /// (CR 1.9). Encodes "deal the same amount of damage" wordings whose
    /// ceiling is known only from the event that triggered the ability.
    /// Only valid while resolving work created by a damage event; anything
    /// else fails loudly instead of reading a stale amount.
    TriggeringEventAmount,
    /// A previously bound value.
    BoundValue(BindingId),
    /// What an earlier effect step actually achieved, read through a metric.
    ActualOutcome {
        /// The earlier effect step.
        effect: EffectStepId,
        /// Which aspect of the outcome to read.
        metric: OutcomeMetric,
    },
    /// A count over event history.
    EventCount(EventQuery),
    /// One when the event query matches, zero otherwise.
    EventExists(EventQuery),
    /// The sum of two values.
    Add(Box<ValueExpr>, Box<ValueExpr>),
    /// The difference of two values.
    Subtract(Box<ValueExpr>, Box<ValueExpr>),
    /// The larger of two values.
    Max(Box<ValueExpr>, Box<ValueExpr>),
    /// The smaller of two values.
    Min(Box<ValueExpr>, Box<ValueExpr>),
    /// Selects between two value branches when the condition is evaluated;
    /// yields only a value and cannot execute effect clauses.
    Conditional {
        /// Which branch to take.
        condition: ConditionExpr,
        /// Value when the condition holds.
        then_value: Box<ValueExpr>,
        /// Value otherwise.
        else_value: Box<ValueExpr>,
    },
    /// The amount the event a replacement is about to rewrite would apply.
    /// Only replacement evaluation carries a proposed event; anywhere else
    /// this fails loudly instead of reading a stale amount.
    ProposedEventAmount,
}

/// A predicate over current state, event history, or bound values.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Predicate {
    /// At least one card matches the query.
    CardExists(Box<CardQuery>),
    /// A value comparison holds.
    ValueComparison {
        /// Left operand.
        left: Box<ValueExpr>,
        /// The comparison.
        op: ComparisonOp,
        /// Right operand.
        right: Box<ValueExpr>,
    },
    /// The event query matches the recorded history.
    EventMatches(Box<EventQuery>),
    /// The controller of the evaluated ability or effect is the active
    /// player, encoding "during your turn"; negation encodes an opponent's
    /// turn.
    ControllerIsActive,
    /// The source object itself currently matches the state filter,
    /// encoding wordings such as "while this character is exerted". The
    /// source identity comes from the evaluation scope, so duplicate copies
    /// of the same card each read their own state and never each other's.
    SourceState(StateFilter),
    /// The source object's own play used the given play-option family,
    /// encoding "if you used Shift to play this character" on play
    /// triggers. The source identity comes from the evaluation scope; the
    /// predicate reads the source's played-card event, so it holds at queue
    /// time (the just-committed play) and again at resolution. False when
    /// the source has no recorded play.
    PlayedVia(PlayOptionFilter),
    /// The event a replacement is about to rewrite matches this kind and,
    /// when set, has at least one victim matching the query. Only
    /// replacement `applies_to` conditions are evaluated with a proposed
    /// event in scope; elsewhere the predicate does not hold.
    ProposedEvent {
        /// The kind the proposed event must have.
        kind: EventKind,
        /// The proposed victims, or any event of the kind when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        victim: Option<Box<CardQuery>>,
    },
    /// The proposed event's challenge context pins the evaluating source
    /// into `role` and the opposite role's object into `other`'s query,
    /// encoding wordings such as "this character challenges a damaged
    /// character" (`role: Challenger`, a damaged-character query for the
    /// defender). Only challenge-damage proposals carry a challenge
    /// context — effect damage during a challenge is not challenge damage
    /// — and like the other proposed-event predicates this is valid only
    /// in a replacement's `applies_to`; without a source object the
    /// relation cannot hold.
    ProposedEventChallenge {
        /// The role the evaluating source must hold in the proposed
        /// challenge.
        role: ChallengeRole,
        /// The query the opposite role's object must match.
        other: Box<CardQuery>,
    },
    /// The source object participates in the challenge currently in
    /// progress, in the given role — "while this character is being
    /// challenged" is the defender role, "while challenging" the challenger
    /// role (CR 4.6.4-4.6.7). The source identity comes from the evaluation
    /// scope; without an in-progress challenge or a source it does not
    /// hold.
    InChallenge(ChallengeRole),
    /// The evaluated object participates in the challenge currently in
    /// progress in `role`, and the opposite participant matches `other` —
    /// "while challenging a location" is the challenger role over a
    /// location query, and locations are ordinary challenge defenders (CR
    /// 4.6.8). The subject is the evaluation target — the object a modifier
    /// is applied to or a static's characteristic calculation is computing
    /// — not the expression's source: an effect-created modifier outlives
    /// its source effect, so a challenge condition on its carrier must read
    /// the carrier itself (CR 6.1.13). Without an in-progress challenge it
    /// does not hold; without an evaluated object it fails loudly rather
    /// than silently matching nothing.
    InChallengeWith {
        /// The role the evaluated object must hold in the challenge.
        role: ChallengeRole,
        /// The query the opposite role's object must match.
        other: Box<CardQuery>,
    },
    /// The source object's own character-to-location relation, encoding
    /// "while at a location" / "at this location" on a character source
    /// (CR 4.7, CR 5.6.6).
    SourceAtLocation(AtLocationFilter),
    /// The card that caused the triggering event matches a state filter,
    /// encoding wordings such as "if the challenging character has 6 {S}
    /// or more" or "if they're a Hero character". The query's zone and
    /// owner are ignored; its characteristic, classification, name,
    /// keyword, and location filters read the triggering card as it is
    /// when the condition is evaluated. Only valid while resolving work
    /// created by a triggering event; anything else fails loudly.
    TriggeredCard {
        /// The filters the triggering card must satisfy.
        query: Box<CardQuery>,
    },
    /// The card a reference resolves to carries the printed name bound to
    /// a named choice, encoding "if it's the named card" wordings. The
    /// binding must hold a name chosen by a name selection; the reference
    /// must resolve to exactly one card.
    CardNameEquals {
        /// The card whose printed name is compared.
        of: Box<ReferenceExpr>,
        /// The binding holding the named card's name.
        name: BindingId,
    },
}

/// Boolean composition of predicates. An empty [`ConditionExpr::All`] is
/// vacuously true; an empty [`ConditionExpr::Any`] is vacuously false.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConditionExpr {
    /// True when every subcondition holds.
    All(Vec<ConditionExpr>),
    /// True when at least one subcondition holds.
    Any(Vec<ConditionExpr>),
    /// Negation.
    Not(Box<ConditionExpr>),
    /// A single predicate.
    Predicate(Predicate),
}

/// A query over cards in zones.
///
/// RON accepts either an explicit query or one of the closed-set named
/// selectors (for example `OpposingCharacter`) wherever a query value
/// appears; the selector is expanded at parse time, so the engine and all
/// Rust construction sites only ever see explicit queries. Serialization
/// writes the selector name back whenever a query equals a selector's
/// expansion, so canonical card files keep ownership words visible.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CardQuery {
    /// Which zone to look in.
    pub zone: Zone,
    /// Whose cards to consider.
    pub owner: PlayerRef,
    /// Which kinds to match.
    pub card_type: KindFilter,
    /// A kind the card must NOT have, encoding "a non-character card"
    /// wordings. Applied after [`CardQuery::card_type`], so a query with
    /// both filters narrows further; `None` excludes nothing. Serialized
    /// through the manual query form, which skips it when `None`.
    pub not_card_type: Option<KindFilter>,
    /// Required classifications, all of which must match.
    pub classifications: Option<Vec<Classification>>,
    /// A name filter with its matching mode.
    pub name: Option<NameFilter>,
    /// Inks the card's ink set must contain.
    pub inks: Option<InkSet>,
    /// A printed-cost comparison, independent of payment modifiers.
    pub cost: Option<PrintedCostFilter>,
    /// A printed-cost comparison against a referenced object's current
    /// characteristic (CR 4.6.2), evaluated at selection time. Sibling of
    /// [`CardQuery::cost`], which keeps its fixed-threshold form.
    pub dynamic_cost: Option<DynamicCostFilter>,
    /// A required keyword. In play this reads the effective keyword set —
    /// printed keywords plus active effect-created grants and continuous
    /// static grants (CR 8.1.2, CR 8.2.2); outside play only printed
    /// keywords can match because grants never apply there (CR 6.4.2.3).
    pub keyword: Option<KeywordKind>,
    /// A required card state.
    pub state: Option<StateFilter>,
    /// A required position underneath or on top of a stack.
    pub stack_position: Option<StackPosition>,
    /// A characteristic comparison the card must satisfy.
    pub stat: Option<StatFilter>,
    /// Bound-group membership requirement.
    pub group: Option<GroupFilter>,
    /// When set, the query filters an already-bound group instead of
    /// scanning a zone; zone and owner are then ignored.
    pub filter_group: Option<BindingId>,
    /// Objects matching this reference are excluded, encoding words such as
    /// "another" in queries.
    pub exclude: Option<Box<ReferenceExpr>>,
    /// A required character-to-location relation (CR 4.7, CR 5.6.6), such as
    /// "characters here" or "at a location".
    pub at_location: Option<AtLocationFilter>,
}

/// The closed set of named reusable query shapes (design decision 1 of
/// simplify-card-expression-schema). Anything outside the set stays an
/// explicit query; a new frequent shape is a one-variant addition here.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum NamedSelector {
    /// Any character in play, either side.
    AnyCharacter,
    /// The controller's characters in play.
    YourCharacter,
    /// An opposing player's characters in play.
    OpposingCharacter,
    /// The controller's hand.
    YourHand,
    /// The controller's deck.
    YourDeck,
    /// The controller's items in the discard pile.
    YourDiscardItems,
}

impl NamedSelector {
    /// Every selector, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::AnyCharacter,
        Self::YourCharacter,
        Self::OpposingCharacter,
        Self::YourHand,
        Self::YourDeck,
        Self::YourDiscardItems,
    ];

    /// The selector's name as written in card files.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::AnyCharacter => "AnyCharacter",
            Self::YourCharacter => "YourCharacter",
            Self::OpposingCharacter => "OpposingCharacter",
            Self::YourHand => "YourHand",
            Self::YourDeck => "YourDeck",
            Self::YourDiscardItems => "YourDiscardItems",
        }
    }
}

impl CardQuery {
    /// A query restricted only by zone, owner, and kind filter.
    #[must_use]
    pub fn new(zone: Zone, owner: PlayerRef, card_type: KindFilter) -> Self {
        Self {
            zone,
            owner,
            card_type,
            not_card_type: None,
            keyword: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            dynamic_cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: None,
        }
    }

    /// The named selector this query is exactly the expansion of, if any.
    #[must_use]
    pub fn named_selector(&self) -> Option<NamedSelector> {
        NamedSelector::ALL
            .into_iter()
            .find(|selector| selector_query(selector.name()).is_ok_and(|query| &query == self))
    }
}

/// The explicit serialized form, a `CardQuery(..)` struct variant: the
/// deserializer reads queries as an enum whose variants are the selector
/// names plus `CardQuery`, so writing the same shape keeps every RON
/// output (pretty or compact) round-trippable.
#[derive(Serialize)]
#[serde(rename = "CardQuery")]
enum ExplicitQueryForm<'a> {
    CardQuery {
        zone: &'a Zone,
        owner: &'a PlayerRef,
        card_type: &'a KindFilter,
        #[serde(skip_serializing_if = "Option::is_none")]
        not_card_type: Option<&'a KindFilter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        classifications: Option<&'a Vec<Classification>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<&'a NameFilter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        inks: Option<&'a InkSet>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cost: Option<&'a PrintedCostFilter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        dynamic_cost: Option<&'a DynamicCostFilter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        keyword: Option<&'a KeywordKind>,
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<&'a StateFilter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stack_position: Option<&'a StackPosition>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stat: Option<&'a StatFilter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        group: Option<&'a GroupFilter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        filter_group: Option<&'a BindingId>,
        #[serde(skip_serializing_if = "Option::is_none")]
        exclude: Option<&'a ReferenceExpr>,
        #[serde(skip_serializing_if = "Option::is_none")]
        at_location: Option<&'a AtLocationFilter>,
    },
}

impl Serialize for CardQuery {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(selector) = self.named_selector() {
            // The variant index is informational for RON, which writes the
            // name; `ALL` order keeps it stable for index-based formats.
            let index = NamedSelector::ALL
                .iter()
                .position(|candidate| *candidate == selector)
                .and_then(|position| u32::try_from(position + 1).ok())
                .unwrap_or(0);
            return serializer.serialize_unit_variant("CardQuery", index, selector.name());
        }
        ExplicitQueryForm::CardQuery {
            zone: &self.zone,
            owner: &self.owner,
            card_type: &self.card_type,
            not_card_type: self.not_card_type.as_ref(),
            classifications: self.classifications.as_ref(),
            name: self.name.as_ref(),
            inks: self.inks.as_ref(),
            cost: self.cost.as_ref(),
            dynamic_cost: self.dynamic_cost.as_ref(),
            keyword: self.keyword.as_ref(),
            state: self.state.as_ref(),
            stack_position: self.stack_position.as_ref(),
            stat: self.stat.as_ref(),
            group: self.group.as_ref(),
            filter_group: self.filter_group.as_ref(),
            exclude: self.exclude.as_deref(),
            at_location: self.at_location.as_ref(),
        }
        .serialize(serializer)
    }
}

/// The explicit query a named selector stands for.
///
/// # Errors
///
/// Returns an error naming the selector when it is outside the closed
/// set, so an unknown name fails loudly instead of parsing as something
/// else.
pub fn selector_query(name: &str) -> Result<CardQuery, String> {
    let (zone, owner, card_type) = match name {
        "AnyCharacter" => (Zone::Play, PlayerRef::Any, KindFilter::Character),
        "YourCharacter" => (Zone::Play, PlayerRef::You, KindFilter::Character),
        "OpposingCharacter" => (Zone::Play, PlayerRef::Opponent, KindFilter::Character),
        "YourHand" => (Zone::Hand, PlayerRef::You, KindFilter::Any),
        "YourDeck" => (Zone::Deck, PlayerRef::You, KindFilter::Any),
        "YourDiscardItems" => (Zone::Discard, PlayerRef::You, KindFilter::Item),
        other => return Err(format!("unknown named selector {other:?}")),
    };
    Ok(CardQuery::new(zone, owner, card_type))
}

/// The explicit-query fields as written inside `CardQuery(...)`; RON's
/// variant content is a map (`(zone: Play, ...)`), so the fields are
/// parsed with a map visitor that keeps unknown-field rejection.
#[derive(Default)]
struct ExplicitQueryFields {
    zone: Option<Zone>,
    owner: Option<PlayerRef>,
    card_type: Option<KindFilter>,
    not_card_type: Option<KindFilter>,
    classifications: Option<Vec<Classification>>,
    name: Option<NameFilter>,
    inks: Option<InkSet>,
    cost: Option<PrintedCostFilter>,
    dynamic_cost: Option<DynamicCostFilter>,
    keyword: Option<KeywordKind>,
    state: Option<StateFilter>,
    stack_position: Option<StackPosition>,
    stat: Option<StatFilter>,
    group: Option<GroupFilter>,
    filter_group: Option<BindingId>,
    exclude: Option<Box<ReferenceExpr>>,
    at_location: Option<AtLocationFilter>,
}

struct ExplicitQueryFieldsVisitor(ExplicitQueryFields);

impl<'de> serde::de::Visitor<'de> for ExplicitQueryFieldsVisitor {
    type Value = ExplicitQueryFields;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a card query field map")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(
        mut self,
        mut map: A,
    ) -> Result<Self::Value, A::Error> {
        const FIELDS: &[&str] = &[
            "zone",
            "owner",
            "card_type",
            "not_card_type",
            "classifications",
            "name",
            "inks",
            "cost",
            "dynamic_cost",
            "keyword",
            "state",
            "stack_position",
            "stat",
            "group",
            "filter_group",
            "exclude",
            "at_location",
        ];
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "zone" => self.0.zone = Some(map.next_value()?),
                "owner" => self.0.owner = Some(map.next_value()?),
                "card_type" => self.0.card_type = Some(map.next_value()?),
                // The serializer writes the field as `Option<&KindFilter>`,
                // so the canonical form is the `Some(..)` wrapper, not a
                // bare `KindFilter`.
                "not_card_type" => self.0.not_card_type = map.next_value()?,
                "classifications" => self.0.classifications = map.next_value()?,
                "name" => self.0.name = map.next_value()?,
                "inks" => self.0.inks = map.next_value()?,
                "cost" => self.0.cost = map.next_value()?,
                "dynamic_cost" => self.0.dynamic_cost = map.next_value()?,
                "keyword" => self.0.keyword = map.next_value()?,
                "state" => self.0.state = map.next_value()?,
                "stack_position" => self.0.stack_position = map.next_value()?,
                "stat" => self.0.stat = map.next_value()?,
                "group" => self.0.group = map.next_value()?,
                "filter_group" => self.0.filter_group = map.next_value()?,
                "exclude" => self.0.exclude = map.next_value()?,
                "at_location" => self.0.at_location = map.next_value()?,
                other => return Err(serde::de::Error::unknown_field(other, FIELDS)),
            }
        }
        Ok(self.0)
    }
}

/// Builds a [`CardQuery`] from parsed explicit fields, requiring the three
/// identity fields so an explicit query can never silently default them.
fn explicit_query_from_fields(fields: ExplicitQueryFields) -> Result<CardQuery, String> {
    let zone = fields.zone.ok_or("explicit query is missing `zone`")?;
    let owner = fields.owner.ok_or("explicit query is missing `owner`")?;
    let card_type = fields.card_type.ok_or("explicit query is missing `card_type`")?;
    Ok(CardQuery {
        keyword: fields.keyword,
        zone,
        owner,
        card_type,
        not_card_type: fields.not_card_type,
        classifications: fields.classifications,
        name: fields.name,
        inks: fields.inks,
        cost: fields.cost,
        dynamic_cost: fields.dynamic_cost,
        state: fields.state,
        stack_position: fields.stack_position,
        stat: fields.stat,
        group: fields.group,
        filter_group: fields.filter_group,
        exclude: fields.exclude,
        at_location: fields.at_location,
    })
}

/// A variant-name tag: RON delivers enum tags as identifiers, which
/// `String` cannot deserialise directly.
struct VariantTag(String);

impl<'de> Deserialize<'de> for VariantTag {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TagVisitor;
        impl serde::de::Visitor<'_> for TagVisitor {
            type Value = VariantTag;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a variant name")
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(VariantTag(value.to_owned()))
            }
        }
        deserializer.deserialize_identifier(TagVisitor)
    }
}

impl<'de> Deserialize<'de> for CardQuery {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct QueryVisitor;

        impl<'de> serde::de::Visitor<'de> for QueryVisitor {
            type Value = CardQuery;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a named selector or an explicit card query")
            }

            fn visit_enum<A: serde::de::EnumAccess<'de>>(
                self,
                access: A,
            ) -> Result<Self::Value, A::Error> {
                use serde::de::VariantAccess;
                const FIELDS: &[&str] = &[
                    "zone",
                    "owner",
                    "card_type",
                    "not_card_type",
                    "classifications",
                    "name",
                    "inks",
                    "cost",
                    "dynamic_cost",
                    "keyword",
                    "state",
                    "stack_position",
                    "stat",
                    "group",
                    "filter_group",
                    "exclude",
                    "at_location",
                ];
                let (VariantTag(name), variant) = access.variant::<VariantTag>()?;
                match name.as_str() {
                    // The explicit form: CardQuery(zone: ..., ...), whose
                    // content RON delivers as a struct-variant field map.
                    "CardQuery" => variant
                        .struct_variant(
                            FIELDS,
                            ExplicitQueryFieldsVisitor(ExplicitQueryFields::default()),
                        )
                        .and_then(|fields| {
                            explicit_query_from_fields(fields).map_err(serde::de::Error::custom)
                        }),
                    // A named selector: the bare closed-set name.
                    selector => {
                        let query = selector_query(selector).map_err(serde::de::Error::custom)?;
                        variant.unit_variant()?;
                        Ok(query)
                    }
                }
            }
        }

        deserializer.deserialize_enum("CardQuery", &[], QueryVisitor)
    }
}

/// A name filter for queries.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameFilter {
    /// The name to match; unused when `mode` is [`NameMatchMode::AnyNameOf`].
    pub name: String,
    /// How names are compared.
    pub mode: NameMatchMode,
}

/// A card-state filter.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum StateFilter {
    /// Ready and able to act.
    Ready,
    /// Currently exerted.
    Exerted,
    /// Has damage on it.
    Damaged,
    /// Has no damage on it.
    Undamaged,
    /// Was challenged this turn as the defender of a declared challenge
    /// (CR 4.6.4); the turn boundary clears the participation record.
    ChallengedThisTurn,
}

/// Position on a stack of cards.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum StackPosition {
    /// The top card of the stack.
    Top,
    /// Any card underneath the top card.
    Underneath,
}

/// A characteristic comparison filter for queries.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatFilter {
    /// Which characteristic to compare.
    pub characteristic: Characteristic,
    /// The comparison.
    pub op: ComparisonOp,
    /// The value compared against.
    pub value: Box<ValueExpr>,
}

/// A printed-cost comparison. Cost filters read the card definition's cost,
/// never the amount paid to play it (CR 1.5.4, CR 4.3.5).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintedCostFilter {
    /// The comparison.
    pub op: ComparisonOp,
    /// The printed cost compared against.
    pub value: u8,
}

/// A printed-cost comparison whose bound is a referenced object's current
/// characteristic value, read at selection time ([CR 4.6.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-2)
/// resolution-time characteristic reads), encoding wordings such as
/// "return chosen item with cost equal to or less than this character's
/// {S}". The candidate side stays the definition's printed cost, never the
/// amount paid to play it (CR 1.5.4, CR 4.3.5), matching the
/// fixed-threshold [`PrintedCostFilter`]; only the bound is live. The
/// reference resolves like other scalar reads: a dissolved source or an
/// unpopulated binding fails the selection loudly instead of matching
/// every candidate or none.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicCostFilter {
    /// The comparison between the candidate's printed cost and the bound.
    pub op: ComparisonOp,
    /// The object whose characteristic supplies the bound.
    pub of: ReferenceExpr,
    /// The referenced object's characteristic that supplies the bound.
    pub characteristic: Characteristic,
}

/// The play-option family a played-card filter can require: which named
/// way of playing the card the play used (CR 4.3.2.2). A filter names only
/// the family; any Shift target requirement or cost matches `Shift`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PlayOptionFilter {
    /// The normal play process.
    Normal,
    /// A Shift play, whatever its target requirement or cost.
    Shift,
    /// A Sing play.
    Sing,
    /// A free play.
    Free,
}

/// Filters on a played card beyond its kind and actor. All configured
/// filters must match the played card's definition, except `play`, which
/// reads the play's recorded option provenance, and `source`, which reads
/// the event's source relation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayedCardFilter {
    /// How the played card relates to the trigger's source, encoding
    /// "whenever you play another item" wordings. `Any` is the default and
    /// is omitted from canonical card files.
    #[serde(default, skip_serializing_if = "PlayedCardSource::is_any")]
    pub source: PlayedCardSource,
    /// Required classifications, all of which must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classifications: Option<Vec<Classification>>,
    /// A name filter with its matching mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<NameFilter>,
    /// A printed-cost comparison.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<PrintedCostFilter>,
    /// A characteristic comparison against the played card's printed
    /// definition ("a character with 4 {S} or more"). Like the other
    /// provenance filters it reads the definition — instances keep their
    /// characteristics after leaving play — and its value expression
    /// evaluates at trigger time without effect bindings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat: Option<StatFilter>,
    /// The named play option the play must have used. A play without a
    /// named option — an effect paying a configured unnamed alternate
    /// cost — matches no filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<PlayOptionFilter>,
}

/// How a played card must relate to the trigger's source object.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PlayedCardSource {
    /// Any played card may match.
    #[default]
    Any,
    /// The card carrying the ability itself was played.
    Source,
    /// A card other than the source was played.
    OtherThanSource,
}

impl PlayedCardSource {
    /// Whether the relation is the default any-play relation, so canonical
    /// card files omit it.
    #[must_use]
    pub const fn is_any(source: &Self) -> bool {
        matches!(source, Self::Any)
    }
}

/// A bound-group membership filter for queries.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupFilter {
    /// The bound group to test membership in.
    pub group: BindingId,
    /// Whether membership is required (true) or forbidden (false).
    pub require_member: bool,
}

/// A player-ranking criterion: rank players by the number of cards
/// matching the counted query and take the players tied for the
/// maximum count.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PlayerRanking {
    /// The counted query; its `owner` must be `PlayerRef::Any` so the
    /// matches are grouped by each card's owner.
    pub query: Box<CardQuery>,
}

/// Who makes a selection.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Chooser {
    /// The controller of the resolving effect.
    #[default]
    Controller,
    /// The player whose action triggered the ability.
    TriggeringPlayer,
    /// A specific referenced player.
    Specific(PlayerRef),
    /// The engine's seeded RNG decides.
    Random,
}

/// Who may see the options during a selection.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum SelectionVisibility {
    /// All players see the options.
    #[default]
    Public,
    /// Only the chooser sees the options; matters in private zones.
    PrivateToChooser,
}

/// Whether a selection's choices must be distinct.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Distinctness {
    /// Choices may repeat unless a rule says otherwise.
    NotRequired,
    /// Choices are distinct card instances; one instance cannot be chosen
    /// twice within the selection.
    #[default]
    CardInstance,
}

/// A card selection: query, quantity, chooser, visibility, and distinctness.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardSelection {
    /// Which cards are eligible.
    pub query: CardQuery,
    /// How many to select.
    pub quantity: Quantity,
    /// Who selects.
    #[serde(default)]
    pub chooser: Chooser,
    /// Who sees the options.
    #[serde(default)]
    pub visibility: SelectionVisibility,
    /// Whether choices must be distinct instances.
    #[serde(default)]
    pub distinct_by: Distinctness,
}

/// A selection over cards, players, names, modes, cost branches, stack
/// entries, or random hidden-zone cards.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SelectionExpr {
    /// A card selection.
    Card(Box<CardSelection>),
    /// A player selection.
    Player {
        /// How many players to select.
        quantity: Quantity,
        /// Who selects.
        chooser: Chooser,
        /// The ranking criterion; when set, the candidates are the
        /// players tied for the maximum count of cards matching the
        /// criterion's counted query.
        criterion: Option<PlayerRanking>,
    },
    /// Naming a card from the card namespace; not a card selection.
    Name {
        /// Who names.
        chooser: Chooser,
        /// Who sees the naming.
        visibility: SelectionVisibility,
    },
    /// Selecting effect modes for a modal effect.
    Mode {
        /// How many modes to select.
        quantity: Quantity,
        /// Who selects.
        chooser: Chooser,
    },
    /// Selecting among alternative cost branches.
    CostBranch {
        /// How many branches to select.
        quantity: Quantity,
        /// Who selects.
        chooser: Chooser,
    },
    /// Selecting an entry on a referenced stack.
    StackEntry {
        /// The bound stack.
        stack: BindingId,
        /// Which position to select from.
        position: StackPosition,
    },
    /// A random card from a hidden zone, driven by the seeded RNG.
    RandomHiddenCard {
        /// Which hidden zone.
        zone: Zone,
        /// Whose zone.
        owner: PlayerRef,
    },
}

/// When a generated effect or modifier ends.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Duration {
    /// Lasts while the source card remains in play.
    IndefiniteWhileSourceInPlay,
    /// Ends at the official end-of-turn checkpoint of the current turn.
    ThisTurn,
    /// Ends at the start of the referenced player's next turn.
    UntilStartOfNextTurn(PlayerRef),
    /// Lasts through the referenced player's next turn.
    DuringNextTurn(PlayerRef),
    /// Lasts through the next turn of the affected object's controller,
    /// encoding “during their next turn” independently of who controlled
    /// the effect that created the duration.
    DuringNextTurnOfTargetController,
    /// Ends when the condition stops holding.
    While(Box<ConditionExpr>),
    /// Ends when its uses are consumed.
    UntilConsumed,
    /// Ends when the queried event occurs.
    UntilEvent(Box<EventQuery>),
}

/// How often an ability may be used.
///
/// Once-per-turn and once-per-resolution receipts are consumed by successful
/// full resolution, not by queueing.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum UsagePolicy {
    /// No occurrence limit.
    #[default]
    Unlimited,
    /// At most once per turn, checked at resolution.
    OncePerTurn,
    /// At most once per resolution, checked at resolution.
    OncePerResolution,
}

/// How the source object must participate in a challenge-caused
/// banishment for [`TriggerExpr::CharacterBanishedInChallenge`] to match.
/// A participant's role in a challenge: the challenging character or the
/// character being challenged (CR 4.6.1).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ChallengeRole {
    /// The character declared as challenging.
    Challenger,
    /// The character being challenged.
    Defender,
}

/// Official rule [CR 1.8.1.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-8-1-4)
/// attributes a damage banishment to a character whose damage the victim
/// took in a challenge since the last game state check.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ChallengeParticipation {
    /// The source's own challenge damage banished the victim: "whenever
    /// this character banishes another character in a challenge".
    Banisher,
    /// The source itself was the banished victim, in either role: "when
    /// this character is banished in a challenge".
    Victim,
    /// The source itself was the banished victim and was the challenging
    /// character: "when this character challenges and is banished".
    ChallengerVictim,
    /// The source itself was the banished victim and was the challenged
    /// character: "when this character is challenged and banished".
    DefenderVictim,
    /// Another character controlled by the source's controller was
    /// banished: "whenever one of your other characters is banished in a
    /// challenge".
    AnotherControlledVictim,
}

/// How a banished card must relate to the trigger's source object.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum BanishedCardSource {
    /// Any card may match.
    #[default]
    Any,
    /// The card carrying the ability itself was banished.
    Source,
    /// A card other than the source was banished.
    OtherThanSource,
}

/// Filters identifying the card or character whose banishment matters.
///
/// Keyword filters read the victim's effective keyword set immediately
/// before it leaves play. Owner filters use the victim's controller in
/// play, matching "one of your characters" wording.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct BanishedCardFilter {
    /// How the banished card relates to the trigger's source.
    #[serde(default)]
    pub source: BanishedCardSource,
    /// Whose banished character counts, relative to the trigger controller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<PlayerRef>,
    /// An effective keyword the victim must have had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword: Option<KeywordKind>,
    /// Printed classifications the victim must have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classifications: Option<Vec<Classification>>,
    /// A printed-name filter the victim must satisfy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<NameFilter>,
}

/// Which declared participant a challenge trigger's source must be.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ChallengeDeclarationParticipation {
    /// The source is the challenging character.
    Challenger,
    /// The source is the character being challenged.
    Defender,
    /// A character controlled by the trigger's controller is the
    /// challenging character, encoding board-wide wordings such as
    /// "whenever one of your characters challenges".
    ControlledChallenger,
    /// A character controlled by the trigger's controller is the character
    /// being challenged.
    ControlledDefender,
}

/// How a moved card must relate to the trigger's source object.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum MovedCardSource {
    /// Any card may match.
    #[default]
    Any,
    /// The card carrying the ability itself was moved.
    Source,
    /// A card other than the source was moved.
    OtherThanSource,
}

/// Filters identifying the card whose zone move matters: its relation to
/// the trigger's source, its owner, and its kind. Owner scopes read the
/// moved card's instance owner, which survives the move.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct MovedCardFilter {
    /// How the moved card relates to the trigger's source.
    #[serde(default)]
    pub source: MovedCardSource,
    /// Whose moved card counts, relative to the trigger controller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<PlayerRef>,
    /// The moved card's definition kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<KindFilter>,
}

/// Filters identifying the discarded card: its definition kind and printed
/// definition. A discarded card leaves play-less zones with its instance
/// but no object, so there is no live state and no keyword snapshot to
/// read — only printed data.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct DiscardedCardFilter {
    /// The discarded card's definition kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<KindFilter>,
    /// Printed classifications the discarded card must have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classifications: Option<Vec<Classification>>,
    /// A printed-name filter the discarded card must satisfy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<NameFilter>,
}

/// Which character a "while here" event is about (CR 5.6.6). The subject
/// is read from the event's own provenance, never from a reference: a
/// location trigger watches the event's characters, and only the event
/// knows which character it was about.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum HereSubject {
    /// The event's source object: the questing character, the challenging
    /// character, or the banished character, depending on the inner
    /// trigger's event kind.
    EventSource,
    /// The character the challenge provenance names as the banisher: the
    /// character that dealt the damage which banished the victim. Only
    /// challenge events carry this provenance.
    Banisher,
}

/// When an ability triggers. Independent trigger conditions are separate
/// `TriggerExpr` values, not one compound predicate.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum TriggerExpr {
    /// The card carrying the ability was played.
    ThisCardPlayed,
    /// A character was banished as a result of damage taken from a
    /// character in a challenge, provenance-distinct from effect
    /// banishment (CR 1.8.1.4). Victim participations match even though
    /// the source object leaves play: the scan reads the banished card's
    /// abilities through the event's provenance.
    CharacterBanishedInChallenge {
        /// How the source object must participate in the banishment.
        participation: ChallengeParticipation,
        /// Additional victim ownership, classification, name, or keyword filters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<BanishedCardFilter>,
    },
    /// A character was banished by any legal cause. Challenge banishments
    /// also match unless the trigger explicitly uses
    /// [`TriggerExpr::CharacterBanishedInChallenge`].
    CharacterBanished {
        /// Which banished victim counts.
        filter: BanishedCardFilter,
    },
    /// A card of the filtered kind was played by the scoped player,
    /// encoding "whenever you play a character/item/action" wordings.
    /// The played card's kind reads event provenance, not its current
    /// zone, so an action still matches after moving to the discard.
    CardPlayed {
        /// Which card kinds count; songs are actions, so
        /// [`KindFilter::Action`] includes them while [`KindFilter::Song`]
        /// narrows to songs only.
        kind: KindFilter,
        /// Whose play counts, relative to the trigger's controller.
        /// [`PlayerRef::Iterated`] is never valid here: triggers match
        /// events outside per-player iteration.
        player: PlayerRef,
        /// Additional printed-name, classification, or printed-cost filters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<PlayedCardFilter>,
    },
    /// A character quested; the card reference filters which quest counts,
    /// such as the source itself.
    CharacterQuested {
        /// The questing card, or any character when omitted.
        card: Option<Box<ReferenceExpr>>,
        /// Whose quest counts, relative to the trigger controller. `None`
        /// preserves the legacy any-player meaning used by card-printed
        /// self triggers; generated floating triggers use an explicit scope.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
    },
    /// A card was chosen by an ability's selection, such as the character
    /// a Support ability adds its strength to (CR 8.13.1). The watcher
    /// sees the choice through the [`EventKind::CardChosen`] event; the
    /// `chosen` scope reads the chosen cards' controllers, so "one of
    /// your characters is chosen" matches only choices of that
    /// controller's characters.
    CardChosen {
        /// Whose chosen cards count, relative to the trigger controller.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chosen: Option<PlayerRef>,
    },
    /// A character sang a song (CR 5.4.4.2). The watcher sees the
    /// performance through the [`EventKind::CharacterSangSong`] event,
    /// whose source is the singer and whose subject is the song. The
    /// `card` reference narrows which singer counts; only the source card
    /// itself is supported, because a trigger can only watch its own
    /// bearer's performances.
    CharacterSangSong {
        /// The singing character, or any singer when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<Box<ReferenceExpr>>,
    },
    /// A card was drawn from a player's deck (CR 1.12.1). The drawer is read
    /// from the drawn card's owner. `player` narrows whose draws count, and
    /// `own_turn` restricts to draws made during the drawer's own turn (the
    /// drawer is the active player), encoding "during each opponent's turn,
    /// whenever they draw".
    CardDrawn {
        /// Whose draws count, relative to the trigger controller.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
        /// Whether the draw must happen during the drawer's own turn.
        #[serde(default)]
        own_turn: bool,
    },
    /// A challenge was declared with the source in the configured role.
    ChallengeDeclared {
        /// Which participant the source object must be.
        participation: ChallengeDeclarationParticipation,
    },
    /// Damage was dealt in a challenge (CR 4.6.6). The watcher sees the deal
    /// through a [`EventKind::DamageDealt`] event carrying challenge
    /// provenance, whose source is the attacker and whose subject is the
    /// victim. The trigger requires the watcher to be the attacker dealing
    /// damage to *another* character: the victim must be a character other
    /// than the source, encoding "deals damage to another character in a
    /// challenge". The `victim` scope narrows whose characters count.
    ChallengeDamageDealt {
        /// Whose victim characters count, relative to the trigger controller.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        victim: Option<PlayerRef>,
    },
    /// An in-play object was readied (CR 3.2.1.1 for the Ready step; the
    /// `Ready` effect readies too). Only objects that actually transition
    /// from exerted to ready record the event, so the trigger fires on
    /// readyings, not on unrelated events.
    ObjectReadied {
        /// The readied card, or any readied object when omitted. Only the
        /// ability's own source card is supported; other references are a
        /// validation error because they could never match.
        card: Option<Box<ReferenceExpr>>,
        /// Whose readying counts, relative to the trigger controller: the
        /// active player in the Ready step, the effect controller for an
        /// effect ready. `None` preserves the any-player meaning.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
    },
    /// A character took damage; challenge damage (CR 4.6.6) and effect
    /// damage both record the event, and a deal fully reduced by Resist is
    /// still a deal (CR 8.8.2).
    CharacterDamaged {
        /// The damaged card, or any damaged character when omitted. Only
        /// the ability's own source card is supported; other references
        /// are a validation error because they could never match.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<Box<ReferenceExpr>>,
        /// Whose character must be damaged, resolved against the damaged
        /// card's owner — not the event's controller, which names the
        /// damage source's controller. `None` matches any victim.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        victim: Option<PlayerRef>,
    },
    /// Damage was removed from a character by a resolving effect; the
    /// event's controller is the remover.
    DamageRemoved {
        /// Which healed card counts, as a query over the healed card (in
        /// play at the removal). `None` matches any healed character; a
        /// `owner: You` query encodes "from one of your characters".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<Box<CardQuery>>,
        /// Who must have removed the damage, relative to the trigger
        /// controller. `None` preserves the any-remover meaning.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
    },
    /// A card was discarded from a hand. One event is recorded per
    /// discarded card, so a batch discard is one trigger opportunity per
    /// card. The `player` scope resolves against the discarded card's
    /// owner — the player whose hand the card left — not the event's
    /// controller, which names the discarding effect's controller.
    CardDiscarded {
        /// Printed-kind, classification, or name filters on the discarded
        /// card.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<DiscardedCardFilter>,
        /// Whose discard counts, relative to the trigger controller. `None`
        /// matches any owner.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
    },
    /// The Start-of-Turn Phase began (CR 3.2.1.4).
    StartOfTurn,
    /// The End-of-Turn Phase began (CR 3.4.1.1).
    EndOfTurn,
    /// A card left play (CR 7.1 zone-change departures). The card filter
    /// only ever matches the ability's own source object, so a character's
    /// own "when he leaves play" ability fires even though the card is no
    /// longer in play when the scan runs.
    CardLeftPlay {
        /// The leaving card, or any departing card when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<Box<ReferenceExpr>>,
        /// Whose leaving card counts, resolved against the departing
        /// card's owner. `None` matches any owner.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
    },
    /// A card moved between zones, watched over the recorded zone-change
    /// events: [`EventKind::CardMoved`] and play-origin
    /// [`EventKind::CardLeftPlay`] (a play-to-hand return is a departure
    /// in the event vocabulary). The scopes read the event's origin and
    /// destination provenance; `None` means any zone.
    CardMoved {
        /// The zone the moved card must have come from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<Zone>,
        /// The zone the moved card must enter.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<Zone>,
        /// Additional source-relation, owner, and kind filters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<MovedCardFilter>,
    },
    /// A card was put into a player's inkwell (CR 4.2). The turn ink
    /// action, effect-initiated inks, and zone moves into the inkwell all
    /// record the [`EventKind::InkedCard`] event, one per inked card, so a
    /// batch ink is one trigger opportunity per card. The `inkwell` scope
    /// reads the destination inkwell's owner — the player whose inkwell
    /// accepted the card — encoding "whenever a card is put into your
    /// inkwell"; the `card` scope reads the inked card's owner, encoding
    /// "whenever one of your cards is inked".
    CardInked {
        /// Whose inkwell the card entered, relative to the trigger
        /// controller. `None` matches any inkwell.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inkwell: Option<PlayerRef>,
        /// Whose card was inked, relative to the trigger controller.
        /// `None` matches any inked card.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<PlayerRef>,
    },
    /// A play cost was paid, watching the recorded
    /// [`EventKind::PaymentApplied`] event and encoding "whenever you pay
    /// N {I} or less to play a card". The trigger is fixed to play-purpose
    /// payments — [`PaymentPurpose::PlayCard`] and
    /// [`PaymentPurpose::PlayAction`] — so it matches normal plays of
    /// characters, items, and actions; alternate costs (Shift, singing,
    /// free plays) record [`PaymentPurpose::AlternateCost`] and never
    /// match. The `player` scope reads the payer. The `kind` scope requires
    /// the payment to have consumed at least one resource of that kind, and
    /// the `amount` bound is measured against the total ink paid — exerted
    /// ink cards plus removed ink drop counters (CR 4.3.2.4). A payment
    /// made only of ink drop counters therefore does not match
    /// `kind: Ink`, because CR 1.13.1.2 keeps the two resources distinct.
    PaymentApplied {
        /// Whose payment counts, relative to the trigger controller.
        /// `None` matches any payer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
        /// The resource kind the payment must have consumed.
        kind: PaymentKind,
        /// The bound on the total ink paid.
        amount: PaymentAmountBound,
    },
    /// A character moved to a location (CR 4.7.4), encoding "whenever a
    /// character moves here" and "whenever you move a character here".
    CharacterMovedToLocation {
        /// Which destination location counts, relative to the watching
        /// ability's source. Only [`ReferenceExpr::Source`] is supported on a
        /// location source, or `None` for any location.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        location: Option<Box<ReferenceExpr>>,
        /// Whose move counts, resolved against the moving character's
        /// controller. `None` matches any player.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerRef>,
    },
    /// An event at the watcher's location: the "while here" wording on
    /// location abilities (CR 5.6.6). `subject` reads the event's character
    /// from its provenance; that character must be at the watching location
    /// for the trigger to match, and the inner trigger then matches with
    /// the subject as its watcher, so the inner trigger's filters read the
    /// event's character rather than the location. Validation restricts
    /// this wrapper to location-kind definitions and to the event kinds a
    /// "while here" wording can be about.
    EventAtLocation {
        /// Which character the event is about.
        subject: HereSubject,
        /// The event trigger, matched against the subject character.
        trigger: Box<TriggerExpr>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantity_allows_zero_matches_documented_semantics() {
        assert!(Quantity::Exactly(0).allows_zero());
        assert!(!Quantity::Exactly(1).allows_zero());
        assert!(Quantity::UpTo(2).allows_zero());
        assert!(!Quantity::AtLeast(1).allows_zero());
        assert!(Quantity::AtLeast(0).allows_zero());
        assert!(!Quantity::Between { min: 1, max: 2 }.allows_zero());
        assert!(Quantity::Between { min: 0, max: 2 }.allows_zero());
        assert!(Quantity::AnyNumber.allows_zero());
        assert!(Quantity::AllMatching.allows_zero());
    }

    #[test]
    fn a_quantity_minimum_clamps_to_the_available_candidates() {
        assert_eq!(Quantity::Exactly(2).with_clamped_min(1), Quantity::Exactly(1));
        assert_eq!(Quantity::Exactly(2).with_clamped_min(5), Quantity::Exactly(2));
        assert_eq!(Quantity::AtLeast(3).with_clamped_min(2), Quantity::AtLeast(2));
        assert_eq!(
            Quantity::Between { min: 2, max: 4 }.with_clamped_min(1),
            Quantity::Between { min: 1, max: 4 }
        );
        assert_eq!(Quantity::UpTo(3).with_clamped_min(0), Quantity::UpTo(3));
        assert_eq!(Quantity::AllMatching.with_clamped_min(0), Quantity::AllMatching);
    }

    #[test]
    fn every_closed_set_selector_expands() {
        for name in [
            "AnyCharacter",
            "YourCharacter",
            "OpposingCharacter",
            "YourHand",
            "YourDeck",
            "YourDiscardItems",
        ] {
            assert!(selector_query(name).is_ok(), "{name} must expand");
        }
        assert!(selector_query("EveryCharacter").is_err(), "outside the closed set");
    }

    #[test]
    fn comparison_ops_hold_for_ordered_values() {
        let cases = [
            (ComparisonOp::Equal, 2, 2, true),
            (ComparisonOp::Equal, 2, 3, false),
            (ComparisonOp::NotEqual, 2, 3, true),
            (ComparisonOp::Greater, 3, 2, true),
            (ComparisonOp::Greater, 2, 2, false),
            (ComparisonOp::GreaterOrEqual, 2, 2, true),
            (ComparisonOp::Less, -3, 0, true),
            (ComparisonOp::LessOrEqual, 0, 0, true),
        ];
        for (op, left, right, expected) in cases {
            assert_eq!(op.holds(left, right), expected, "for {op:?}({left}, {right})");
        }
    }

    #[test]
    fn zone_privacy_matches_cr_7_1() {
        assert!(Zone::Deck.is_private());
        assert!(Zone::Hand.is_private());
        assert!(Zone::Inkwell.is_private());
        assert!(!Zone::Play.is_private());
        assert!(!Zone::Discard.is_private());
        assert!(!Zone::Bag.is_private());
    }

    #[test]
    fn binding_id_rejects_invalid_shapes() {
        for invalid in ["", "Chosen", "cho-sen", "chosen 2"] {
            assert_eq!(BindingId::from_str(invalid), Err(InvalidBindingId), "for {invalid:?}");
        }
        assert!(BindingId::from_str("damage_removed").is_ok());
    }

    #[test]
    fn effect_step_ids_preserve_written_position() {
        assert_eq!(EffectStepId::new(0).get(), 0);
        assert_eq!(EffectStepId::new(7).get(), 7);
    }

    #[test]
    fn card_selection_defaults_to_distinct_controller_chosen_public() {
        let selection: CardSelection = serde_json_from_ron_shape_only();
        assert_eq!(selection.chooser, Chooser::Controller);
        assert_eq!(selection.visibility, SelectionVisibility::Public);
        assert_eq!(selection.distinct_by, Distinctness::CardInstance);
    }

    // The loader owns RON parsing; this helper only proves the defaults are
    // reachable through the type's construction path used by tests.
    fn serde_json_from_ron_shape_only() -> CardSelection {
        CardSelection {
            query: CardQuery {
                keyword: None,
                zone: Zone::Play,
                owner: PlayerRef::Any,
                card_type: KindFilter::Character,
                not_card_type: None,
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
                at_location: None,
                dynamic_cost: None,
            },
            quantity: Quantity::UpTo(2),
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }
    }
}
