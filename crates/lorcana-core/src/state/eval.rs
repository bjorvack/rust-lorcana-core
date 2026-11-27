//! Expression and modifier evaluation over [`GameState`].
//!
//! The evaluation cluster lives in its own module so `game.rs` stays focused
//! on state ownership and mutation. Inherent `impl` blocks for the same type
//! may span modules within a crate; nothing here is a separate public type.

use std::collections::BTreeSet;

use crate::expression::keyword::{Keyword, KeywordKind};
use crate::expression::values::{
    CardQuery, Characteristic, ConditionExpr, CountSource, Duration, EventKind, EventQuery,
    KindFilter, PaymentKind, PlayerRef, Predicate, Projection, ReferenceExpr, ValueExpr, Zone,
};
use crate::schema::{CardDefinitionId, CardKind};

use super::context::{Binding, ResolutionContext};
use super::game::{GameState, GameStateError, TurnPhase, ZoneLocation};
use super::id::{CardInstanceId, ModifierId, ObjectInstanceId, PlayerId};
use super::keyword::KeywordGrant;
use super::modifier::{AmountTiming, Modifier, ModifierOperation};

/// The scope a value or condition is evaluated in: the referenced objects,
/// the controller, the modifiers excluded from the calculation, and the
/// resolver's typed context.
///
/// Modifiers evaluate state-only; the resolver threads a
/// [`ResolutionContext`] so bindings and actual outcomes can be read.
pub struct EvalScope<'a> {
    /// The object that produced the expression, if any.
    pub source: Option<ObjectInstanceId>,
    /// The object the expression is evaluated for, if any.
    pub target: Option<ObjectInstanceId>,
    /// The controller of the resolving effect.
    pub controller: PlayerId,
    /// Modifiers excluded from characteristic calculations to break
    /// evaluation cycles.
    pub excluded: &'a [ModifierId],
    /// The resolution context carrying bindings and outcomes, when the
    /// evaluation happens inside effect resolution.
    pub resolution: Option<&'a ResolutionContext>,
}

impl<'a> EvalScope<'a> {
    /// A scope without a resolution context, for state-driven evaluation.
    pub(crate) fn state_only(
        source: Option<ObjectInstanceId>,
        target: Option<ObjectInstanceId>,
        controller: PlayerId,
    ) -> Self {
        Self { source, target, controller, excluded: &[], resolution: None }
    }

    /// The same scope with a resolution context attached.
    pub(crate) fn with_resolution(mut self, resolution: &'a ResolutionContext) -> Self {
        self.resolution = Some(resolution);
        self
    }

    /// The same scope excluding additional modifiers.
    pub(crate) fn with_excluded(mut self, excluded: &'a [ModifierId]) -> Self {
        self.excluded = excluded;
        self
    }

    /// The scope's resolution context, or an evaluation error when none was
    /// threaded.
    fn resolution_ctx(&self) -> Result<&'a ResolutionContext, GameStateError> {
        self.resolution.ok_or(GameStateError::UnsupportedValue(
            "expression requires a resolution context; only effect resolution provides one",
        ))
    }
}

