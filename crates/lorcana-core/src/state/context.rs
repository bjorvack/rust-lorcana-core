//! The resolution context: bindings, actual outcomes, per-player groups, and
//! usage receipts.
//!
//! This is machine state, not game state: the resolver threads it through
//! resolution steps and snapshots it for replay. Bindings and per-step actual
//! outcomes are not derivable from the committed event log alone.
//!
//! Usage receipts that must outlive a single resolution, such as
//! once-per-turn exhaustion, live on [`GameState`](super::game::GameState)
//! instead, so state checks and views can observe them.

use std::collections::{BTreeMap, BTreeSet};

use crate::expression::values::{BindingId, EffectStepId, OutcomeMetric};

use super::id::{AbilityInstanceId, CardInstanceId, EffectInstanceId, PlayerId};

/// Which resolving ability a usage receipt belongs to.
///
/// Card abilities are keyed by their ability instance; floating and delayed
/// triggers are keyed by the generated effect that carries their payload.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum UsageKey {
    /// An ability instance on an in-play object.
    Ability(AbilityInstanceId),
    /// A generated effect carrying a floating or delayed trigger.
    Effect(EffectInstanceId),
}

/// A bound value or group of objects from an earlier effect step.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Binding {
    /// Bound card instances: a selection, a moved group, or a payment's
    /// cards.
    Cards(BTreeSet<CardInstanceId>),
    /// A bound scalar value.
    Value(i64),
    /// A per-player group: each participating player's part of the outcome
    /// collected by per-player iteration.
    PerPlayer(BTreeMap<PlayerId, PerPlayerPart>),
    /// A set of bound players, such as a player selection.
    Players(BTreeSet<PlayerId>),
}

/// One player's part of a per-player binding group.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PerPlayerPart {
    /// The card instances this player's clause affected or selected.
    pub cards: BTreeSet<CardInstanceId>,
    /// The scalar this player's clause produced, such as the lore actually
    /// lost. A player affected by zero contributes zero, not an absence.
    pub value: i64,
}

impl PerPlayerPart {
    /// Builds an empty part.
    #[must_use]
    pub const fn new() -> Self {
        Self { cards: BTreeSet::new(), value: 0 }
    }
}

impl Default for Binding {
    fn default() -> Self {
        Self::Cards(BTreeSet::new())
    }
}

/// What an effect step actually achieved, recorded when the step resolves.
///
/// Selections and successful effects are tracked separately because a
/// selected object may not actually be affected.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EffectOutcome {
    /// The card instances the step selected.
    pub selected: BTreeSet<CardInstanceId>,
    /// The card instances the step successfully affected.
    pub affected: BTreeSet<CardInstanceId>,
    /// The amount actually removed, respecting floors.
    pub amount_removed: i64,
    /// The amount actually gained.
    pub amount_gained: i64,
}

impl EffectOutcome {
    /// The value a metric reads from this outcome.
    #[must_use]
    pub fn metric(&self, metric: OutcomeMetric) -> i64 {
        match metric {
            OutcomeMetric::AmountRemoved => self.amount_removed,
            OutcomeMetric::AmountGained => self.amount_gained,
            OutcomeMetric::ObjectsAffected => i64::try_from(self.affected.len()).unwrap_or(0),
            OutcomeMetric::ObjectsSelected => i64::try_from(self.selected.len()).unwrap_or(0),
        }
    }
}

/// The typed context the resolver threads through effect steps.
///
/// Everything is stored in ordered collections so evaluation, snapshots, and
/// replays are deterministic.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ResolutionContext {
    bindings: BTreeMap<BindingId, Binding>,
    /// Bound card names, such as a cost-produced name later queries read.
    names: BTreeMap<BindingId, String>,
    outcomes: BTreeMap<EffectStepId, EffectOutcome>,
    used_receipts: BTreeSet<UsageKey>,
}

