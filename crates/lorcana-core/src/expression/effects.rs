//! The effect tree: ordered clauses, selections with bindings, primitive
//! operations, and generated triggers and replacements.
//!
//! Effects resolve in written order, doing as much as possible per clause.
//! Cost-gated clauses use [`EffectExpr::PayThen`]; a failed payment does not
//! execute its dependent effect, while independent clauses still resolve
//! where the rules allow.

use serde::{Deserialize, Serialize};

use crate::expression::cost::{CostExpr, Placement};
use crate::expression::values::{
    BindingId, CardQuery, CardSelection, Chooser, ConditionExpr, Duration, KindFilter, PlayerRef,
    PrintedCostFilter, Quantity, ReferenceExpr, SelectionExpr, SelectionVisibility, ShuffleScope,
    ValueExpr, Zone,
};
use crate::schema::Classification;

/// A reference to a game object as an effect target.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ObjectRef {
    /// The card the ability or effect is on.
    Source,
    /// The card instance carrying the ability.
    ThisCard,
    /// A bound group of objects.
    Binding(BindingId),
    /// Each player's part of a per-player bound group.
    PerPlayer(BindingId),
    /// The object whose challenge damage banished the victim in the event
    /// that triggered this ability.
    TriggeringChallengeBanisher,
    /// The object for the card that caused the triggering event, while it
    /// remains in play.
    TriggeringCard,
    /// Perform a selection now and act on the selected objects: the inline
    /// single-target form. An inline selection is used by exactly that
    /// effect; reusing one across steps requires an explicit `bind`.
    Select(Box<CardSelection>),
}

/// How much of something an operation applies: exactly the value, or up to
/// the value with zero allowed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AmountSpec {
    /// Apply exactly the valued amount.
    Exactly(Box<ValueExpr>),
    /// Apply any amount from zero up to the valued amount, chosen by the
    /// affected player where the rules allow.
    UpTo(Box<ValueExpr>),
}

/// The timing of a modifier's amount: resolved once and stored, or
/// continuously recalculated while the modifier applies.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ValueTiming {
    /// Evaluated once when the modifier is applied, then stored.
    Resolved(Box<ValueExpr>),
    /// Recalculated from current state whenever relevant state changes.
    Current(Box<ValueExpr>),
}

/// Which characteristic or rule a modifier changes.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ModifierCharacteristic {
    /// Strength.
    Strength,
    /// Willpower.
    Willpower,
    /// Lore.
    Lore,
    /// Permission to quest.
    CanQuest,
    /// Permission to challenge.
    CanChallenge,
    /// Permission to take challenge damage.
    CanTakeChallengeDamage,
    /// Permission to ready during readiness phases.
    CanReady,
    /// The inkable property: the bearer counts as having any ink type
    /// (◉, CR 4.2.2), so the ink action accepts it even though its printed
    /// definition is not inkable. The property is scoped to a player's
    /// hand — hand cards are not in-play objects — so a continuous static
    /// carries it over a hand-zone query target; an effect-created
    /// [`EffectExpr::ApplyModifier`] form has no object to attach to and
    /// fails loudly.
    Inkable,
}

/// How a modifier combines with the current value.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ModifierOperation {
    /// Add the amount.
    Add,
    /// Subtract the amount.
    Subtract,
    /// Set the value, ignoring the previous one.
    Set,
}

/// Where a destination zone's owner is taken from, for owner-relative
/// destinations in per-player effects.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum DestinationOwner {
    /// The controller of the resolving effect.
    #[default]
    EffectController,
    /// Each moved card's own owner.
    CardOwner,
    /// The player the per-player iteration is currently visiting.
    IteratedPlayer,
}

/// How a card played by an effect pays its cost.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EffectPlayCost {
    /// Play through the normal printed cost.
    Normal,
    /// Play for free as an alternate cost; the printed cost is unchanged.
    Free,
    /// Play using the supplied alternate cost.
    AlternateCost(Box<CostExpr>),
}