impl GameState {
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
            if !self.is_modifier_active(modifier)? {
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
                ModifierOperation::Subtract => {
                    current.checked_sub(amount).ok_or(GameStateError::IntegerOverflow)?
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
                let scope = EvalScope::state_only(source_object, Some(modifier.target), controller)
                    .with_excluded(&next_excluded);
                self.evaluate_value_with(&modifier.amount, &scope)
            }
        }
    }

    /// Evaluates a value expression for `target` without a resolution
    /// context.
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
        target: Option<ObjectInstanceId>,
        controller: PlayerId,
    ) -> Result<i64, GameStateError> {
        self.evaluate_value_with(expr, &EvalScope::state_only(source, target, controller))
    }

    /// Evaluates a value expression inside effect resolution, so bindings,
    /// actual outcomes, and group aggregations can be read from `context`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] for unsupported sub-expressions or evaluation failures.
    pub fn evaluate_value_in_context(
        &self,
        expr: &ValueExpr,
        source: Option<ObjectInstanceId>,
        target: Option<ObjectInstanceId>,
        controller: PlayerId,
        context: &ResolutionContext,
    ) -> Result<i64, GameStateError> {
        self.evaluate_value_with(
            expr,
            &EvalScope::state_only(source, target, controller).with_resolution(context),
        )
    }

    pub(crate) fn evaluate_value_with(
        &self,
        expr: &ValueExpr,
        scope: &EvalScope<'_>,
    ) -> Result<i64, GameStateError> {
        match expr {
            ValueExpr::Fixed(n) => Ok(i64::from(*n)),
            ValueExpr::Stat { characteristic, of } => {
                let object_id = Self::resolve_reference(of, scope)?;
                self.raw_characteristic_with(object_id, *characteristic, scope.excluded)
            }
            ValueExpr::Add(left, right) => {
                let l = self.evaluate_value_with(left, scope)?;
                let r = self.evaluate_value_with(right, scope)?;
                l.checked_add(r).ok_or(GameStateError::IntegerOverflow)
            }
            ValueExpr::Subtract(left, right) => {
                let l = self.evaluate_value_with(left, scope)?;
                let r = self.evaluate_value_with(right, scope)?;
                l.checked_sub(r).ok_or(GameStateError::IntegerOverflow)
            }
            ValueExpr::Max(left, right) => {
                let l = self.evaluate_value_with(left, scope)?;
                let r = self.evaluate_value_with(right, scope)?;
                Ok(l.max(r))
            }
            ValueExpr::Min(left, right) => {
                let l = self.evaluate_value_with(left, scope)?;
                let r = self.evaluate_value_with(right, scope)?;
                Ok(l.min(r))
            }
            ValueExpr::Conditional { condition, then_value, else_value } => {
                if self.evaluate_condition_with(condition, scope)? {
                    self.evaluate_value_with(then_value, scope)
                } else {
                    self.evaluate_value_with(else_value, scope)
                }
            }
            ValueExpr::Count(source) => self.count_source(source, scope),
            ValueExpr::EventCount(query) => self.count_events(query, scope.controller),
            ValueExpr::EventExists(query) => {
                self.count_events(query, scope.controller).map(|count| i64::from(count > 0))
            }
            ValueExpr::BoundValue(name) => {
                let context = scope.resolution_ctx()?;
                match context.binding(name) {
                    Some(Binding::Value(value)) => Ok(*value),
                    Some(_) => {
                        Err(GameStateError::UnsupportedValue("binding does not hold a value"))
                    }
                    None => Err(GameStateError::UnsupportedValue("unknown binding")),
                }
            }
            ValueExpr::ActualOutcome { effect, metric } => {
                let context = scope.resolution_ctx()?;
                let outcome = context.outcome(*effect).ok_or(GameStateError::UnsupportedValue(
                    "no recorded outcome for the referenced effect step",
                ))?;
                Ok(outcome.metric(*metric))
            }
            ValueExpr::Sum { projection, group } => {
                let contributions = self.group_contributions(*projection, group, scope)?;
                contributions.into_iter().try_fold(0i64, |total, value| {
                    total.checked_add(value).ok_or(GameStateError::IntegerOverflow)
                })
            }
            ValueExpr::CountDistinct { projection, group } => {
                let contributions = self.group_contributions(*projection, group, scope)?;
                let distinct: BTreeSet<i64> = contributions.into_iter().collect();
                Ok(i64::try_from(distinct.len()).map_err(|_| GameStateError::IntegerOverflow)?)
            }
        }
    }

    /// The one contribution per member a group aggregation reads.
    ///
    /// A card group contributes each card's projection. A per-player group
    /// contributes per player: the projection over that player's affected
    /// cards, or the player's bound scalar when they affected no cards — a
    /// player affected by zero contributes zero, not an absence.
    fn group_contributions(
        &self,
        projection: Projection,
        group: &crate::expression::values::GroupRef,
        scope: &EvalScope<'_>,
    ) -> Result<Vec<i64>, GameStateError> {
        let context = scope.resolution_ctx()?;
        let crate::expression::values::GroupRef::Binding(name) = group else {
            return Err(GameStateError::UnsupportedValue(
                "player-set groups have no card projection",
            ));
        };
        let Some(binding) = context.binding(name) else {
            return Err(GameStateError::UnsupportedValue("unknown binding"));
        };
        match binding {
            Binding::Cards(cards) => {
                cards.iter().map(|&card| self.project_card(card, projection)).collect()
            }
            Binding::PerPlayer(parts) => {
                let mut contributions = Vec::new();
                for part in parts.values() {
                    if part.cards.is_empty() {
                        contributions.push(part.value);
                    } else {
                        for &card in &part.cards {
                            contributions.push(self.project_card(card, projection)?);
                        }
                    }
                }
                Ok(contributions)
            }
            Binding::Value(_) | Binding::Players(_) => {
                Err(GameStateError::UnsupportedValue("binding does not hold a group of objects"))
            }
        }
    }

    /// Projects a characteristic or printed cost from a bound card.
    ///
    /// Cost is printed data and reads from the definition; characteristics
    /// are current values and require the card to be in play.
    fn project_card(
        &self,
        card: CardInstanceId,
        projection: Projection,
    ) -> Result<i64, GameStateError> {
        let instance = self.instances.get(&card).ok_or(GameStateError::UnknownCard(card))?;
        match projection {
            Projection::Cost => {
                let definition =
                    self.definitions.get(&instance.definition_id).ok_or_else(|| {
                        GameStateError::UnknownDefinition(instance.definition_id.clone())
                    })?;
                Ok(i64::from(definition.cost))
            }
            Projection::Strength | Projection::Willpower | Projection::Lore => {
                let characteristic = match projection {
                    Projection::Strength => Characteristic::Strength,
                    Projection::Willpower => Characteristic::Willpower,
                    Projection::Lore => Characteristic::Lore,
                    Projection::Cost => unreachable!("handled above"),
                };
                let object =
                    self.object_for_instance(card).ok_or(GameStateError::UnsupportedValue(
                        "stat projection requires the bound card to be in play",
                    ))?;
                self.raw_characteristic_with(object, characteristic, &[])
            }
        }
    }

    /// Evaluates a condition expression for `target` without a resolution
    /// context.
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
        target: Option<ObjectInstanceId>,
        controller: PlayerId,
    ) -> Result<bool, GameStateError> {
        self.evaluate_condition_with(condition, &EvalScope::state_only(source, target, controller))
    }

    pub(crate) fn evaluate_condition_with(
        &self,
        condition: &ConditionExpr,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        match condition {
            ConditionExpr::All(conditions) => {
                for condition in conditions {
                    if !self.evaluate_condition_with(condition, scope)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            ConditionExpr::Any(conditions) => {
                for condition in conditions {
                    if self.evaluate_condition_with(condition, scope)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            ConditionExpr::Not(condition) => {
                let result = self.evaluate_condition_with(condition, scope)?;
                Ok(!result)
            }
            ConditionExpr::Predicate(predicate) => self.evaluate_predicate(predicate, scope),
        }
    }

    fn evaluate_predicate(
        &self,
        predicate: &Predicate,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        match predicate {
            Predicate::ValueComparison { left, op, right } => {
                let l = self.evaluate_value_with(left, scope)?;
                let r = self.evaluate_value_with(right, scope)?;
                Ok(op.holds(l, r))
            }
            Predicate::CardExists(query) => Ok(self.count_query(query, scope)? > 0),
            Predicate::EventMatches(query) => self.event_matches(query, scope.controller),
        }
    }

    fn count_source(
        &self,
        source: &CountSource,
        scope: &EvalScope<'_>,
    ) -> Result<i64, GameStateError> {
        match source {
            CountSource::Query(query) => self.count_query(query, scope),
            CountSource::Group(group) => {
                let context = scope.resolution_ctx()?;
                let crate::expression::values::GroupRef::Binding(name) = group.as_ref() else {
                    return Err(GameStateError::UnsupportedValue(
                        "player-set groups have no countable objects",
                    ));
                };
                match context.binding(name) {
                    Some(Binding::Cards(cards)) => {
                        Ok(i64::try_from(cards.len())
                            .map_err(|_| GameStateError::IntegerOverflow)?)
                    }
                    // A per-player group's size is its participating players.
                    Some(Binding::PerPlayer(parts)) => {
                        Ok(i64::try_from(parts.len())
                            .map_err(|_| GameStateError::IntegerOverflow)?)
                    }
                    Some(Binding::Value(_) | Binding::Players(_)) => {
                        Err(GameStateError::UnsupportedValue(
                            "binding does not hold a group of objects",
                        ))
                    }
                    None => Err(GameStateError::UnsupportedValue("unknown binding")),
                }
            }
        }
    }

    fn count_query(&self, query: &CardQuery, scope: &EvalScope<'_>) -> Result<i64, GameStateError> {
        let cards = self.matching_cards(query, scope)?;
        i64::try_from(cards.len()).map_err(|_| GameStateError::IntegerOverflow)
    }

    /// The cards matching `query`, in a deterministic order: in-play objects
    /// by object identifier, other zones by card instance identifier.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a filter cannot be evaluated.
    pub fn matching_cards(
        &self,
        query: &CardQuery,
        scope: &EvalScope<'_>,
    ) -> Result<Vec<CardInstanceId>, GameStateError> {
        if let Some(group) = &query.filter_group {
            if query.stack_position.is_some() {
                return Err(GameStateError::UnsupportedValue(
                    "stack positions do not apply to a bound group filter",
                ));
            }
            let context = scope.resolution_ctx()?;
            let Some(Binding::Cards(cards)) = context.binding(group) else {
                return Err(GameStateError::UnsupportedValue(
                    "filter_group requires a bound card group",
                ));
            };
            let mut matched = Vec::new();
            for &card in cards {
                // Members in play resolve their object so state and stat
                // filters apply; members outside play genuinely have no
                // object, and those filters keep failing loudly for them.
                let object = self.object_for_instance(card);
                if self.card_matches_query(card, object, query, scope)? {
                    matched.push(card);
                }
            }
            return Ok(matched);
        }
        let controller = scope.controller;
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
        let mut matched = Vec::new();
        match query.zone {
            Zone::Play => {
                // Only the top card of an in-play object counts; facedown objects
                // and cards underneath a stack are not in play. Ownership in the
                // shared play zone means control. An `Underneath` filter reads the
                // cards in the Play zone that are under a stack's top card.
                let underneath = matches!(
                    query.stack_position,
                    Some(crate::expression::values::StackPosition::Underneath)
                );
                for object in self.objects.values() {
                    if !owners.contains(&object.controller) {
                        continue;
                    }
                    // A facedown object is not in play at all, so neither its
                    // top nor its underneath cards answer a play-zone query.
                    if !object.is_in_play() {
                        continue;
                    }
                    if underneath {
                        for entry in object.stack.underneath() {
                            if self.card_matches_query(
                                entry.instance_id,
                                Some(object.id),
                                query,
                                scope,
                            )? {
                                matched.push(entry.instance_id);
                            }
                        }
                    } else if let Some(top) = object.stack.top() {
                        if self.card_matches_query(
                            top.instance_id,
                            Some(object.id),
                            query,
                            scope,
                        )? {
                            matched.push(top.instance_id);
                        }
                    }
                }
            }
            Zone::Bag => Err(GameStateError::UnsupportedValue(
                "cards never occupy the bag zone; the bag holds resolving effects",
            ))?,
            _ => {
                if query.stack_position.is_some() {
                    return Err(GameStateError::UnsupportedValue(
                        "stack positions only exist in the play zone",
                    ));
                }
                for owner in owners {
                    for (&card, instance) in &self.instances {
                        if instance.location != Some(ZoneLocation { zone: query.zone, owner }) {
                            continue;
                        }
                        if self.card_matches_query(card, None, query, scope)? {
                            matched.push(card);
                        }
                    }
                }
            }
        }
        Ok(matched)
    }

    /// Whether one candidate card satisfies every filter in the query.
    ///
    /// `object` is set when the card is in play; state and stat filters
    /// require it because they read object state.
    fn card_matches_query(
        &self,
        instance_id: CardInstanceId,
        object: Option<ObjectInstanceId>,
        query: &CardQuery,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        let instance =
            self.instances.get(&instance_id).ok_or(GameStateError::UnknownCard(instance_id))?;
        let definition = self
            .definitions
            .get(&instance.definition_id)
            .ok_or_else(|| GameStateError::UnknownDefinition(instance.definition_id.clone()))?;

        if !self.kind_matches(&instance.definition_id, query.card_type) {
            return Ok(false);
        }

        if let Some(required) = &query.classifications {
            let has_all = required
                .iter()
                .all(|wanted| definition.classifications.iter().any(|have| have == wanted));
            if !has_all {
                return Ok(false);
            }
        }

        if let Some(filter) = &query.name {
            let matched = match &filter.mode {
                crate::expression::values::NameMatchMode::PrintedName => {
                    definition.name.matches_printed_name(&filter.name)
                }
                crate::expression::values::NameMatchMode::AnyName => {
                    definition.name.matches_any_name(&filter.name)
                }
                crate::expression::values::NameMatchMode::AnyNameOf(reference) => {
                    let referenced = self.reference_cards(reference, scope)?;
                    let mut shares = false;
                    for &card in &referenced {
                        let referenced_instance =
                            self.instances.get(&card).ok_or(GameStateError::UnknownCard(card))?;
                        let referenced_definition = self
                            .definitions
                            .get(&referenced_instance.definition_id)
                            .ok_or_else(|| {
                                GameStateError::UnknownDefinition(
                                    referenced_instance.definition_id.clone(),
                                )
                            })?;
                        shares =
                            shares || definition.name.shares_any_name(&referenced_definition.name);
                    }
                    shares
                }
            };
            if !matched {
                return Ok(false);
            }
        }

        if let Some(inks) = &query.inks {
            let has_all = inks.as_slice().iter().all(|ink| definition.inks.contains(*ink));
            if !has_all {
                return Ok(false);
            }
        }

        if let Some(group_filter) = &query.group {
            let context = scope.resolution_ctx()?;
            let Some(Binding::Cards(cards)) = context.binding(&group_filter.group) else {
                return Err(GameStateError::UnsupportedValue(
                    "group membership requires a bound card group",
                ));
            };
            if cards.contains(&instance_id) != group_filter.require_member {
                return Ok(false);
            }
        }

        if let Some(reference) = &query.exclude {
            if self.reference_cards(reference, scope)?.contains(&instance_id) {
                return Ok(false);
            }
        }

        if query.state.is_some() || query.stat.is_some() {
            let object_id = object.ok_or(GameStateError::UnsupportedValue(
                "state and stat filters require cards in play",
            ))?;
            let game_object =
                self.objects.get(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
            if let Some(state) = &query.state {
                let holds = match state {
                    crate::expression::values::StateFilter::Ready => game_object.ready,
                    crate::expression::values::StateFilter::Exerted => !game_object.ready,
                    crate::expression::values::StateFilter::Damaged => game_object.damage > 0,
                    crate::expression::values::StateFilter::Undamaged => game_object.damage == 0,
                };
                if !holds {
                    return Ok(false);
                }
            }
            if let Some(stat) = &query.stat {
                let actual =
                    self.raw_characteristic_with(object_id, stat.characteristic, scope.excluded)?;
                let compared = self.evaluate_value_with(&stat.value, scope)?;
                if !stat.op.holds(actual, compared) {
                    return Ok(false);
                }
            }
        }

        Ok(true)
    }

    /// The card instances a reference resolves to, for exclusions and
    /// reference-derived name matching.
    fn reference_cards(
        &self,
        reference: &ReferenceExpr,
        scope: &EvalScope<'_>,
    ) -> Result<BTreeSet<CardInstanceId>, GameStateError> {
        match reference {
            ReferenceExpr::Source | ReferenceExpr::ThisCard => {
                let object = Self::resolve_reference(reference, scope)?;
                let game_object =
                    self.objects.get(&object).ok_or(GameStateError::UnknownObject(object))?;
                Ok(game_object.top_instance().into_iter().collect())
            }
            ReferenceExpr::Binding(name) => {
                let context = scope.resolution_ctx()?;
                match context.binding(name) {
                    Some(Binding::Cards(cards)) => Ok(cards.clone()),
                    _ => Err(GameStateError::UnsupportedValue(
                        "reference must resolve to a bound card group",
                    )),
                }
            }
            _ => {
                Err(GameStateError::UnsupportedValue("reference not supported by the state engine"))
            }
        }
    }

    pub(crate) fn kind_matches(
        &self,
        definition_id: &CardDefinitionId,
        filter: KindFilter,
    ) -> bool {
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
        scope: &EvalScope<'_>,
    ) -> Result<ObjectInstanceId, GameStateError> {
        match reference {
            ReferenceExpr::Source => scope
                .source
                .ok_or(GameStateError::UnsupportedValue("source reference with no source object")),
            ReferenceExpr::ThisCard => scope.target.ok_or(GameStateError::UnsupportedValue(
                "this-card reference without an in-play target",
            )),
            _ => {
                Err(GameStateError::UnsupportedValue("reference not supported by the state engine"))
            }
        }
    }

    pub(crate) fn is_modifier_active(&self, modifier: &Modifier) -> Result<bool, GameStateError> {
        match &modifier.duration {
            // Active through the whole turn, including end-of-turn triggers;
            // removal happens at the turn boundary per CR 3.4.
            Duration::ThisTurn => Ok(modifier.generation_turn == self.turn.number),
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
            Duration::While(condition) => {
                let source_object = modifier
                    .source
                    .and_then(|s| self.generated_effects.get(&s))
                    .and_then(|e| e.source);
                let controller = modifier
                    .source
                    .and_then(|s| self.generated_effects.get(&s))
                    .map_or(self.players.active(), |e| e.controller);
                let excluded = [modifier.id];
                let scope = EvalScope::state_only(source_object, Some(modifier.target), controller)
                    .with_excluded(&excluded);
                self.evaluate_condition_with(condition, &scope)
            }
            Duration::UntilStartOfNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                let next = self.next_turn_of(target, modifier.generation_turn)?;
                // The effect ends during the Start-of-Turn Phase of the
                // referenced player's next turn (CR 3.2.1.3); at phase
                // granularity it stays active through that phase.
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                Ok(self.turn.number == self.next_turn_of(target, modifier.generation_turn)?)
            }
            Duration::UntilEvent(query) => {
                // Only events strictly after the modifier's creation can end
                // it; the generating event itself happened before creation.
                let watermark = match modifier.generation_event {
                    Some(event_id) => {
                        self.event_log.iter().find(|event| event.id == event_id).map_or(
                            (modifier.generation_turn, modifier.generation_sequence),
                            |event| (event.turn_number, event.sequence),
                        )
                    }
                    None => (modifier.generation_turn, modifier.generation_sequence),
                };
                Ok(!self.event_occurs_after(query, modifier.controller, watermark)?)
            }
            // `add_modifier` refuses to create UntilConsumed modifiers, so
            // reaching one here is a broken internal invariant.
            Duration::UntilConsumed => Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for modifiers",
            )),
        }
    }

    /// Whether a modifier's duration has ended, which differs from whether
    /// it currently applies: a `DuringNextTurn` modifier applies nothing
    /// between its creation and its target turn without having expired.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_modifier_expired(&self, modifier: &Modifier) -> Result<bool, GameStateError> {
        match &modifier.duration {
            Duration::ThisTurn => Ok(modifier.generation_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                Ok(self.turn.number > self.next_turn_of(target, modifier.generation_turn)?)
            }
            // For these durations "not applying" and "ended" coincide.
            Duration::IndefiniteWhileSourceInPlay
            | Duration::While(_)
            | Duration::UntilStartOfNextTurn(_)
            | Duration::UntilEvent(_) => Ok(!self.is_modifier_active(modifier)?),
            Duration::UntilConsumed => Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for modifiers",
            )),
        }
    }

    /// Whether a keyword grant currently applies. Mirrors
    /// [`Self::is_modifier_active`]; grants store their source and controller
    /// directly instead of resolving them through a generated effect.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_keyword_grant_active(
        &self,
        grant: &KeywordGrant,
    ) -> Result<bool, GameStateError> {
        match &grant.duration {
            // Active through the whole turn, including end-of-turn triggers;
            // removal happens at the turn boundary per CR 3.4.
            Duration::ThisTurn => Ok(grant.created_turn == self.turn.number),
            Duration::IndefiniteWhileSourceInPlay => Ok(match grant.source {
                Some(source) => self.objects.contains_key(&source),
                None => true,
            }),
            Duration::While(condition) => {
                let scope =
                    EvalScope::state_only(grant.source, Some(grant.target), grant.controller);
                self.evaluate_condition_with(condition, &scope)
            }
            Duration::UntilStartOfNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, grant.controller)?;
                let next = self.next_turn_of(target, grant.created_turn)?;
                // The grant ends during the Start-of-Turn Phase of the
                // referenced player's next turn (CR 3.2.1.3); at phase
                // granularity it stays active through that phase.
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, grant.controller)?;
                Ok(self.turn.number == self.next_turn_of(target, grant.created_turn)?)
            }
            Duration::UntilEvent(query) => {
                // Only events strictly after the grant's creation can end
                // it; the generating event itself happened before creation.
                let watermark = match grant.generation_event {
                    Some(event_id) => self
                        .event_log
                        .iter()
                        .find(|event| event.id == event_id)
                        .map_or((grant.created_turn, grant.created_sequence), |event| {
                            (event.turn_number, event.sequence)
                        }),
                    None => (grant.created_turn, grant.created_sequence),
                };
                Ok(!self.event_occurs_after(query, grant.controller, watermark)?)
            }
            // `grant_keyword` refuses to create UntilConsumed grants, so
            // reaching one here is a broken internal invariant.
            Duration::UntilConsumed => Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for keyword grants",
            )),
        }
    }

    /// Whether a keyword grant's duration has ended, which differs from
    /// whether it currently applies: a `DuringNextTurn` grant applies
    /// nothing between its creation and its target turn without having
    /// ended.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_keyword_grant_expired(
        &self,
        grant: &KeywordGrant,
    ) -> Result<bool, GameStateError> {
        match &grant.duration {
            Duration::ThisTurn => Ok(grant.created_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, grant.controller)?;
                Ok(self.turn.number > self.next_turn_of(target, grant.created_turn)?)
            }
            // For these durations "not applying" and "ended" coincide.
            Duration::IndefiniteWhileSourceInPlay
            | Duration::While(_)
            | Duration::UntilStartOfNextTurn(_)
            | Duration::UntilEvent(_) => Ok(!self.is_keyword_grant_active(grant)?),
            Duration::UntilConsumed => Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for keyword grants",
            )),
        }
    }

    /// The keyword grants on `object` whose durations are still active.
    /// Configured keywords on the card definition are not included.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a grant duration cannot be evaluated.
    pub fn active_keyword_grants(
        &self,
        object: ObjectInstanceId,
    ) -> Result<Vec<&KeywordGrant>, GameStateError> {
        let mut grants = Vec::new();
        for grant in self.keyword_grants.values() {
            if grant.target == object && self.is_keyword_grant_active(grant)? {
                grants.push(grant);
            }
        }
        Ok(grants)
    }

    /// Whether `object` currently has a keyword of `kind`, from its top
    /// card's configured keywords or from an active grant. Duplicate grants
    /// do not stack (CR 8.1.2), so one active grant is indistinguishable
    /// from several.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a grant duration cannot be evaluated.
    pub fn has_keyword(
        &self,
        object: ObjectInstanceId,
        kind: KeywordKind,
    ) -> Result<bool, GameStateError> {
        if self
            .definition_of_object(object)
            .is_some_and(|definition| definition.keywords.iter().any(|k| k.kind() == kind))
        {
            return Ok(true);
        }
        for grant in self.keyword_grants.values() {
            if grant.target == object
                && grant.keyword.kind() == kind
                && self.is_keyword_grant_active(grant)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The total Challenger bonus for `object`: every active instance
    /// contributes its own parameter (CR 8.1.2 valued keywords stack).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a grant duration cannot be evaluated.
    pub fn challenger_bonus(&self, object: ObjectInstanceId) -> Result<i32, GameStateError> {
        let mut total: i32 = 0;
        if let Some(definition) = self.definition_of_object(object) {
            for keyword in &definition.keywords {
                if let Keyword::Challenger(amount) = keyword {
                    total = total.saturating_add(*amount);
                }
            }
        }
        for grant in self.keyword_grants.values() {
            if grant.target != object || !self.is_keyword_grant_active(grant)? {
                continue;
            }
            if let Keyword::Challenger(amount) = &grant.keyword {
                total = total.saturating_add(*amount);
            }
        }
        Ok(total)
    }

    fn count_events(
        &self,
        query: &EventQuery,
        controller: PlayerId,
    ) -> Result<i64, GameStateError> {
        let mut count: i64 = 0;
        for event in &self.event_log {
            if self.event_satisfies(event, query, controller)? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Whether one recorded event satisfies `query` from `controller`'s
    /// perspective.
    pub(crate) fn event_satisfies(
        &self,
        event: &super::events::EventRecord,
        query: &EventQuery,
        controller: PlayerId,
    ) -> Result<bool, GameStateError> {
        match query {
            EventQuery::CountEvents { kind, owner, this_turn } => {
                if event.kind != *kind {
                    return Ok(false);
                }
                if *this_turn && event.turn_number != self.turn.number {
                    return Ok(false);
                }
                match owner {
                    PlayerRef::You => Ok(event.controller == controller),
                    PlayerRef::Opponent => {
                        Ok(self.players.opponents_of(controller)?.contains(&event.controller))
                    }
                    PlayerRef::Any => Ok(true),
                    PlayerRef::Iterated => Err(GameStateError::UnsupportedValue(
                        "player reference not supported in event query",
                    )),
                }
            }
            EventQuery::DidControllerPlayKindThisTurn { kind } => {
                if event.kind != EventKind::PlayedCard
                    || event.turn_number != self.turn.number
                    || event.controller != controller
                {
                    return Ok(false);
                }
                Ok(event.affected_cards.iter().any(|card_id| {
                    self.instances
                        .get(card_id)
                        .is_some_and(|instance| self.kind_matches(&instance.definition_id, *kind))
                }))
            }
            EventQuery::WasPaymentUsed { payment, purpose } => {
                let Some(provenance) = &event.payment else { return Ok(false) };
                if provenance.purpose != *purpose {
                    return Ok(false);
                }
                Ok(match payment {
                    PaymentKind::Ink => provenance.used_ink_cards,
                    PaymentKind::InkDrop => provenance.used_ink_drop_counters,
                })
            }
        }
    }

    fn event_matches(
        &self,
        query: &EventQuery,
        controller: PlayerId,
    ) -> Result<bool, GameStateError> {
        self.count_events(query, controller).map(|count| count > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::values::BindingId;
    use crate::expression::values::{EffectStepId, GroupRef};
    use crate::schema::{CardKind, CardName, Ink, InkSet};
    use crate::state::context::{EffectOutcome, PerPlayerPart, UsageKey};
    use crate::state::player::Player;
    use crate::state::zone::Visibility;

    fn character_definition(id: &str, cost: u8, strength: i32) -> crate::schema::CardDefinition {
        crate::schema::CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn state_with_two_characters() -> (GameState, CardInstanceId, CardInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let cheap = character_definition("test-cheap", 2, 3);
        let dear = character_definition("test-dear", 5, 4);
        state.add_definition(cheap.clone());
        state.add_definition(dear.clone());

        let cheap_card = state.create_instance(cheap.id, PlayerId::new(1)).expect("create");
        let dear_card = state.create_instance(dear.id, PlayerId::new(1)).expect("create");
        for card in [cheap_card, dear_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }
        (state, cheap_card, dear_card)
    }

    #[test]
    fn bound_value_reads_the_resolution_context() {
        let (state, _, _) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_value(BindingId::new("lore_lost").expect("valid"), 3);

        let expr = ValueExpr::BoundValue(BindingId::new("lore_lost").expect("valid"));
        let value = state
            .evaluate_value_in_context(&expr, None, None, PlayerId::new(1), &context)
            .expect("evaluate");
        assert_eq!(value, 3);
    }

    #[test]
    fn bound_value_without_a_context_fails_loudly() {
        let (state, _, _) = state_with_two_characters();
        let expr = ValueExpr::BoundValue(BindingId::new("lore_lost").expect("valid"));

        let result = state.evaluate_value(&expr, None, None, PlayerId::new(1));
        assert!(matches!(result, Err(GameStateError::UnsupportedValue(_))));
    }

    #[test]
    fn actual_outcome_reads_the_step_ledger() {
        let (state, _, _) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        let step = EffectStepId::new(0);
        context.record_outcome(
            step,
            EffectOutcome { amount_removed: 2, amount_gained: 1, ..EffectOutcome::default() },
        );

        let removed = ValueExpr::ActualOutcome {
            effect: step,
            metric: crate::expression::values::OutcomeMetric::AmountRemoved,
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&removed, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            2
        );

        let selected = ValueExpr::ActualOutcome {
            effect: EffectStepId::new(1),
            metric: crate::expression::values::OutcomeMetric::ObjectsSelected,
        };
        assert!(state
            .evaluate_value_in_context(&selected, None, None, PlayerId::new(1), &context)
            .is_err());
    }

    #[test]
    fn sum_aggregates_per_player_values_respecting_zero_floor() {
        let (state, _, _) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        let name = BindingId::new("lore_lost").expect("valid");
        context.start_per_player_group(name.clone());

        // Ursula scenario: an opponent at 0 lore loses 0; the other loses 1.
        context
            .record_per_player_part(&name, PlayerId::new(1), PerPlayerPart::new())
            .then_some(())
            .expect("group");
        let mut lost_one = PerPlayerPart::new();
        lost_one.value = 1;
        context
            .record_per_player_part(&name, PlayerId::new(2), lost_one)
            .then_some(())
            .expect("group");

        let draw_count = ValueExpr::Sum {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(name)),
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&draw_count, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            1
        );
    }

    #[test]
    fn sum_projects_bound_card_groups() {
        let (state, cheap, dear) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [cheap, dear]);

        let total_cost = ValueExpr::Sum {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(BindingId::new("chosen").expect("valid"))),
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&total_cost, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            7
        );
    }

    #[test]
    fn count_distinct_counts_unique_projected_values() {
        let (state, cheap, dear) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [cheap, dear]);

        let distinct_costs = ValueExpr::CountDistinct {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(BindingId::new("chosen").expect("valid"))),
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&distinct_costs, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            2
        );
    }

    #[test]
    fn group_count_reads_card_and_player_group_sizes() {
        let (state, cheap, dear) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [cheap, dear]);

        let count = ValueExpr::Count(Box::new(CountSource::Group(Box::new(GroupRef::Binding(
            BindingId::new("chosen").expect("valid"),
        )))));
        assert_eq!(
            state
                .evaluate_value_in_context(&count, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            2
        );

        let name = BindingId::new("per_player").expect("valid");
        context.start_per_player_group(name.clone());
        context
            .record_per_player_part(&name, PlayerId::new(1), PerPlayerPart::new())
            .then_some(())
            .expect("group");
        let player_count =
            ValueExpr::Count(Box::new(CountSource::Group(Box::new(GroupRef::Binding(name)))));
        assert_eq!(
            state
                .evaluate_value_in_context(&player_count, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            1
        );
    }

    #[test]
    fn once_per_turn_usage_receipts_survive_until_the_turn_advances() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        // An ability key: receipts are lifecycle-bound, and effect receipts
        // are swept with their generated effect, so the turn-tracking
        // mechanics are exercised through the ability keying.
        let key = UsageKey::Ability(crate::state::id::AbilityInstanceId::new(1));

        assert!(!state.usage_used_this_turn(key));
        state.mark_usage_used(key);
        assert!(state.usage_used_this_turn(key));
        assert_eq!(state.usage_turn(key), Some(state.turn.number));

        state.advance_turn().expect("advance");
        assert!(!state.usage_used_this_turn(key));
        assert_eq!(state.usage_turn(key), Some(1));
    }
}

#[cfg(test)]
mod query_tests {
    use super::*;
    use crate::expression::values::{
        BindingId, ComparisonOp, GroupFilter, NameFilter, NameMatchMode, StackPosition, StatFilter,
        StateFilter,
    };
    use crate::schema::{CardDefinition, CardName, Classification, Ink, InkSet};
    use crate::state::player::Player;
    use crate::state::zone::Visibility;

    fn definition(
        id: &str,
        cost: u8,
        strength: i32,
        names: &[&str],
        classifications: Vec<&str>,
    ) -> CardDefinition {
        let (name, also_named) = names.split_first().expect("at least one name");
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName {
                name: (*name).to_owned(),
                also_named: also_named.iter().map(|value| (*value).to_owned()).collect(),
            },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: classifications
                .into_iter()
                .map(|value| Classification::from_unchecked(value.to_owned()))
                .collect(),
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn play_query(filters: impl FnOnce(&mut CardQuery)) -> ValueExpr {
        let mut query = CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: KindFilter::Character,
            classifications: None,
            name: None,
            inks: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
        };
        filters(&mut query);
        ValueExpr::Count(Box::new(CountSource::Query(Box::new(query))))
    }

    fn count_in_context(state: &GameState, expr: &ValueExpr, context: &ResolutionContext) -> i64 {
        state
            .evaluate_value_in_context(expr, None, None, PlayerId::new(1), context)
            .expect("evaluate query")
    }

    fn empty_context() -> ResolutionContext {
        ResolutionContext::new()
    }

    #[test]
    fn name_filters_match_printed_and_any_name_modes() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let sulley = definition("test-sulley", 5, 3, &["Sulley", "Boo"], vec![]);
        let beast = definition("test-beast", 3, 2, &["Beast"], vec![]);
        state.add_definition(sulley.clone());
        state.add_definition(beast.clone());
        for def in [&sulley, &beast] {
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
        }

        let printed = |name: &str| {
            play_query(|q| {
                q.name =
                    Some(NameFilter { name: name.to_owned(), mode: NameMatchMode::PrintedName });
            })
        };
        let any = |name: &str| {
            play_query(|q| {
                q.name = Some(NameFilter { name: name.to_owned(), mode: NameMatchMode::AnyName });
            })
        };

        let context = empty_context();
        assert_eq!(count_in_context(&state, &printed("Sulley"), &context), 1);
        assert_eq!(count_in_context(&state, &printed("Boo"), &context), 0);
        assert_eq!(count_in_context(&state, &any("Boo"), &context), 1);
        assert_eq!(count_in_context(&state, &any("Nobody"), &context), 0);
    }

    #[test]
    fn any_name_of_matches_bound_reference_names() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let sulley = definition("test-sulley", 5, 3, &["Sulley", "Boo"], vec![]);
        let beast = definition("test-beast", 3, 2, &["Beast"], vec![]);
        state.add_definition(sulley.clone());
        state.add_definition(beast.clone());

        let reference = state.create_instance(sulley.id.clone(), PlayerId::new(1)).expect("ref");
        let beast_card = state.create_instance(beast.id.clone(), PlayerId::new(1)).expect("beast");
        state
            .place_card(
                reference,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play ref");
        state
            .place_card(
                beast_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play beast");

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("ref").expect("valid"), [reference]);

        let query = play_query(|q| {
            q.name = Some(NameFilter {
                name: String::new(),
                mode: NameMatchMode::AnyNameOf(Box::new(ReferenceExpr::Binding(
                    BindingId::new("ref").expect("valid"),
                ))),
            });
        });
        // The reference card itself and no other: Beast shares no name.
        assert_eq!(count_in_context(&state, &query, &context), 1);
    }

    #[test]
    fn classification_filters_require_every_listed_classification() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let hero = definition("test-hero", 3, 2, &["Hero"], vec!["Hero", "Storyborn"]);
        let villain = definition("test-villain", 3, 2, &["Villain"], vec!["Villain"]);
        state.add_definition(hero.clone());
        state.add_definition(villain.clone());
        for def in [&hero, &villain] {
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
        }

        let hero_only = play_query(|q| {
            q.classifications = Some(vec![Classification::from_unchecked("Hero".to_owned())]);
        });
        let hero_and_villain = play_query(|q| {
            q.classifications = Some(vec![
                Classification::from_unchecked("Hero".to_owned()),
                Classification::from_unchecked("Villain".to_owned()),
            ]);
        });
        let context = empty_context();
        assert_eq!(count_in_context(&state, &hero_only, &context), 1);
        assert_eq!(count_in_context(&state, &hero_and_villain, &context), 0);
    }

    #[test]
    fn state_and_stat_filters_read_object_state() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let weak = definition("test-weak", 2, 2, &["Weak"], vec![]);
        let strong = definition("test-strong", 4, 5, &["Strong"], vec![]);
        state.add_definition(weak.clone());
        state.add_definition(strong.clone());
        let weak_card = state.create_instance(weak.id, PlayerId::new(1)).expect("create");
        let strong_card = state.create_instance(strong.id, PlayerId::new(1)).expect("create");
        for card in [weak_card, strong_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let weak_object = state.object_for_instance(weak_card).expect("object");
        let strong_object = state.object_for_instance(strong_card).expect("object");
        state.objects.get_mut(&weak_object).expect("object").ready = false;
        state.objects.get_mut(&strong_object).expect("object").damage = 3;

        let context = empty_context();
        let exerted = play_query(|q| q.state = Some(StateFilter::Exerted));
        let ready = play_query(|q| q.state = Some(StateFilter::Ready));
        let damaged = play_query(|q| q.state = Some(StateFilter::Damaged));
        let undamaged = play_query(|q| q.state = Some(StateFilter::Undamaged));
        let strong_ones = play_query(|q| {
            q.stat = Some(StatFilter {
                characteristic: Characteristic::Strength,
                op: ComparisonOp::GreaterOrEqual,
                value: Box::new(ValueExpr::Fixed(4)),
            });
        });

        assert_eq!(count_in_context(&state, &exerted, &context), 1);
        assert_eq!(count_in_context(&state, &ready, &context), 1);
        assert_eq!(count_in_context(&state, &damaged, &context), 1);
        assert_eq!(count_in_context(&state, &undamaged, &context), 1);
        assert_eq!(count_in_context(&state, &strong_ones, &context), 1);
    }

    #[test]
    fn group_and_exclude_filters_narrow_bound_and_referenced_objects() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let a = definition("test-a", 1, 2, &["A"], vec![]);
        let b = definition("test-b", 2, 3, &["B"], vec![]);
        state.add_definition(a.clone());
        state.add_definition(b.clone());
        let a_card = state.create_instance(a.id, PlayerId::new(1)).expect("create a");
        let b_card = state.create_instance(b.id, PlayerId::new(1)).expect("create b");
        for card in [a_card, b_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }
        let a_object = state.object_for_instance(a_card).expect("object");

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [a_card]);

        let members = play_query(|q| {
            q.group = Some(GroupFilter {
                group: BindingId::new("chosen").expect("valid"),
                require_member: true,
            });
        });
        let non_members = play_query(|q| {
            q.group = Some(GroupFilter {
                group: BindingId::new("chosen").expect("valid"),
                require_member: false,
            });
        });
        assert_eq!(count_in_context(&state, &members, &context), 1);
        assert_eq!(count_in_context(&state, &non_members, &context), 1);

        // "another character": the source object's card is excluded.
        let others = play_query(|q| q.exclude = Some(Box::new(ReferenceExpr::Source)));
        let count = state
            .evaluate_value_in_context(&others, Some(a_object), None, PlayerId::new(1), &context)
            .expect("evaluate");
        assert_eq!(count, 1);
    }

    #[test]
    fn stack_position_filters_split_top_and_underneath() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let bottom_def = definition("test-bottom", 1, 2, &["Bottom"], vec![]);
        let top_def = definition("test-top", 2, 3, &["Top"], vec![]);
        state.add_definition(bottom_def.clone());
        state.add_definition(top_def.clone());

        let bottom = state.create_instance(bottom_def.id, PlayerId::new(1)).expect("create");
        let top = state.create_instance(top_def.id, PlayerId::new(1)).expect("create");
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

        let context = empty_context();
        let on_top = play_query(|q| q.stack_position = Some(StackPosition::Top));
        let underneath = play_query(|q| q.stack_position = Some(StackPosition::Underneath));
        assert_eq!(count_in_context(&state, &on_top, &context), 1);
        assert_eq!(count_in_context(&state, &underneath, &context), 1);

        // Without a position filter only the top card counts as in play.
        assert_eq!(count_in_context(&state, &play_query(|_| ()), &context), 1);
    }

    #[test]
    fn a_facedown_objects_underneath_cards_are_not_in_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let bottom_def = definition("test-bottom", 1, 2, &["Bottom"], vec![]);
        let top_def = definition("test-top", 2, 3, &["Top"], vec![]);
        state.add_definition(bottom_def.clone());
        state.add_definition(top_def.clone());

        let bottom = state.create_instance(bottom_def.id, PlayerId::new(1)).expect("create");
        let top = state.create_instance(top_def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play bottom facedown");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");
        let object = state.object_for_instance(bottom).expect("object");
        state
            .shift_card_onto_object(object, top, Visibility::FaceDown, PlayerId::new(1))
            .expect("shift facedown");
        assert!(!state.objects.get(&object).expect("object").is_in_play());

        let context = empty_context();
        let underneath = play_query(|q| q.stack_position = Some(StackPosition::Underneath));
        assert_eq!(
            count_in_context(&state, &underneath, &context),
            0,
            "a facedown object is not in play, so neither is anything underneath it",
        );
    }

    #[test]
    fn inks_filters_require_every_listed_ink() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let mut amber = definition("test-amber", 1, 2, &["Amber One"], vec![]);
        let mut ruby = definition("test-ruby", 1, 2, &["Ruby One"], vec![]);
        ruby.inks = InkSet::from_vec(vec![Ink::Ruby]).expect("valid inks");
        let mut dual = definition("test-dual", 1, 2, &["Dual One"], vec![]);
        dual.inks = InkSet::from_vec(vec![Ink::Amber, Ink::Ruby]).expect("valid inks");
        amber.inks = InkSet::from_vec(vec![Ink::Amber]).expect("valid inks");
        for def in [amber, ruby, dual] {
            state.add_definition(def.clone());
            let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let context = empty_context();
        let inked = |inks: Vec<Ink>| {
            play_query(|q| q.inks = Some(InkSet::from_vec(inks).expect("valid inks")))
        };
        // Ruby only: the ruby and the dual-ink card.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Ruby]), &context), 2);
        // Amber: the amber and the dual-ink card.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Amber]), &context), 2);
        // Amber + Ruby: only the dual-ink card has both.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Amber, Ink::Ruby]), &context), 1);
        // Sapphire: nothing.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Sapphire]), &context), 0);
    }

    #[test]
    fn filter_group_state_filters_apply_to_in_play_members() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = definition("test-a", 1, 2, &["A"], vec![]);
        state.add_definition(def.clone());
        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("group").expect("valid"), [card]);

        let ready = play_query(|q| {
            q.state = Some(StateFilter::Ready);
            q.filter_group = Some(BindingId::new("group").expect("valid"));
        });
        // The member is in play and ready: the state filter applies through
        // the group scan rather than erroring as if the card were not in play.
        assert_eq!(count_in_context(&state, &ready, &context), 1);

        let exerted = play_query(|q| {
            q.state = Some(StateFilter::Exerted);
            q.filter_group = Some(BindingId::new("group").expect("valid"));
        });
        assert_eq!(count_in_context(&state, &exerted, &context), 0);
    }

    #[test]
    fn filter_group_queries_scan_only_the_bound_group() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let a = definition("test-a", 1, 2, &["A"], vec![]);
        let b = definition("test-b", 2, 3, &["B"], vec![]);
        state.add_definition(a.clone());
        state.add_definition(b.clone());
        let a_card = state.create_instance(a.id, PlayerId::new(1)).expect("create a");
        let b_card = state.create_instance(b.id, PlayerId::new(1)).expect("create b");
        for card in [a_card, b_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("looked_at").expect("valid"), [a_card, b_card]);

        let by_name = |name: &str| {
            ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
                zone: Zone::Play,
                owner: PlayerRef::Any,
                card_type: KindFilter::Character,
                classifications: None,
                name: Some(NameFilter { name: name.to_owned(), mode: NameMatchMode::PrintedName }),
                inks: None,
                state: None,
                stack_position: None,
                stat: None,
                group: None,
                filter_group: Some(BindingId::new("looked_at").expect("valid")),
                exclude: None,
            }))))
        };

        assert_eq!(count_in_context(&state, &by_name("A"), &context), 1);
        assert_eq!(count_in_context(&state, &by_name("B"), &context), 1);
        assert_eq!(count_in_context(&state, &by_name("Missing"), &context), 0);
    }
}