impl ResolutionContext {
    /// Creates an empty context.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bindings: BTreeMap::new(),
            names: BTreeMap::new(),
            outcomes: BTreeMap::new(),
            used_receipts: BTreeSet::new(),
        }
    }

    /// Binds a card name under `name`, for later name-matching queries.
    pub fn bind_name(&mut self, name: BindingId, card_name: String) {
        self.names.insert(name, card_name);
    }

    /// The card name bound under `name`, if any.
    #[must_use]
    pub fn name_binding(&self, name: &BindingId) -> Option<&str> {
        self.names.get(name).map(String::as_str)
    }

    /// Binds players under `name`, replacing any previous binding.
    pub fn bind_players(&mut self, name: BindingId, players: impl IntoIterator<Item = PlayerId>) {
        self.bindings.insert(name, Binding::Players(players.into_iter().collect()));
    }

    /// Binds a scalar value under `name`.
    pub fn bind_value(&mut self, name: BindingId, value: i64) {
        self.bindings.insert(name, Binding::Value(value));
    }

    /// Binds card instances under `name`, replacing any previous binding.
    pub fn bind_cards(&mut self, name: BindingId, cards: impl IntoIterator<Item = CardInstanceId>) {
        self.bindings.insert(name, Binding::Cards(cards.into_iter().collect()));
    }

    /// Starts an empty per-player group under `name`.
    pub fn start_per_player_group(&mut self, name: BindingId) {
        self.bindings.insert(name, Binding::PerPlayer(BTreeMap::new()));
    }

    /// Binds a complete per-player group under `name`, replacing any
    /// previous binding.
    pub fn bind_per_player_group(
        &mut self,
        name: BindingId,
        parts: BTreeMap<PlayerId, PerPlayerPart>,
    ) {
        self.bindings.insert(name, Binding::PerPlayer(parts));
    }

    /// Records one player's part of a per-player group.
    ///
    /// Returns `false` when `name` is not bound as a per-player group; the
    /// caller decides whether that is a configuration error.
    pub fn record_per_player_part(
        &mut self,
        name: &BindingId,
        player: PlayerId,
        part: PerPlayerPart,
    ) -> bool {
        match self.bindings.get_mut(name) {
            Some(Binding::PerPlayer(parts)) => {
                parts.insert(player, part);
                true
            }
            _ => false,
        }
    }

    /// Removes `cards` from a bound card group, producing "the rest" for
    /// later clauses.
    ///
    /// Returns the number of cards removed, or `None` when `name` is not
    /// bound as a card group.
    pub fn remove_from_cards(
        &mut self,
        name: &BindingId,
        cards: impl IntoIterator<Item = CardInstanceId>,
    ) -> Option<usize> {
        let Some(Binding::Cards(group)) = self.bindings.get_mut(name) else { return None };
        let before = group.len();
        for card in cards {
            group.remove(&card);
        }
        Some(before - group.len())
    }

    /// The binding under `name`, if any.
    #[must_use]
    pub fn binding(&self, name: &BindingId) -> Option<&Binding> {
        self.bindings.get(name)
    }

    /// Records what an effect step achieved, keyed by its written position.
    pub fn record_outcome(&mut self, step: EffectStepId, outcome: EffectOutcome) {
        self.outcomes.insert(step, outcome);
    }

    /// The recorded outcome of an effect step, if it has resolved.
    #[must_use]
    pub fn outcome(&self, step: EffectStepId) -> Option<&EffectOutcome> {
        self.outcomes.get(&step)
    }

    /// Marks a usage receipt as used for the remainder of this resolution.
    pub fn mark_receipt_used(&mut self, key: UsageKey) {
        self.used_receipts.insert(key);
    }

    /// Whether the usage receipt is already spent within this resolution.
    #[must_use]
    pub fn receipt_is_used(&self, key: UsageKey) -> bool {
        self.used_receipts.contains(&key)
    }

    /// The per-player parts of a bound group, when it is a per-player group.
    #[must_use]
    pub fn per_player_parts(&self, name: &BindingId) -> Option<&BTreeMap<PlayerId, PerPlayerPart>> {
        match self.bindings.get(name) {
            Some(Binding::PerPlayer(parts)) => Some(parts),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(name: &str) -> BindingId {
        BindingId::new(name).expect("valid binding id")
    }

    #[test]
    fn bound_values_are_readable_by_name() {
        let mut context = ResolutionContext::new();
        context.bind_value(binding("lore_lost"), 2);

        match context.binding(&binding("lore_lost")) {
            Some(Binding::Value(value)) => assert_eq!(*value, 2),
            other => panic!("expected a value binding, got {other:?}"),
        }
    }

    #[test]
    fn per_player_group_holds_one_part_per_player() {
        let mut context = ResolutionContext::new();
        let name = binding("lore_lost");
        context.start_per_player_group(name.clone());

        let mut lost_one = PerPlayerPart::new();
        lost_one.value = 1;
        assert!(context.record_per_player_part(&name, PlayerId::new(1), PerPlayerPart::new()));
        assert!(context.record_per_player_part(&name, PlayerId::new(2), lost_one));

        let parts = context.per_player_parts(&name).expect("group");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[&PlayerId::new(2)].value, 1);
        assert_eq!(parts[&PlayerId::new(1)].value, 0, "zero loss contributes zero, not absence");
    }

    #[test]
    fn remainder_removal_tracks_removed_count() {
        let mut context = ResolutionContext::new();
        context.bind_cards(
            binding("looked_at"),
            [CardInstanceId::new(1), CardInstanceId::new(2), CardInstanceId::new(3)],
        );

        let removed = context.remove_from_cards(&binding("looked_at"), [CardInstanceId::new(2)]);
        assert_eq!(removed, Some(1));

        match context.binding(&binding("looked_at")) {
            Some(Binding::Cards(cards)) => {
                assert_eq!(
                    cards,
                    &BTreeSet::from([CardInstanceId::new(1), CardInstanceId::new(3)])
                );
            }
            other => panic!("expected a card group, got {other:?}"),
        }
    }

    #[test]
    fn outcomes_are_recorded_per_step() {
        let mut context = ResolutionContext::new();
        let step = EffectStepId::new(3);
        let mut outcome = EffectOutcome::default();
        outcome.selected.insert(CardInstanceId::new(5));
        outcome.amount_removed = 2;
        context.record_outcome(step, outcome);

        assert_eq!(
            context.outcome(step).expect("recorded").metric(OutcomeMetric::AmountRemoved),
            2
        );
        assert_eq!(
            context.outcome(step).expect("recorded").metric(OutcomeMetric::ObjectsSelected),
            1
        );
        assert!(context.outcome(EffectStepId::new(4)).is_none());
    }

    #[test]
    fn once_per_resolution_receipts_are_tracked() {
        let mut context = ResolutionContext::new();
        let key = UsageKey::Effect(EffectInstanceId::new(9));

        assert!(!context.receipt_is_used(key));
        context.mark_receipt_used(key);
        assert!(context.receipt_is_used(key));
    }

    #[test]
    fn group_read_helpers_distinguish_binding_kinds() {
        let mut context = ResolutionContext::new();
        context.bind_value(binding("lore_lost"), 1);
        context.bind_cards(binding("chosen"), [CardInstanceId::new(1)]);

        assert!(context.per_player_parts(&binding("lore_lost")).is_none());
        assert!(context.per_player_parts(&binding("chosen")).is_none());
        assert!(context.per_player_parts(&binding("missing")).is_none());

        let name = binding("parts");
        context.start_per_player_group(name.clone());
        assert!(context.per_player_parts(&name).expect("group").is_empty());
    }
}