/// Typed legality limits for an effect-initiated play (CR 1.5.5.3). The
/// play seam checks every candidate against these limits before paying or
/// moving anything, so an illegal candidate never causes a partial play.
/// Printed-cost bounds read the definition's cost: payment modifiers and
/// free plays never change legality (CR 1.5.4, CR 4.3.5).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectPlayRestrictions {
    /// Restricts the play by card kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<KindFilter>,
    /// Classifications the played card's definition must carry, all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classifications: Option<Vec<Classification>>,
    /// A printed-cost comparison, independent of payment modifiers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printed_cost: Option<PrintedCostFilter>,
    /// The candidate's printed cost must not exceed the bound card's
    /// printed cost, encoding "the same cost or less" wordings whose
    /// ceiling is known only at resolution (CR 4.3.5.3's alternate-cost
    /// plays keep printed-cost legality). The binding must hold exactly
    /// one card; anything else fails loudly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most_cost_of: Option<BindingId>,
    /// The zone the card must be played from. Set 1 plays only from the
    /// hand; other zones are a loud engine error, not a silent widening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_zone: Option<Zone>,
    /// The card the played card must have the same name as (for Hades
    /// "play a character with the same name as the banished character"
    /// wordings). The binding must hold exactly one card; anything else
    /// fails loudly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_name_as: Option<BindingId>,
}

/// Where revealed or looked-at cards come from.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum RevealSource {
    /// A zone owned by a player.
    Zone {
        /// Which zone.
        zone: Zone,
        /// Whose zone.
        owner: PlayerRef,
    },
    /// The top cards of a player's deck.
    TopOfDeck {
        /// How many cards.
        count: u32,
        /// Whose deck.
        owner: PlayerRef,
    },
    /// A bound group of cards.
    Group(BindingId),
}

/// The outcome of an optional effect, recorded when it resolves.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum OptionalOutcome {
    /// The player declined the option.
    Declined,
    /// The player accepted but the clause changed no game state.
    ChosenButNoEffect,
    /// The player accepted and the clause resolved.
    Resolved,
}