#[cfg(test)]
mod duration_tests {
    use super::*;
    use crate::schema::CardDefinition;
    use crate::state::player::Player;
    use crate::state::{ApplicationMode, Command, Visibility};

    fn definition(id: &str, cost: u8, strength: i32) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: crate::schema::CardName { name: id.to_string(), also_named: vec![] },
            inks: crate::schema::InkSet::from_vec(vec![crate::schema::Ink::Amber])
                .expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn song_definition(id: &str) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: crate::schema::CardName { name: id.to_string(), also_named: vec![] },
            inks: crate::schema::InkSet::from_vec(vec![crate::schema::Ink::Amber])
                .expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Action { song: true },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn boosted_state(duration: Duration) -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = definition("test-bear", 3, 3);
        state.add_definition(def.clone());
        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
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
                duration,
                ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add modifier");
        (state, object)
    }

    fn strength(state: &GameState, object: ObjectInstanceId) -> i32 {
        state.effective_characteristic(object, Characteristic::Strength).expect("strength")
    }

    #[test]
    fn until_start_of_next_turn_expires_in_the_referenced_turns_start_phase() {
        // Two players: the modifier created on turn 1 (player 1) ends during
        // the Start-of-Turn Phase of player 1's next turn, which is turn 3.
        let (mut state, object) = boosted_state(Duration::UntilStartOfNextTurn(PlayerRef::You));
        assert_eq!(strength(&state, object), 5, "active on the creation turn");

        state.advance_turn().expect("turn 2");
        state.begin_main_phase().expect("turn 2 main");
        assert_eq!(strength(&state, object), 5, "active during other players' turns");

        state.advance_turn().expect("turn 3");
        assert_eq!(state.turn.phase, TurnPhase::StartOfTurn);
        assert_eq!(strength(&state, object), 5, "active through the start phase");

        state.begin_main_phase().expect("turn 3 main");
        assert_eq!(strength(&state, object), 3, "expired once the turn is under way");
    }

    #[test]
    fn during_next_turn_applies_only_during_the_referenced_turn() {
        let (mut state, object) = boosted_state(Duration::DuringNextTurn(PlayerRef::You));
        assert_eq!(strength(&state, object), 3, "inactive on the creation turn");

        state.advance_turn().expect("turn 2");
        assert_eq!(strength(&state, object), 3, "inactive during other players' turns");

        state.advance_turn().expect("turn 3");
        assert_eq!(strength(&state, object), 5, "applies from the start of the turn");
        state.begin_main_phase().expect("turn 3 main");
        assert_eq!(strength(&state, object), 5, "applies through the whole turn");

        state.advance_turn().expect("turn 4");
        assert_eq!(strength(&state, object), 3, "ends at the turn boundary");
    }

    #[test]
    fn until_event_ends_when_the_queried_event_occurs_after_creation() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let bear = definition("test-bear", 3, 3);
        let song = song_definition("test-song");
        state.add_definition(bear.clone());
        state.add_definition(song.clone());

        let bear_card = state.create_instance(bear.id, PlayerId::new(1)).expect("create bear");
        state
            .place_card(
                bear_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bear");
        let object = state.object_for_instance(bear_card).expect("object");
        let song_card = state.create_instance(song.id, PlayerId::new(1)).expect("create song");
        state
            .place_card(song_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal song");

        let query = EventQuery::DidControllerPlayKindThisTurn { kind: KindFilter::Song };

        // A song played before the modifier was created must not end it.
        state
            .apply_command(&Command::MoveCard {
                instance_id: song_card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play song");
        let song_played = state.event_log.len();

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::UntilEvent(Box::new(query)),
                ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add modifier");
        assert_eq!(strength(&state, object), 5, "earlier events do not end the duration");
        assert_eq!(state.event_log.len(), song_played);
    }

    #[test]
    fn until_event_watermark_is_the_generation_event_for_modifiers_and_effects() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let bear = definition("test-bear", 3, 3);
        let song = song_definition("test-song");
        state.add_definition(bear.clone());
        state.add_definition(song.clone());

        let bear_card = state.create_instance(bear.id, PlayerId::new(1)).expect("create bear");
        state
            .place_card(
                bear_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bear");
        let object = state.object_for_instance(bear_card).expect("object");

        let song_id = song.id.clone();
        let play_song = |state: &mut GameState| {
            let card =
                state.create_instance(song_id.clone(), PlayerId::new(1)).expect("create song");
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal song");
            state
                .apply_command(&Command::MoveCard {
                    instance_id: card,
                    destination: Zone::Play,
                    destination_owner: PlayerId::new(1),
                    visibility: Visibility::FaceUp,
                    controller: Some(PlayerId::new(1)),
                })
                .expect("play song");
        };

        // The generating event, then a second occurrence before creation.
        play_song(&mut state);
        let generation_event = state.event_log.last().expect("event").id;
        play_song(&mut state);

        let query = || EventQuery::DidControllerPlayKindThisTurn { kind: KindFilter::Song };
        let duration = || Duration::UntilEvent(Box::new(query()));

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                duration(),
                ApplicationMode::AppliedAtResolution,
                Some(generation_event),
            )
            .expect("add modifier");
        let effect = state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                duration(),
                None,
                Some(generation_event),
            )
            .expect("create effect");

        // The second occurrence sits between the generation event and
        // creation; both kinds watermark at the generation event, so the
        // duration has already ended for both.
        let modifier = state.modifiers.values().next().expect("modifier");
        assert!(state.is_modifier_expired(modifier).expect("modifier expiry"));
        let stored = state.generated_effects.get(&effect).expect("effect");
        assert!(
            state.is_generated_effect_expired(stored).expect("effect expiry"),
            "generated effects use the same generation-event watermark",
        );

        // Without a generation event the watermark is creation itself, so
        // the same history leaves the duration standing.
        let mut fresh =
            GameState::new(0, &[Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))])
                .expect("valid state");
        fresh.add_definition(song.clone());
        play_song(&mut fresh);
        play_song(&mut fresh);
        let effect = fresh
            .create_generated_effect(None, PlayerId::new(1), duration(), None, None)
            .expect("create effect");
        let stored = fresh.generated_effects.get(&effect).expect("effect");
        assert!(
            !fresh.is_generated_effect_expired(stored).expect("effect expiry"),
            "creation watermark excludes everything before creation",
        );
    }

    #[test]
    fn phases_drive_in_official_order_and_reject_skips() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");

        // New turns open in the Main Phase for direct setup.
        assert_eq!(state.turn.phase, TurnPhase::Main);
        assert!(state.begin_main_phase().is_err(), "main cannot begin from main");

        state.begin_end_of_turn_phase().expect("main -> end of turn");
        assert_eq!(state.turn.phase, TurnPhase::EndOfTurn);
        assert!(state.begin_end_of_turn_phase().is_err(), "end of turn cannot begin twice");

        state.advance_turn().expect("the turn advances from end of turn");
        assert_eq!(state.turn.number, 2);
        assert_eq!(state.turn.phase, TurnPhase::StartOfTurn);

        state.begin_main_phase().expect("start of turn -> main");
        assert_eq!(state.turn.phase, TurnPhase::Main);
    }

    #[test]
    fn turn_active_player_follows_turn_order() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let c = Player::new(PlayerId::new(3));
        let state = GameState::new(0, &[a, b, c]).expect("valid state");

        assert_eq!(state.turn_active_player(1), PlayerId::new(1));
        assert_eq!(state.turn_active_player(2), PlayerId::new(2));
        assert_eq!(state.turn_active_player(3), PlayerId::new(3));
        assert_eq!(state.turn_active_player(4), PlayerId::new(1));
        assert_eq!(state.next_turn_of(PlayerId::new(3), 1).expect("next turn of player 3"), 3);
    }
}

