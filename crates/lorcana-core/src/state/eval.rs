//! Expression and modifier evaluation over [`GameState`].
//!
//! The evaluation cluster lives in its own module so `game.rs` stays focused
//! on state ownership and mutation. Inherent `impl` blocks for the same type
//! may span modules within a crate; nothing here is a separate public type.

use crate::expression::values::{
    CardQuery, Characteristic, ConditionExpr, CountSource, Duration, EventKind, EventQuery,
    KindFilter, PaymentKind, PlayerRef, Predicate, ReferenceExpr, ValueExpr, Zone,
};
use crate::schema::{CardDefinitionId, CardKind};

use super::game::{GameState, GameStateError, ZoneLocation};
use super::id::{ModifierId, ObjectInstanceId, PlayerId};
use super::modifier::{AmountTiming, Modifier, ModifierOperation};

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
                    Some(modifier.target),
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
        target: Option<ObjectInstanceId>,
        controller: PlayerId,
    ) -> Result<i64, GameStateError> {
        self.evaluate_value_with(expr, source, target, controller, &[])
    }

    pub(crate) fn evaluate_value_with(
        &self,
        expr: &ValueExpr,
        source: Option<ObjectInstanceId>,
        target: Option<ObjectInstanceId>,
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
        target: Option<ObjectInstanceId>,
        controller: PlayerId,
    ) -> Result<bool, GameStateError> {
        self.evaluate_condition_with(condition, source, target, controller, &[])
    }

    fn evaluate_condition_with(
        &self,
        condition: &ConditionExpr,
        source: Option<ObjectInstanceId>,
        target: Option<ObjectInstanceId>,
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
        target: Option<ObjectInstanceId>,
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
        match query.zone {
            Zone::Play => {
                // Only the top card of an in-play object counts; facedown objects
                // and cards underneath a stack are not in play. Ownership in the
                // shared play zone means control.
                let mut count: i64 = 0;
                for object in self.objects.values() {
                    if !object.is_in_play() || !owners.contains(&object.controller) {
                        continue;
                    }
                    if let Some(top) = object.stack.top() {
                        if self.kind_matches(&top.definition_id, query.card_type) {
                            count += 1;
                        }
                    }
                }
                Ok(count)
            }
            Zone::Bag => Err(GameStateError::UnsupportedValue(
                "cards never occupy the bag zone; the bag holds resolving effects",
            )),
            _ => {
                let mut count: i64 = 0;
                for owner in owners {
                    for instance in self.instances.values() {
                        if instance.location != Some(ZoneLocation { zone: query.zone, owner }) {
                            continue;
                        }
                        if self.kind_matches(&instance.definition_id, query.card_type) {
                            count += 1;
                        }
                    }
                }
                Ok(count)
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
        source: Option<ObjectInstanceId>,
        target: Option<ObjectInstanceId>,
        _controller: PlayerId,
    ) -> Result<ObjectInstanceId, GameStateError> {
        match reference {
            ReferenceExpr::Source => source
                .ok_or(GameStateError::UnsupportedValue("source reference with no source object")),
            ReferenceExpr::ThisCard => target.ok_or(GameStateError::UnsupportedValue(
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
                self.evaluate_condition_with(
                    condition,
                    source_object,
                    Some(modifier.target),
                    controller,
                    &[modifier.id],
                )
            }
            Duration::UntilStartOfNextTurn(_)
            | Duration::DuringNextTurn(_)
            | Duration::UntilConsumed
            | Duration::UntilEvent(_) => Err(GameStateError::UnsupportedValue(
                "duration requires turn sequencing or consumption tracking",
            )),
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
            EventQuery::WasPaymentUsed { payment, purpose } => {
                let mut count: i64 = 0;
                for event in &self.event_log {
                    let Some(provenance) = &event.payment else {
                        continue;
                    };
                    if provenance.purpose != *purpose {
                        continue;
                    }
                    let used = match payment {
                        PaymentKind::Ink => provenance.used_ink_cards,
                        PaymentKind::InkDrop => provenance.used_ink_drop_counters,
                    };
                    if used {
                        count += 1;
                    }
                }
                Ok(count)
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