/// One effect clause. Structural clauses compose; primitives perform game
/// operations and bind their actual outcomes.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EffectExpr {
    /// Resolve the clauses in written order, doing as much as possible for
    /// each.
    Sequence(Vec<EffectExpr>),
    /// Let the chooser accept or decline the clause; the outcome is exposed
    /// so later clauses can distinguish declined from accepted-but-ineffective.
    Optional {
        /// The optional clause.
        effect: Box<EffectExpr>,
        /// Binds the [`OptionalOutcome`] when set.
        bind_outcome: Option<BindingId>,
    },
    /// Run one clause when the condition holds, optionally another otherwise.
    If {
        /// The tested condition.
        condition: ConditionExpr,
        /// Runs when the condition holds.
        then_effect: Box<EffectExpr>,
        /// Runs otherwise.
        else_effect: Option<Box<EffectExpr>>,
    },
    /// Let the chooser select exactly one mode and resolve only it.
    ChooseOne {
        /// The mode clauses.
        modes: Vec<EffectExpr>,
        /// Binds the selected mode's index when set.
        bind_mode: Option<BindingId>,
        /// Who selects.
        chooser: Chooser,
    },
    /// Let the chooser select modes within the quantity and resolve only the
    /// selected ones; the mode choice is typed context for later clauses.
    ChooseModes {
        /// The mode clauses.
        modes: Vec<EffectExpr>,
        /// How many modes may be selected.
        quantity: Quantity,
        /// Who selects.
        chooser: Chooser,
    },
    /// Pay the cost during resolution; the dependent effect runs only when
    /// the payment succeeds.
    PayThen {
        /// The cost to pay.
        cost: Box<CostExpr>,
        /// Runs only after a successful payment.
        effect: Box<EffectExpr>,
        /// Binds the payment record when set, exposing cost-produced
        /// references such as selected singers.
        bind_payment: Option<BindingId>,
    },
    /// Perform a selection over players: the selection may rank
    /// players by a counted query, in which case the candidates are
    /// the tied winners.
    SelectPlayers {
        /// The player selection.
        selection: Box<SelectionExpr>,
        /// Binds the selected players when set.
        bind: Option<BindingId>,
    },
    /// Bind a computed value under a name.
    Bind {
        /// The binding name.
        name: BindingId,
        /// The value to bind.
        value: Box<ValueExpr>,
    },
    /// Perform a selection and bind the selected objects.
    Select {
        /// The selection to perform.
        selection: Box<CardSelection>,
        /// Binds the selected objects.
        bind: BindingId,
    },
    /// Publish the cards a selection bound as an
    /// [`crate::expression::values::EventKind::CardChosen`] event (CR
    /// 8.13.1): the effect's source object is the choosing object and the
    /// bound cards are the chosen ones. An empty or missing binding records
    /// nothing — no card was chosen — so the event always describes a real
    /// choice other abilities may watch.
    RecordChosen {
        /// The binding holding the chosen cards.
        cards: BindingId,
    },
    /// Resolve a clause for each player in turn order; each phase completes
    /// for all players before any player begins the next phase.
    ForEachPlayer {
        /// Which players participate.
        players: PerPlayerScope,
        /// The clause resolved per player.
        effect: Box<EffectExpr>,
        /// Binds a per-player group of outcomes when set.
        per_player_bind: Option<BindingId>,
    },
    /// Resolve a phased clause per player: each phase completes for every
    /// player in turn order before any player begins the next phase.
    PhasedForEachPlayer {
        /// Which players participate.
        players: PerPlayerScope,
        /// The phases, resolved in written order.
        phases: Vec<EffectExpr>,
        /// Binds a per-player group of outcomes when set.
        per_player_bind: Option<BindingId>,
    },
    /// Apply a modifier to the referenced objects.
    ApplyModifier {
        /// What gets the modifier.
        target: ObjectRef,
        /// Which characteristic or rule changes.
        characteristic: ModifierCharacteristic,
        /// How much, with its evaluation timing.
        amount: ValueTiming,
        /// How the amount combines with the current value.
        operation: ModifierOperation,
        /// When the modifier ends.
        duration: Duration,
        /// For rule preventions, an escape condition that lifts the
        /// prevention while it holds for the prevented object ("can't
        /// ready unless at a location"). Rejected on characteristic
        /// modifiers, which carry no prevention.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unless: Option<ConditionExpr>,
    },
    /// Grant a complete named ability to the referenced objects.
    GrantAbility {
        /// What receives the ability.
        target: ObjectRef,
        /// The stable local ability ID to grant.
        ability: crate::expression::ability::AbilityId,
        /// When the grant ends.
        duration: Duration,
    },
    /// Grant a typed keyword instance to the referenced objects.
    GrantKeyword {
        /// What receives the keyword.
        target: ObjectRef,
        /// The typed keyword instance to grant.
        keyword: crate::expression::keyword::Keyword,
        /// When the grant ends.
        duration: Duration,
    },
    /// Permit the referenced objects to take a normally-illegal action
    /// while the grant is active. Prevention denies; a grant relaxes one
    /// typed illegality and never overrides a prevention.
    GrantPermission {
        /// What receives the permission.
        target: ObjectRef,
        /// The permitted action.
        grant: crate::expression::ability::PermissionGrant,
        /// When the grant ends.
        duration: Duration,
    },
    /// The owners of the referenced cards each draw the valued number of
    /// cards, in ascending player order, for wordings such as "its player
    /// draws a card".
    DrawCardOwners {
        /// The cards whose owners draw.
        of: Box<ReferenceExpr>,
        /// How many cards each owner draws.
        count: Box<ValueExpr>,
        /// Binds the total number drawn when set.
        bind: Option<BindingId>,
    },
    /// Create a floating or delayed trigger that exists outside the bag
    /// under its own duration and may outlive its source card.
    CreateTrigger {
        /// When the created trigger fires.
        trigger: crate::expression::values::TriggerExpr,
        /// What the trigger resolves.
        effect: Box<EffectExpr>,
        /// How long the trigger exists.
        duration: Duration,
        /// Bindings the trigger snapshots at creation and resolves with.
        /// The delayed wording's "them" outlives the creating resolution,
        /// so the named bindings must be established by earlier clauses.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        carry_bindings: Vec<BindingId>,
    },
    /// Create a payment reduction for the controller's next matching card
    /// play. The reduction adjusts the amount paid only; it never rewrites
    /// the played card's printed cost (CR 1.5.4, CR 4.3.6).
    CreatePaymentReduction {
        /// How much less the player pays, as a nonnegative amount.
        amount: Box<ValueExpr>,
        /// Restricts the next play by card kind; `None` matches every card.
        kind: Option<KindFilter>,
        /// When the reduction expires if it is not consumed first.
        duration: Duration,
        /// Activation condition re-evaluated while the reduction is
        /// pending: the reduction applies only while the condition holds,
        /// evaluated state-only with the creating object as its source.
        /// Otherwise it applies no discount and is not consumed, expiring
        /// without effect at its duration boundary. `None` applies
        /// unconditionally.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        condition: Option<ConditionExpr>,
    },
    /// Play cards resolved through a typed reference as a nested play
    /// process. The play plans and pays through the shared payment algebra,
    /// enters play as a normal play event, and schedules an action's effect
    /// as nested work rather than bypassing the bag barrier.
    PlayCards {
        /// The cards to play.
        cards: ReferenceExpr,
        /// Which player plays them.
        player: PlayerRef,
        /// How the play is costed.
        cost: EffectPlayCost,
        /// Typed legality limits enforced at the play seam. An empty value
        /// permits any card the reference resolves to, from its hand.
        #[serde(default)]
        restrictions: EffectPlayRestrictions,
        /// Whether characters entering play land exerted, for printed
        /// wordings such as "they enter play exerted".
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        enter_exerted: bool,
    },
    /// Create a replacement that rewrites proposed events before they occur.
    CreateReplacement {
        /// The proposed events this replacement may rewrite.
        applies_to: ConditionExpr,
        /// The rewriting clause.
        effect: Box<EffectExpr>,
        /// How long the replacement exists.
        duration: Duration,
    },
    /// Move cards resolved through a typed reference rather than a fresh
    /// selection. `expected_zone` confines post-zone-change references to
    /// the zone the triggering card entered, so another simultaneous effect
    /// moving that card first makes this clause find no card.
    MoveReferencedCards {
        /// Which cards to move.
        reference: ReferenceExpr,
        /// The zone the referenced cards must currently occupy, when the
        /// reference is zone-specific.
        expected_zone: Option<Zone>,
        /// Where they go.
        destination: Zone,
        /// Where in the destination they land.
        placement: Placement,
        /// Whose destination zone cards land in.
        destination_owner: DestinationOwner,
        /// Whether the move reveals the cards.
        reveal: bool,
        /// Whether cards entering the inkwell land exerted (CR 7.5.6);
        /// ink always enters facedown.
        #[serde(default)]
        enter_exerted: bool,
        /// Binds the moved cards when set.
        bind: Option<BindingId>,
    },
    /// Move selected cards to a destination zone.
    MoveCards {
        /// Which cards to move; the query may filter a bound group.
        selection: Box<CardSelection>,
        /// Where they go.
        destination: Zone,
        /// Where in the destination they land.
        placement: Placement,
        /// Whose destination zone cards land in.
        destination_owner: DestinationOwner,
        /// Whether cards entering the inkwell land exerted (CR 7.5.6);
        /// ink always enters facedown.
        #[serde(default)]
        enter_exerted: bool,
        /// Binds the moved cards when set.
        bind: Option<BindingId>,
    },
    /// Move the referenced characters to the referenced in-play location
    /// (CR 4.7). Without free-move the destination's move cost is paid
    /// through the payment planner (CR 4.7.3); with free-move no cost is
    /// charged, and location arrival triggers fire either way (CR 4.7.4).
    /// Choices compose through earlier `Select` clauses; the inline
    /// selection form lets this clause own the character choice, while a
    /// destination must be named because the move cost and arrival depend
    /// on it before any character moves.
    MoveToLocation {
        /// Which characters to move; the inline selection form chooses now.
        characters: Box<ObjectRef>,
        /// The in-play location they move to.
        destination: Box<ObjectRef>,
        /// Whether the destination's move cost is ignored.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        free_move: bool,
        /// Binds the moved characters when set.
        bind: Option<BindingId>,
    },
    /// Exert the referenced objects.
    Exert {
        /// What to exert.
        target: ObjectRef,
        /// Binds the successfully exerted objects, which may differ from the
        /// selected ones.
        bind: Option<BindingId>,
    },
    /// Ready the referenced objects.
    Ready {
        /// What to ready.
        target: ObjectRef,
    },
    /// Deal damage from an optional source to the targets.
    DealDamage {
        /// What takes the damage.
        target: ObjectTarget,
        /// How much damage.
        amount: AmountSpec,
        /// The damage source, when one exists.
        source: Option<Box<ReferenceExpr>>,
        /// Binds the actual amount dealt when set.
        bind: Option<BindingId>,
    },
    /// Put damage on the targets without a damage source.
    PutDamage {
        /// What takes the damage.
        target: ObjectTarget,
        /// How much damage.
        amount: AmountSpec,
        /// Binds the actual amount placed when set.
        bind: Option<BindingId>,
    },
    /// Remove damage from the targets; the actual removal may be less than
    /// the configured amount.
    RemoveDamage {
        /// What loses damage.
        target: ObjectTarget,
        /// How much damage may be removed.
        amount: AmountSpec,
        /// Binds the actual amount removed when set.
        bind: Option<BindingId>,
    },
    /// Move damage between objects; the actual move may be less than
    /// requested.
    MoveDamage {
        /// What loses damage.
        from: ObjectTarget,
        /// What gains the removed damage.
        to: ObjectTarget,
        /// How much damage may move.
        amount: AmountSpec,
        /// Binds the actual amount moved when set.
        bind: Option<BindingId>,
    },
    /// The referenced player gains lore.
    GainLore {
        /// Who gains.
        player: PlayerRef,
        /// How much.
        amount: Box<ValueExpr>,
        /// Binds the actual amount gained when set.
        bind: Option<BindingId>,
    },
    /// The referenced player loses lore, floored at zero; the actual loss
    /// may be less than configured.
    LoseLore {
        /// Who loses.
        player: PlayerRef,
        /// How much.
        amount: Box<ValueExpr>,
        /// Binds the actual amount lost when set.
        bind: Option<BindingId>,
    },
    /// The referenced player draws the valued number of cards.
    Draw {
        /// Who draws.
        player: PlayerRef,
        /// How many.
        count: Box<ValueExpr>,
        /// Binds the actual number drawn when set.
        bind: Option<BindingId>,
    },
    /// Discard the selected cards.
    Discard {
        /// Which cards.
        selection: Box<CardSelection>,
        /// Binds the discarded cards when set.
        bind: Option<BindingId>,
    },
    /// Banish the referenced objects.
    Banish {
        /// What to banish.
        target: ObjectTarget,
        /// Binds the successfully banished objects when set.
        bind: Option<BindingId>,
    },
    /// Reveal cards; reveals are public unless visibility says otherwise.
    Reveal {
        /// Which cards.
        from: RevealSource,
        /// Who sees the reveal.
        visibility: SelectionVisibility,
        /// Binds the revealed cards when set.
        bind: Option<BindingId>,
        /// Binds a per-player group of revealed cards when set.
        per_player_bind: Option<BindingId>,
    },
    /// Look at cards privately, forming a bound group that later clauses
    /// operate on, including the remainder after some are moved.
    LookAt {
        /// Which cards.
        from: RevealSource,
        /// How many.
        quantity: Quantity,
        /// Who looks.
        chooser: Chooser,
        /// Binds the looked-at group.
        bind: BindingId,
    },
    /// Search a source for matching cards.
    Search {
        /// Where to search.
        from: RevealSource,
        /// What matches.
        query: Box<CardQuery>,
        /// How many to take.
        quantity: Quantity,
        /// Whether the search is public.
        reveal: bool,
        /// Where taken cards go.
        destination: Zone,
        /// Where in the destination they land.
        placement: Placement,
        /// Whose destination zone cards land in; card-owner destinations
        /// move each card into its own owner's zone (CR 7.2).
        #[serde(default)]
        destination_owner: DestinationOwner,
        /// Whether cards entering the inkwell land exerted (CR 7.5.6);
        /// ink always enters facedown.
        #[serde(default)]
        enter_exerted: bool,
        /// Binds the taken cards when set.
        bind: Option<BindingId>,
    },
    /// Shuffle a player's zone.
    Shuffle {
        /// Which zone.
        zone: Zone,
        /// Whose zone, by player reference or by bound-card owners.
        owner: ShuffleScope,
    },
    /// A placeholder for an action effect the research source names but
    /// whose behavior is not encoded yet.
    Unencoded {
        /// The printed rules text, for review.
        text: String,
    },
}