#[cfg(test)]
mod state_primitive_tests {
    use super::*;
    use crate::schema::CardDefinition;
    use crate::state::player::Player;
    use crate::state::Visibility;

    fn definition(id: &str, cost: u8) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: crate::schema::CardName { name: id.to_string(), also_named: vec![] },
            inks: crate::schema::InkSet::from_vec(vec![crate::schema::Ink::Amber])
                .expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Action { song: false },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn dealt_state(seed: u64, count: usize) -> (GameState, Vec<CardInstanceId>) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(seed, &[player, other]).expect("valid state");
        let def = definition("test-card", 1);
        state.add_definition(def);

        let mut cards = Vec::new();
        for _ in 0..count {
            let card = state
                .create_instance(
                    "test-card".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create");
            state
                .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
            cards.push(card);
        }
        (state, cards)
    }

    #[test]
    fn drawing_moves_the_deck_top_into_the_hand() {
        let (mut state, cards) = dealt_state(0, 2);
        // The end of the deck list is the top: the last dealt card.
        assert_eq!(state.deck_top(PlayerId::new(1)).expect("deck"), Some(cards[1]));

        let drawn = state.draw_from_deck(PlayerId::new(1)).expect("draw");
        assert_eq!(drawn, Some(cards[1]));
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand"),
            &[cards[1]]
        );
        assert_eq!(
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck"),
            &[cards[0]]
        );
    }

    #[test]
    fn drawing_from_an_empty_deck_is_a_legal_no_effect() {
        let (mut state, _) = dealt_state(0, 0);
        let drawn = state.draw_from_deck(PlayerId::new(1)).expect("draw");
        assert_eq!(drawn, None);
    }

    #[test]
    fn shuffling_is_deterministic_for_the_same_seed() {
        let (mut first, cards) = dealt_state(42, 6);
        let (mut second, _) = dealt_state(42, 6);

        first.shuffle_deck(PlayerId::new(1)).expect("shuffle");
        second.shuffle_deck(PlayerId::new(1)).expect("shuffle");

        let deck_a = first.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck");
        let deck_b = second.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck");
        assert_eq!(deck_a, deck_b, "same seed reproduces the same deck order");

        let mut sorted: Vec<CardInstanceId> = deck_a.to_vec();
        sorted.sort();
        let mut original = cards;
        original.sort();
        assert_eq!(sorted, original, "shuffling permutes without losing cards");
    }

    #[test]
    fn revealing_sets_visibility_without_moving_the_card() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = definition("test-card", 1);
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        state.reveal(card, None).expect("reveal publicly");
        assert_eq!(state.instances.get(&card).expect("card").visibility, Visibility::Revealed);
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand"),
            &[card],
            "the card did not move"
        );
        let opponent_view = state.view_for(PlayerId::new(2)).expect("view");
        assert!(opponent_view.instances[&card].definition_id.is_some());

        state.reveal(card, Some(PlayerId::new(1))).expect("private reveal");
        let opponent_view = state.view_for(PlayerId::new(2)).expect("view");
        assert!(opponent_view.instances[&card].definition_id.is_none());
        let owner_view = state.view_for(PlayerId::new(1)).expect("view");
        assert!(owner_view.instances[&card].definition_id.is_some());
    }

    #[test]
    fn setting_visibility_updates_in_play_status_consistently() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = definition("test-card", 1);
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play facedown");
        let object = state.object_for_instance(card).expect("object");
        assert!(!state.objects.get(&object).expect("object").is_in_play());

        state.set_visibility(card, Visibility::FaceUp).expect("turn face up");
        assert!(state.objects.get(&object).expect("object").is_in_play());
        assert_eq!(state.instances.get(&card).expect("card").visibility, Visibility::FaceUp);
    }
}
