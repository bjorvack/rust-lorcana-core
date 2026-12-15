//! Value, condition, predicate, and card-query evaluation.

use std::collections::BTreeSet;

use crate::expression::values::{
    CardQuery, Characteristic, ConditionExpr, CountSource, KindFilter, PlayerRef, Predicate,
    Projection, ReferenceExpr, ValueExpr, Zone,
};
use crate::schema::{CardDefinitionId, CardKind};

use crate::state::context::{Binding, ResolutionContext};
use crate::state::game::{GameState, GameStateError, ZoneLocation};
use crate::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};

use super::EvalScope;

impl GameState {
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
                self.raw_characteristic_with(
                    object_id,
                    *characteristic,
                    scope.excluded,
                    scope.depth + 1,
                )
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
                cards.iter().map(|&card| self.project_card(card, projection, scope.depth)).collect()
            }
            Binding::PerPlayer(parts) => {
                let mut contributions = Vec::new();
                for part in parts.values() {
                    if part.cards.is_empty() {
                        contributions.push(part.value);
                    } else {
                        for &card in &part.cards {
                            contributions.push(self.project_card(card, projection, scope.depth)?);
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
        depth: usize,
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
                self.raw_characteristic_with(object, characteristic, &[], depth + 1)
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
            Predicate::ControllerIsActive => Ok(self.players.active() == scope.controller),
            Predicate::SourceState(filter) => {
                // The source identity comes from the scope, never from a
                // name match, so two copies of one card in play each read
                // their own state.
                let source = scope.source.ok_or(GameStateError::UnsupportedValue(
                    "source-state predicate without a source object",
                ))?;
                let object =
                    self.objects.get(&source).ok_or(GameStateError::UnknownObject(source))?;
                Ok(match filter {
                    crate::expression::values::StateFilter::Ready => object.ready,
                    crate::expression::values::StateFilter::Exerted => !object.ready,
                    crate::expression::values::StateFilter::Damaged => object.damage > 0,
                    crate::expression::values::StateFilter::Undamaged => object.damage == 0,
                })
            }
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
            PlayerRef::Iterated => match scope.iterated {
                Some(player) => vec![player],
                None => {
                    return Err(GameStateError::UnsupportedValue(
                        "player reference not supported in card query",
                    ))
                }
            },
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
    pub(crate) fn card_matches_query(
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

        if let Some(cost) = query.cost {
            if !cost.op.holds(i64::from(definition.cost), i64::from(cost.value)) {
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

        if let Some(kind) = query.keyword {
            // In play the filter reads the effective keyword set, chaining
            // through grants at the next depth; outside play only printed
            // keywords exist to match (CR 6.4.2.3).
            let holds = match object {
                Some(object_id) => self.has_keyword_at(object_id, kind, scope.depth + 1)?,
                None => definition.keywords.iter().any(|keyword| keyword.kind() == kind),
            };
            if !holds {
                return Ok(false);
            }
        }

        if query.state.is_some() || query.stat.is_some() {
            let object_id = object.ok_or(GameStateError::UnsupportedValue(
                "state and stat filters require cards in play",
            ))?;
            if !self.state_and_stat_filters_match(object_id, query, scope)? {
                return Ok(false);
            }
        }

        Ok(true)
    }

    /// Whether an in-play candidate satisfies the query's state and stat
    /// filters; both read object state, so they require the object.
    fn state_and_stat_filters_match(
        &self,
        object_id: ObjectInstanceId,
        query: &CardQuery,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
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
            let actual = self.raw_characteristic_with(
                object_id,
                stat.characteristic,
                scope.excluded,
                scope.depth + 1,
            )?;
            let compared = self.evaluate_value_with(&stat.value, scope)?;
            if !stat.op.holds(actual, compared) {
                return Ok(false);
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
}