/// What a damage-family operation acts on.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ObjectTarget {
    /// Perform a selection now and act on the selected objects.
    Select(Box<CardSelection>),
    /// Act on the referenced objects.
    Referenced(Box<ObjectRef>),
}

/// Which players a per-player effect iterates.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PerPlayerScope {
    /// Every player in turn order.
    All,
    /// Every opponent of the effect controller.
    AllOpponents,
    /// The players in a bound group of player IDs, such as the winner
    /// set of a [`crate::expression::values::SelectionExpr::Player`]
    /// selection with a ranking criterion.
    BoundPlayers(BindingId),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_outcomes_distinguish_declined_from_ineffective() {
        let outcomes = [
            OptionalOutcome::Declined,
            OptionalOutcome::ChosenButNoEffect,
            OptionalOutcome::Resolved,
        ];
        assert_eq!(outcomes[0], OptionalOutcome::Declined);
        assert_ne!(outcomes[1], OptionalOutcome::Resolved);
    }

    #[test]
    fn destination_owner_defaults_to_the_effect_controller() {
        assert_eq!(DestinationOwner::default(), DestinationOwner::EffectController);
    }

    #[test]
    fn value_timing_distinguishes_resolved_from_continuous() {
        let resolved = ValueTiming::Resolved(Box::new(ValueExpr::Fixed(3)));
        let current = ValueTiming::Current(Box::new(ValueExpr::Fixed(3)));
        assert_ne!(resolved, current);
    }

    #[test]
    fn effect_sequence_composes_primitives() {
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Exert { target: ObjectRef::ThisCard, bind: None },
            EffectExpr::Bind {
                name: BindingId::new("boosted").expect("valid"),
                value: Box::new(ValueExpr::Fixed(2)),
            },
        ]);
        assert_eq!(
            effect,
            EffectExpr::Sequence(vec![
                EffectExpr::Exert { target: ObjectRef::ThisCard, bind: None },
                EffectExpr::Bind {
                    name: BindingId::new("boosted").expect("valid"),
                    value: Box::new(ValueExpr::Fixed(2)),
                },
            ])
        );
    }
}
