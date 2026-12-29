//! Value, condition, predicate, and card-query evaluation.

use std::collections::{BTreeMap, BTreeSet};

use crate::expression::values::{
    BindingId, CardQuery, Characteristic, ConditionExpr, CountSource, DynamicCostFilter, EventKind,
    KindFilter, PlayerRef, Predicate, Projection, ReferenceExpr, ValueExpr, Zone,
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

    #[expect(
        clippy::too_many_lines,
        reason = "one match arm per value source keeps the evaluator scannable"
    )]
    pub(crate) fn evaluate_value_with(
        &self,
        expr: &ValueExpr,
        scope: &EvalScope<'_>,
    ) -> Result<i64, GameStateError> {
        match expr {
            ValueExpr::Fixed(n) => Ok(i64::from(*n)),
            ValueExpr::Stat { characteristic, of } => {
                // A payment reference is historical: the paid card may have
                // left play (a discarded character), so its read comes from
                // the printed definition, which the instance keeps.
                if let ReferenceExpr::PaidWith(name) = &**of {
                    return self.paid_card_characteristic(name, *characteristic, scope);
                }
                // Every other reference is a live read (CR 4.6.2): the
                // characteristic is whatever the object answers right now,
                // modifiers included. A reference with no single live
                // answer — an empty or unpopulated binding, a dissolved
                // object, a multi-card group — fails loudly instead of
                // answering 0 or skipping the effect.
                let mut objects = self.resolve_value_reference(of, scope)?.into_iter();
                let object = objects.next().ok_or(GameStateError::UnsupportedValue(
                    "a characteristic read's reference must resolve to exactly one object",
                ))?;
                if objects.next().is_some() {
                    return Err(GameStateError::UnsupportedValue(
                        "a characteristic read's reference must resolve to exactly one object",
                    ));
                }
                self.raw_characteristic_with(
                    object,
                    *characteristic,
                    scope.excluded,
                    scope.depth + 1,
                )
            }
            ValueExpr::PlayerLore(player) => {
                let player = Self::resolve_single_player(player, scope)?;
                let lore = self
                    .resources
                    .lore
                    .get(&player)
                    .ok_or(GameStateError::UnknownPlayer(player))?;
                Ok(i64::from(*lore))
            }
            ValueExpr::DamageOn { of } => {
                let objects = self.resolve_value_reference(of, scope)?;
                objects.into_iter().try_fold(0i64, |total, object| {
                    let damage = self
                        .objects
                        .get(&object)
                        .ok_or(GameStateError::UnknownObject(object))?
                        .damage;
                    total.checked_add(i64::from(damage)).ok_or(GameStateError::IntegerOverflow)
                })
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
            ValueExpr::MaxStatInQuery { characteristic, query } => {
                // The ceiling of "more {S} than each opposing character":
                // the highest effective stat among the query's cards. A
                // match that is not in play has no effective stat to read;
                // the query's zone filter normally keeps those out, and a
                // stray non-play match contributes nothing rather than
                // failing the comparison.
                let mut max = 0i64;
                for card in self.matching_cards(query, scope)? {
                    let Some(object) = self.object_for_instance(card) else { continue };
                    let value = self.raw_characteristic_with(
                        object,
                        *characteristic,
                        scope.excluded,
                        scope.depth + 1,
                    )?;
                    max = max.max(value);
                }
                Ok(max)
            }
            ValueExpr::MaxPlayerCount { query } => {
                // "More ... than each opponent": the largest number of
                // cards any single opponent holds among the query's
                // matches. The query must be scoped to an opponent; the
                // per-player split reads each match's owner.
                if query.owner != PlayerRef::Opponent {
                    return Err(GameStateError::UnsupportedValue(
                        "max-player-count queries must be scoped to an opponent",
                    ));
                }
                let mut per_player: BTreeMap<PlayerId, i64> = BTreeMap::new();
                for card in self.matching_cards(query, scope)? {
                    let Some(instance) = self.instances.get(&card) else { continue };
                    *per_player.entry(instance.owner).or_insert(0) += 1;
                }
                Ok(per_player.values().copied().max().unwrap_or(0))
            }
            ValueExpr::PrintedCost(reference) => {
                // Legality and "costs 3 or less" wordings read the printed
                // cost (CR 1.5.4, CR 4.3.5), never a modified one: the
                // reference resolves to exactly one card and the read comes
                // from its definition.
                let mut cards = self.reference_cards(reference, scope)?.into_iter();
                let Some(card) = cards.next() else {
                    return Err(GameStateError::UnsupportedValue(
                        "printed-cost reference must resolve to exactly one card",
                    ));
                };
                if cards.next().is_some() {
                    return Err(GameStateError::UnsupportedValue(
                        "printed-cost reference must resolve to exactly one card",
                    ));
                }
                let instance =
                    self.instances.get(&card).ok_or(GameStateError::UnknownCard(card))?;
                let definition =
                    self.definitions.get(&instance.definition_id).ok_or_else(|| {
                        GameStateError::UnknownDefinition(instance.definition_id.clone())
                    })?;
                Ok(i64::from(definition.cost))
            }
            ValueExpr::TriggeringEventAmount => {
                // "Deal the same amount of damage": the amount the
                // triggering damage event applied, recorded pre-Resist by
                // the damage seams (CR 1.9). Only work created by a
                // triggering event carries one; anything else fails loudly
                // instead of reading a stale number.
                let event_id = scope.triggering_event.ok_or(GameStateError::UnsupportedValue(
                    "triggering-event amount without a triggering event",
                ))?;
                let event = self
                    .events
                    .log
                    .iter()
                    .find(|event| event.id == event_id)
                    .ok_or(GameStateError::UnknownEvent(event_id))?;
                event.amount.map(i64::from).ok_or(GameStateError::UnsupportedValue(
                    "triggering event carries no damage amount",
                ))
            }
            ValueExpr::Conditional { condition, then_value, else_value } => {
                if self.evaluate_condition_with(condition, scope)? {
                    self.evaluate_value_with(then_value, scope)
                } else {
                    self.evaluate_value_with(else_value, scope)
                }
            }
            ValueExpr::Count(source) => self.count_source(source, scope),
            ValueExpr::EventCount(query) => self.count_events(query, scope),
            ValueExpr::EventExists(query) => {
                self.count_events(query, scope).map(|count| i64::from(count > 0))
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
            ValueExpr::ProposedEventAmount => {
                let proposed = scope.proposed_event.ok_or(GameStateError::UnsupportedValue(
                    "the proposed event amount is readable only while a replacement is proposed",
                ))?;
                proposed.amount.ok_or(GameStateError::UnsupportedValue(
                    "the proposed event has no determined amount to read",
                ))
            }
        }
    }

    /// Resolves a player reference that must name exactly one player: the
    /// evaluating controller for `You`, the iterated player inside
    /// per-player iteration. A multi-player scope has no single answer, so
    /// it fails loudly instead of guessing a player.
    fn resolve_single_player(
        player: &PlayerRef,
        scope: &EvalScope<'_>,
    ) -> Result<PlayerId, GameStateError> {
        match player {
            PlayerRef::You => Ok(scope.controller),
            PlayerRef::Iterated => scope.iterated.ok_or(GameStateError::UnsupportedValue(
                "player values cannot resolve the iterated player outside per-player iteration",
            )),
            PlayerRef::Opponent | PlayerRef::Any => {
                Err(GameStateError::UnsupportedValue("player values must name a single player"))
            }
            PlayerRef::OwnerOf(_) => Err(GameStateError::UnsupportedValue(
                "owner-of-binding references are not supported by player values",
            )),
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
            // A paid binding's cards project like any bound group: printed
            // data reads from the definition, live characteristics fail
            // loudly for a card no longer in play.
            Binding::PaidCards { cards, .. } => {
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
            Predicate::EventMatches(query) => self.event_matches(query, scope),
            Predicate::ControllerIsActive => Ok(self.players.active() == scope.controller),
            Predicate::PlayedVia(filter) => {
                // The source's own play: a card is played once per object
                // lifetime, so the played-card event naming this source is
                // the play that put it into play, and re-reading the log at
                // resolution time answers the same question as at queue
                // time.
                let Some(source) = scope.source else { return Ok(false) };
                Ok(self.events.log.iter().any(|event| {
                    event.kind == EventKind::PlayedCard
                        && event.source == Some(source)
                        && event
                            .play_option
                            .as_ref()
                            .is_some_and(|option| option.family() == *filter)
                }))
            }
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
                    crate::expression::values::StateFilter::ChallengedThisTurn => {
                        self.challenged_this_turn.contains(&source)
                    }
                })
            }
            Predicate::ProposedEvent { kind, victim } => {
                // Outside the replacement pipeline no event is proposed, so
                // the predicate cannot hold; validation steers encoders to
                // replacement conditions where the facts exist.
                let Some(proposed) = scope.proposed_event else { return Ok(false) };
                if proposed.kind != *kind {
                    return Ok(false);
                }
                let Some(query) = victim else { return Ok(true) };
                // Proposed victims are in-play objects, so a non-play zone
                // can never match; that is vacuity, not a dropped clause.
                if query.zone != Zone::Play {
                    return Ok(false);
                }
                // Any-victim semantics: a proposed node is rewritten whole,
                // so one matching victim is enough. The owner scope resolves
                // against the evaluation controller, deciding wordings such
                // as "a character of yours".
                for object in &proposed.victims {
                    let Some(game_object) = self.objects.get(object) else { continue };
                    if !self.proposed_owner_matches(&query.owner, game_object.controller, scope)? {
                        continue;
                    }
                    let Some(top) = game_object.stack.top() else {
                        continue;
                    };
                    if self.card_matches_query(top.instance_id, Some(*object), query, scope)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Predicate::ProposedEventChallenge { role, other } => {
                self.proposed_challenge_matches(*role, other, scope)
            }
            Predicate::SourceAtLocation(filter) => {
                let source = scope.source.ok_or(GameStateError::UnsupportedValue(
                    "source-at-location predicate without a source object",
                ))?;
                self.at_location_matches(source, filter, scope)
            }
            Predicate::TriggeredCard { query } => self.triggered_card_matches(query, scope),
            Predicate::CardNameEquals { of, name } => self.card_name_equals(of, name, scope),
            Predicate::InChallenge(role) => {
                // The turn machine records the window from the challenge's
                // declaration to its end step (CR 4.6.4-4.6.7); the source
                // identity comes from the scope.
                let Some(source) = scope.source else { return Ok(false) };
                let Some(challenge) = &self.challenge else { return Ok(false) };
                Ok(match role {
                    crate::expression::values::ChallengeRole::Challenger => {
                        challenge.challenger == source
                    }
                    crate::expression::values::ChallengeRole::Defender => {
                        challenge.defender == source
                    }
                })
            }
            Predicate::InChallengeWith { role, other } => {
                self.in_challenge_with_matches(*role, other, scope)
            }
        }
    }

    /// Whether the proposed event's challenge context pins the source into
    /// `role` and the opposite role's object into `other`'s query. Only
    /// challenge-damage proposals carry a challenge context; effect damage
    /// during a challenge is not challenge damage. The role pins the
    /// source, mirroring `InChallenge`: without a source object the
    /// relation cannot hold.
    fn proposed_challenge_matches(
        &self,
        role: crate::expression::values::ChallengeRole,
        other: &CardQuery,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        let Some(proposed) = scope.proposed_event else { return Ok(false) };
        let Some(challenge) = proposed.challenge else { return Ok(false) };
        let Some(source) = scope.source else { return Ok(false) };
        let (role_holds, other_object) = match role {
            crate::expression::values::ChallengeRole::Challenger => {
                (challenge.challenger == source, challenge.defender)
            }
            crate::expression::values::ChallengeRole::Defender => {
                (challenge.defender == source, challenge.challenger)
            }
        };
        if !role_holds {
            return Ok(false);
        }
        // The opposite role's object is an in-play object, so a non-play
        // zone can never match; that is vacuity, not a dropped clause.
        if other.zone != Zone::Play {
            return Ok(false);
        }
        let Some(game_object) = self.objects.get(&other_object) else {
            return Ok(false);
        };
        if !self.proposed_owner_matches(&other.owner, game_object.controller, scope)? {
            return Ok(false);
        }
        let Some(top) = game_object.stack.top() else {
            return Ok(false);
        };
        self.card_matches_query(top.instance_id, Some(other_object), other, scope)
    }

    /// Whether the evaluated object's in-progress challenge pins it into
    /// `role` and the opposite role's object into `other`'s query. Unlike
    /// `Predicate::InChallenge`, which reads the expression's source, the
    /// subject here is the evaluation target: an effect-created modifier's
    /// carrier or a static's candidate, evaluated per modified object after
    /// the creating effect is gone (CR 6.1.13). The opposite participant is
    /// matched with the ordinary per-card query matcher, so kind, name,
    /// state, and characteristic filters all apply; a non-play query zone
    /// never matches an in-play participant, which is vacuity rather than a
    /// dropped clause.
    fn in_challenge_with_matches(
        &self,
        role: crate::expression::values::ChallengeRole,
        other: &CardQuery,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        let subject = scope.target.ok_or(GameStateError::UnsupportedValue(
            "in-challenge-with predicate without an evaluated object",
        ))?;
        let Some(challenge) = &self.challenge else { return Ok(false) };
        let (role_holds, other_object) = match role {
            crate::expression::values::ChallengeRole::Challenger => {
                (challenge.challenger == subject, challenge.defender)
            }
            crate::expression::values::ChallengeRole::Defender => {
                (challenge.defender == subject, challenge.challenger)
            }
        };
        if !role_holds {
            return Ok(false);
        }
        // The opposite participant is an in-play object, so a non-play
        // zone can never match; that is vacuity, not a dropped clause.
        if other.zone != Zone::Play {
            return Ok(false);
        }
        let Some(game_object) = self.objects.get(&other_object) else {
            return Ok(false);
        };
        let owner_matches = match &other.owner {
            PlayerRef::You => game_object.controller == scope.controller,
            PlayerRef::Opponent => {
                self.players.opponents_of(scope.controller)?.contains(&game_object.controller)
            }
            PlayerRef::Any => true,
            PlayerRef::Iterated => scope.iterated == Some(game_object.controller),
            PlayerRef::OwnerOf(_) => {
                return Err(GameStateError::UnsupportedValue(
                    "a bound-card owner reference is not valid in an in-challenge-with query",
                ));
            }
        };
        if !owner_matches {
            return Ok(false);
        }
        let Some(top) = game_object.stack.top() else {
            return Ok(false);
        };
        self.card_matches_query(top.instance_id, Some(other_object), other, scope)
    }

    /// Whether a proposed-event owner scope (`You`/`Opponent`/`Any`/
    /// `Iterated`/`OwnerOf`) matches an object controlled by
    /// `object_controller`: the evaluation controller decides "you" and
    /// "opponent", and the iterated player resolves only inside per-player
    /// iteration. A binding-derived owner never resolves here.
    fn proposed_owner_matches(
        &self,
        owner: &PlayerRef,
        object_controller: PlayerId,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        Ok(match owner {
            PlayerRef::You => object_controller == scope.controller,
            PlayerRef::Opponent => {
                self.players.opponents_of(scope.controller)?.contains(&object_controller)
            }
            PlayerRef::Any => true,
            PlayerRef::Iterated => match scope.iterated {
                Some(player) => player == object_controller,
                None => {
                    return Err(GameStateError::UnsupportedValue(
                        "iterated player reference in a proposed-event scope",
                    ))
                }
            },
            PlayerRef::OwnerOf(_) => {
                return Err(GameStateError::UnsupportedValue(
                    "owner-of-binding reference in a proposed-event scope",
                ))
            }
        })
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
                    // A paid binding counts its card set like any bound
                    // group: "banish that many" over a bound payment reads.
                    Some(Binding::PaidCards { cards, .. }) => {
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
        let owners: Vec<PlayerId> = match &query.owner {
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
            PlayerRef::OwnerOf(_) => {
                return Err(GameStateError::UnsupportedValue(
                    "owner-of-binding reference not supported in card queries",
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

        if let Some(excluded) = query.not_card_type {
            if self.kind_matches(&instance.definition_id, excluded) {
                return Ok(false);
            }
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
            if !self.name_filter_matches(definition, filter, scope)? {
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

        if let Some(filter) = &query.dynamic_cost {
            if !self.dynamic_cost_filter_matches(definition.cost, filter, scope)? {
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

        if query.state.is_some() || query.stat.is_some() || query.at_location.is_some() {
            let object_id = object.ok_or(GameStateError::UnsupportedValue(
                "state, stat, and location filters require cards in play",
            ))?;
            if !self.state_and_stat_filters_match(object_id, query, scope)? {
                return Ok(false);
            }
        }

        Ok(true)
    }

    /// Whether `object_id`'s character-to-location relation satisfies `filter`
    /// (CR 4.7, CR 5.6.6).
    fn at_location_matches(
        &self,
        object_id: ObjectInstanceId,
        filter: &crate::expression::values::AtLocationFilter,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        use crate::expression::values::AtLocationFilter;
        let character =
            self.objects.get(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        let at = character.at_location.filter(|loc| {
            self.objects.get(loc).is_some_and(crate::state::stack::Object::is_in_play)
        });
        match filter {
            AtLocationFilter::Any => Ok(at.is_some()),
            AtLocationFilter::None => Ok(at.is_none()),
            AtLocationFilter::Source => {
                let source = scope.source.ok_or(GameStateError::UnsupportedValue(
                    "at-location source filter without a source object",
                ))?;
                let location =
                    self.objects.get(&source).ok_or(GameStateError::UnknownObject(source))?;
                if !self.object_kind_is(location, |kind| matches!(kind, CardKind::Location { .. }))
                {
                    return Err(GameStateError::UnsupportedValue(
                        "at-location source filter requires a location source",
                    ));
                }
                Ok(at == Some(source))
            }
            AtLocationFilter::Bound(binding) => {
                let context = scope.resolution_ctx()?;
                let Some(Binding::Cards(cards)) = context.binding(binding) else {
                    return Err(GameStateError::UnsupportedValue(
                        "at-location bound filter requires a bound location",
                    ));
                };
                let cards = cards.clone();
                for card in &cards {
                    let Some(object_id) = self.object_for_instance(*card) else { continue };
                    let object = self
                        .objects
                        .get(&object_id)
                        .ok_or(GameStateError::UnknownObject(object_id))?;
                    if !self
                        .object_kind_is(object, |kind| matches!(kind, CardKind::Location { .. }))
                    {
                        return Err(GameStateError::UnsupportedValue(
                            "at-location bound filter requires a bound location",
                        ));
                    }
                    if at == Some(object_id) {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    fn object_kind_is(
        &self,
        object: &crate::state::Object,
        predicate: impl FnOnce(&CardKind) -> bool,
    ) -> bool {
        object
            .top_instance()
            .and_then(|id| self.instances.get(&id))
            .and_then(|instance| self.definitions.get(&instance.definition_id))
            .is_some_and(|definition| predicate(&definition.kind))
    }

    /// Whether a candidate satisfies the query's name filter in its
    /// matching mode: printed name, any name, or any name shared with the
    /// cards a reference resolves to.
    fn name_filter_matches(
        &self,
        definition: &crate::schema::CardDefinition,
        filter: &crate::expression::values::NameFilter,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        Ok(match &filter.mode {
            crate::expression::values::NameMatchMode::PrintedName => {
                definition.name.matches_printed_name(&filter.name)
            }
            crate::expression::values::NameMatchMode::AnyName => {
                definition.name.matches_any_name(&filter.name)
            }
            crate::expression::values::NameMatchMode::AnyNameOf(reference) => {
                let mut shares = false;
                for card in self.reference_cards(reference, scope)? {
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
                    shares = shares || definition.name.shares_any_name(&referenced_definition.name);
                }
                shares
            }
        })
    }

    /// Whether a candidate's printed cost satisfies the query's dynamic
    /// cost filter.
    ///
    /// The bound reads the referenced object's current characteristic at
    /// selection time (CR 4.6.2), while the candidate side stays the
    /// definition's printed cost (CR 1.5.4). A reference with no single
    /// live answer — a dissolved source, an unpopulated binding, or a
    /// multi-card group — fails the selection loudly instead of silently
    /// matching every candidate or none.
    fn dynamic_cost_filter_matches(
        &self,
        candidate_cost: u8,
        filter: &DynamicCostFilter,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        let mut bound_objects = self.resolve_value_reference(&filter.of, scope)?.into_iter();
        let bound_object = bound_objects.next().ok_or(GameStateError::UnsupportedValue(
            "a dynamic cost filter's reference must resolve to exactly one object",
        ))?;
        if bound_objects.next().is_some() {
            return Err(GameStateError::UnsupportedValue(
                "a dynamic cost filter's reference must resolve to exactly one object",
            ));
        }
        let bound = self.raw_characteristic_with(
            bound_object,
            filter.characteristic,
            scope.excluded,
            scope.depth + 1,
        )?;
        Ok(filter.op.holds(i64::from(candidate_cost), bound))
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
                crate::expression::values::StateFilter::ChallengedThisTurn => {
                    self.challenged_this_turn.contains(&object_id)
                }
            };
            if !holds {
                return Ok(false);
            }
        }
        if let Some(filter) = &query.at_location {
            if !self.at_location_matches(object_id, filter, scope)? {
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
    ///
    /// A source reference whose object has left play degrades to an empty
    /// set rather than erroring: trigger guards evaluate for dissolved
    /// sources by design (the provenance scan), and "another X" with the
    /// reference gone vacuously excludes nothing. Characteristic reads
    /// (`Stat`) still fail loudly — a number for a gone object is not
    /// answerable.
    pub(super) fn reference_cards(
        &self,
        reference: &ReferenceExpr,
        scope: &EvalScope<'_>,
    ) -> Result<BTreeSet<CardInstanceId>, GameStateError> {
        match reference {
            ReferenceExpr::Source | ReferenceExpr::ThisCard => {
                let Ok(object) = Self::resolve_reference(reference, scope) else {
                    return Ok(BTreeSet::new());
                };
                match self.objects.get(&object) {
                    Some(game_object) => Ok(game_object.top_instance().into_iter().collect()),
                    // The object dissolved (left play); its query
                    // membership is empty.
                    None => Ok(BTreeSet::new()),
                }
            }
            ReferenceExpr::Binding(name) | ReferenceExpr::PaidWith(name) => {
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

    /// "If the challenging character has 6 {S} or more": the filters read
    /// the card that caused the triggering event. Zone and owner are
    /// ignored; the card is read as it is at evaluation time, so a card
    /// that has left play fails loudly instead of answering from a stale
    /// copy.
    fn triggered_card_matches(
        &self,
        query: &CardQuery,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        let event_id = scope.triggering_event.ok_or(GameStateError::UnsupportedValue(
            "triggered-card predicate without a triggering event",
        ))?;
        let event = self
            .events
            .log
            .iter()
            .find(|event| event.id == event_id)
            .ok_or(GameStateError::UnknownEvent(event_id))?;
        let source = event
            .source
            .ok_or(GameStateError::UnsupportedValue("triggering event has no source card"))?;
        let object = self.objects.get(&source).ok_or(GameStateError::UnknownObject(source))?;
        let top = object
            .stack
            .top()
            .ok_or(GameStateError::UnsupportedValue("triggering card has no card face to read"))?;
        let mut filters = query.clone();
        filters.zone = Zone::Play;
        filters.owner = PlayerRef::Any;
        self.card_matches_query(top.instance_id, Some(source), &filters, scope)
    }

    /// "If it's the named card": the name bound by a name selection equals
    /// the printed name of the card the reference resolves to. Dual names
    /// match on any name.
    fn card_name_equals(
        &self,
        of: &ReferenceExpr,
        name: &BindingId,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        let context = scope.resolution_ctx()?;
        let bound = context.name_binding(name).ok_or(GameStateError::UnsupportedValue(
            "card-name comparison requires a bound chosen name",
        ))?;
        let mut cards = self.reference_cards(of, scope)?.into_iter();
        let Some(card) = cards.next() else {
            return Err(GameStateError::UnsupportedValue(
                "card-name comparison requires exactly one card",
            ));
        };
        if cards.next().is_some() {
            return Err(GameStateError::UnsupportedValue(
                "card-name comparison requires exactly one card",
            ));
        }
        let instance = self.instances.get(&card).ok_or(GameStateError::UnknownCard(card))?;
        let definition = self
            .definitions
            .get(&instance.definition_id)
            .ok_or_else(|| GameStateError::UnknownDefinition(instance.definition_id.clone()))?;
        Ok(definition.name.any_names().any(|candidate| candidate == bound))
    }

    /// The printed or last-known characteristic of the single card a named
    /// payment bound.
    ///
    /// "Gain lore equal to the discarded character's {L}" reads the paid
    /// card's definition: the card has left play, so a live characteristic
    /// read is unanswerable and the printed stat is the honest one. A
    /// payment that recorded what its cards were just before they left play
    /// (a bound banish, CR 6.7.7) answers from that record instead, so a
    /// strength that was modified in play compares as modified. A binding
    /// that holds not exactly one card, or a paid card without the requested
    /// characteristic, fails loudly instead of guessing.
    fn paid_card_characteristic(
        &self,
        name: &BindingId,
        characteristic: Characteristic,
        scope: &EvalScope<'_>,
    ) -> Result<i64, GameStateError> {
        let context = scope.resolution_ctx()?;
        let (cards, last_known) = match context.binding(name) {
            Some(Binding::Cards(cards)) => (cards, None),
            Some(Binding::PaidCards { cards, last_known }) => (cards, Some(last_known)),
            _ => {
                return Err(GameStateError::UnsupportedValue(
                    "a payment reference must resolve to the cards a named payment bound",
                ));
            }
        };
        if cards.len() != 1 {
            return Err(GameStateError::UnsupportedValue(
                "a characteristic read requires the payment binding to hold exactly one card",
            ));
        }
        let Some(&card) = cards.iter().next() else {
            return Err(GameStateError::UnsupportedValue(
                "a characteristic read requires the payment binding to hold exactly one card",
            ));
        };
        if let Some(record) = last_known {
            return record.get(&(card, characteristic)).copied().ok_or(
                GameStateError::UnsupportedValue(
                    "the paid card's last-known detail records no such characteristic",
                ),
            );
        }
        let instance = self.instances.get(&card).ok_or(GameStateError::UnknownCard(card))?;
        let definition = self
            .definitions
            .get(&instance.definition_id)
            .ok_or_else(|| GameStateError::UnknownDefinition(instance.definition_id.clone()))?;
        match (&definition.kind, characteristic) {
            (CardKind::Character { strength, .. }, Characteristic::Strength) => {
                Ok(i64::from(*strength))
            }
            (
                CardKind::Character { willpower, .. } | CardKind::Location { willpower, .. },
                Characteristic::Willpower,
            ) => Ok(i64::from(*willpower)),
            (
                CardKind::Character { lore, .. } | CardKind::Location { lore, .. },
                Characteristic::Lore,
            ) => Ok(i64::from(*lore)),
            _ => Err(GameStateError::UnsupportedValue(
                "the paid card's definition has no such printed characteristic",
            )),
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
            KindFilter::Location => matches!(definition.kind, CardKind::Location { .. }),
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

    /// Resolves a value reference to in-play objects: source identities
    /// resolve through the scope, and card bindings resolve through the
    /// resolution context, requiring every bound card to be in play.
    fn resolve_value_reference(
        &self,
        reference: &ReferenceExpr,
        scope: &EvalScope<'_>,
    ) -> Result<Vec<ObjectInstanceId>, GameStateError> {
        match reference {
            ReferenceExpr::Source | ReferenceExpr::ThisCard => {
                Ok(vec![Self::resolve_reference(reference, scope)?])
            }
            ReferenceExpr::Binding(name) => {
                let context = scope.resolution_ctx()?;
                let Some(Binding::Cards(cards)) = context.binding(name) else {
                    return Err(GameStateError::UnsupportedValue(
                        "reference must resolve to a bound card group",
                    ));
                };
                cards
                    .iter()
                    .map(|&card| {
                        self.object_for_instance(card).ok_or(GameStateError::UnsupportedValue(
                            "a bound-card reference requires every card to be in play",
                        ))
                    })
                    .collect()
            }
            _ => {
                Err(GameStateError::UnsupportedValue("reference not supported by the state engine"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use crate::expression::keyword::{Keyword, KeywordKind};
    use crate::expression::values::{
        BindingId, ComparisonOp, Duration, GroupFilter, GroupRef, NameMatchMode, PrintedCostFilter,
        StackPosition, StatFilter, StateFilter,
    };
    use crate::schema::{CardDefinition, CardKind, CardName, Ink, InkSet};
    use crate::state::context::{PerPlayerPart, ResolutionContext};
    use crate::state::player::Player;
    use crate::state::zone::Visibility;

    fn player_one() -> PlayerId {
        PlayerId::new(1)
    }

    fn player_two() -> PlayerId {
        PlayerId::new(2)
    }

    fn definition(id: &str, cost: u8, strength: i32, keywords: Vec<Keyword>) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: vec![],
            text: String::new(),
            keywords,
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn query(zone: Zone, filters: impl FnOnce(&mut CardQuery)) -> CardQuery {
        let mut query = CardQuery {
            zone,
            owner: PlayerRef::Any,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            keyword: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: None,
            dynamic_cost: None,
        };
        filters(&mut query);
        query
    }

    fn hand_card(state: &mut GameState, def: &CardDefinition, owner: PlayerId) -> CardInstanceId {
        state.add_definition(def.clone());
        let card = state.create_instance(def.id.clone(), owner).expect("create card");
        state.place_card(card, Zone::Hand, owner, Visibility::FaceDown, None).expect("deal card");
        card
    }

    fn play_card(
        state: &mut GameState,
        def: &CardDefinition,
        controller: PlayerId,
    ) -> (CardInstanceId, ObjectInstanceId) {
        state.add_definition(def.clone());
        let card = state.create_instance(def.id.clone(), controller).expect("create card");
        state
            .place_card(card, Zone::Play, controller, Visibility::FaceUp, Some(controller))
            .expect("play card");
        let object = state.object_for_instance(card).expect("in-play object");
        (card, object)
    }

    #[test]
    fn keyword_filters_read_grants_in_play_and_printed_keywords_outside() {
        let mut state = GameState::new(0, &[Player::new(player_one()), Player::new(player_two())])
            .expect("valid state");
        let hawk = definition("test-hawk", 3, 2, vec![Keyword::Rush]);
        let bear = definition("test-bear", 3, 2, vec![]);
        let (hawk_card, _hawk_object) = play_card(&mut state, &hawk, player_one());
        let (bear_card, bear_object) = play_card(&mut state, &bear, player_one());
        let hawk_in_hand = hand_card(&mut state, &hawk, player_one());
        let _bear_in_hand = hand_card(&mut state, &bear, player_one());

        // A granted keyword counts in play even without printed support.
        state
            .grant_keyword(bear_object, Keyword::Rush, None, Duration::ThisTurn, player_one(), None)
            .expect("grant rush");
        let in_play = state
            .matching_cards(
                &query(Zone::Play, |q| q.keyword = Some(KeywordKind::Rush)),
                &EvalScope::state_only(None, None, player_one()),
            )
            .expect("match");
        assert_eq!(in_play.len(), 2, "printed Rush and granted Rush both match");
        assert!(in_play.contains(&hawk_card));
        assert!(in_play.contains(&bear_card));

        // Outside play only printed keywords exist; grants never apply there.
        let in_hand = state
            .matching_cards(
                &query(Zone::Hand, |q| q.keyword = Some(KeywordKind::Rush)),
                &EvalScope::state_only(None, None, player_one()),
            )
            .expect("match");
        assert_eq!(in_hand, vec![hawk_in_hand]);
    }

    #[test]
    fn queries_reject_the_bag_and_stack_positions_outside_play() {
        let mut state = GameState::new(0, &[Player::new(player_one())]).expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let _card = hand_card(&mut state, &bear, player_one());
        let scope = EvalScope::state_only(None, None, player_one());

        assert!(matches!(
            state.matching_cards(&query(Zone::Bag, |_| {}), &scope),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.matching_cards(
                &query(Zone::Hand, |q| q.stack_position = Some(StackPosition::Top)),
                &scope
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));

        // A stack position is equally meaningless when filtering a bound group.
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("group").expect("valid id"), []);
        assert!(matches!(
            state.matching_cards(
                &query(Zone::Play, |q| {
                    q.filter_group = Some(BindingId::new("group").expect("valid id"));
                    q.stack_position = Some(StackPosition::Top);
                }),
                &EvalScope::state_only(None, None, player_one()).with_resolution(&context),
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn iterated_owner_queries_scope_to_the_iterated_player() {
        let mut state = GameState::new(0, &[Player::new(player_one()), Player::new(player_two())])
            .expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let mine = hand_card(&mut state, &bear, player_one());
        let theirs = hand_card(&mut state, &bear, player_two());

        let hand = query(Zone::Hand, |q| q.owner = PlayerRef::Iterated);
        let iterated = state
            .matching_cards(
                &hand,
                &EvalScope::state_only(None, None, player_one()).with_iterated(Some(player_two())),
            )
            .expect("match");
        assert_eq!(iterated, vec![theirs]);

        assert!(matches!(
            state.matching_cards(&hand, &EvalScope::state_only(None, None, player_one())),
            Err(GameStateError::UnsupportedValue(_))
        ));
        let _ = mine;
    }

    #[test]
    fn count_source_counts_bound_card_and_per_player_groups() {
        let mut state = GameState::new(0, &[Player::new(player_one()), Player::new(player_two())])
            .expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let first = hand_card(&mut state, &bear, player_one());
        let second = hand_card(&mut state, &bear, player_two());

        let mut context = ResolutionContext::new();
        let cards = BindingId::new("cards").expect("valid id");
        context.bind_cards(cards.clone(), [first, second]);
        let parts = BindingId::new("parts").expect("valid id");
        context.bind_per_player_group(
            parts.clone(),
            BTreeMap::from([
                (player_one(), PerPlayerPart::new()),
                (player_two(), PerPlayerPart::new()),
            ]),
        );
        let scalar = BindingId::new("scalar").expect("valid id");
        context.bind_value(scalar.clone(), 3);
        let players = BindingId::new("players").expect("valid id");
        context.bind_players(players.clone(), [player_one()]);
        let scope = EvalScope::state_only(None, None, player_one()).with_resolution(&context);

        let count_of = |group: GroupRef| {
            state.evaluate_value_with(
                &ValueExpr::Count(Box::new(CountSource::Group(Box::new(group)))),
                &scope,
            )
        };
        assert_eq!(count_of(GroupRef::Binding(cards)).expect("count cards"), 2);
        assert_eq!(
            count_of(GroupRef::Binding(parts)).expect("count parts"),
            2,
            "a per-player group counts its participating players"
        );
        assert!(matches!(
            count_of(GroupRef::Binding(scalar)),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            count_of(GroupRef::Binding(players)),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            count_of(GroupRef::Binding(BindingId::new("missing").expect("valid id"))),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            count_of(GroupRef::AllOpponents),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(count_of(GroupRef::AllPlayers), Err(GameStateError::UnsupportedValue(_))));
    }

    #[test]
    fn group_aggregations_project_costs_and_current_characteristics() {
        let mut state = GameState::new(0, &[Player::new(player_one()), Player::new(player_two())])
            .expect("valid state");
        let cheap = definition("test-cheap", 3, 2, vec![]);
        let dear = definition("test-dear", 5, 4, vec![]);
        let cheap_card = hand_card(&mut state, &cheap, player_one());
        let (dear_card, dear_object) = play_card(&mut state, &dear, player_one());
        // A continuous modifier proves the projection reads current values.
        state
            .add_modifier(
                dear_object,
                Characteristic::Strength,
                crate::state::modifier::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::modifier::AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                crate::state::modifier::ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");

        let mut context = ResolutionContext::new();
        let group = BindingId::new("group").expect("valid id");
        context.bind_cards(group.clone(), [cheap_card, dear_card]);
        let parts = BindingId::new("parts").expect("valid id");
        let mut player_parts = BTreeMap::new();
        let mut affected = PerPlayerPart::new();
        affected.cards.insert(dear_card);
        player_parts.insert(player_one(), affected);
        player_parts.insert(player_two(), PerPlayerPart { cards: BTreeSet::new(), value: 7 });
        context.bind_per_player_group(parts.clone(), player_parts);
        let scope = EvalScope::state_only(None, None, player_one()).with_resolution(&context);

        let aggregate = |projection: Projection, group: &BindingId| {
            state.evaluate_value_with(
                &ValueExpr::Sum { projection, group: Box::new(GroupRef::Binding(group.clone())) },
                &scope,
            )
        };
        assert_eq!(
            aggregate(Projection::Cost, &group).expect("sum costs"),
            8,
            "cost projects printed data wherever the card is"
        );
        assert_eq!(
            aggregate(Projection::Strength, &parts).expect("sum strengths"),
            13,
            "each affected card projects its current strength; a player affected by zero cards contributes its bound scalar"
        );
        assert_eq!(
            state
                .evaluate_value_with(
                    &ValueExpr::CountDistinct {
                        projection: Projection::Cost,
                        group: Box::new(GroupRef::Binding(group.clone()))
                    },
                    &scope
                )
                .expect("distinct costs"),
            2
        );

        // A stat projection requires the bound card to be in play.
        assert!(matches!(
            aggregate(Projection::Strength, &group),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            aggregate(Projection::Strength, &BindingId::new("missing").expect("valid id")),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.evaluate_value_with(
                &ValueExpr::Sum {
                    projection: Projection::Cost,
                    group: Box::new(GroupRef::AllOpponents)
                },
                &scope
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn state_and_stat_filters_combine_and_read_object_state() {
        let mut state = GameState::new(0, &[Player::new(player_one())]).expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let hawk = definition("test-hawk", 4, 3, vec![]);
        let (bear_card, bear_object) = play_card(&mut state, &bear, player_one());
        let (hawk_card, _) = play_card(&mut state, &hawk, player_one());
        state.objects.get_mut(&bear_object).expect("object").ready = false;
        state.objects.get_mut(&bear_object).expect("object").damage = 2;

        let scope = EvalScope::state_only(None, None, player_one());
        let exerted_and_weak = query(Zone::Play, |q| {
            q.state = Some(StateFilter::Exerted);
            q.stat = Some(StatFilter {
                characteristic: Characteristic::Strength,
                op: ComparisonOp::Less,
                value: Box::new(ValueExpr::Fixed(5)),
            });
        });
        assert_eq!(
            state.matching_cards(&exerted_and_weak, &scope).expect("match"),
            vec![bear_card],
            "both the state and the stat filter must hold"
        );

        let undamaged = query(Zone::Play, |q| q.state = Some(StateFilter::Undamaged));
        assert_eq!(state.matching_cards(&undamaged, &scope).expect("match"), vec![hawk_card]);

        let damaged = query(Zone::Play, |q| q.state = Some(StateFilter::Damaged));
        assert_eq!(state.matching_cards(&damaged, &scope).expect("match"), vec![bear_card]);

        let strong = query(Zone::Play, |q| {
            q.stat = Some(StatFilter {
                characteristic: Characteristic::Strength,
                op: ComparisonOp::GreaterOrEqual,
                value: Box::new(ValueExpr::Fixed(3)),
            });
        });
        assert_eq!(state.matching_cards(&strong, &scope).expect("match"), vec![hawk_card]);

        // State and stat filters cannot reach a card outside play.
        let card_in_hand = hand_card(&mut state, &bear, player_one());
        let hand_state_query = query(Zone::Hand, |q| q.state = Some(StateFilter::Ready));
        assert!(matches!(
            state.matching_cards(&hand_state_query, &scope),
            Err(GameStateError::UnsupportedValue(_))
        ));
        let _ = card_in_hand;
    }

    #[test]
    fn printed_cost_and_name_filters_read_the_definition() {
        let mut state = GameState::new(0, &[Player::new(player_one())]).expect("valid state");
        let cheap = definition("test-cheap", 2, 2, vec![]);
        let dear = definition("test-dear", 5, 2, vec![]);
        let cheap_card = hand_card(&mut state, &cheap, player_one());
        let dear_card = hand_card(&mut state, &dear, player_one());
        let scope = EvalScope::state_only(None, None, player_one());

        let affordable = query(Zone::Hand, |q| {
            q.cost = Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 2 });
        });
        assert_eq!(
            state.matching_cards(&affordable, &scope).expect("match"),
            vec![cheap_card],
            "cost filters read printed data, never payment modifiers"
        );

        let named = query(Zone::Hand, |q| {
            q.name = Some(crate::expression::values::NameFilter {
                name: "test-dear".to_owned(),
                mode: NameMatchMode::PrintedName,
            });
        });
        assert_eq!(state.matching_cards(&named, &scope).expect("match"), vec![dear_card]);

        // A group-membership filter reads the bound card set, in either direction.
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("group").expect("valid id"), [cheap_card]);
        let scope_with_context =
            EvalScope::state_only(None, None, player_one()).with_resolution(&context);
        let member = query(Zone::Hand, |q| {
            q.group = Some(GroupFilter {
                group: BindingId::new("group").expect("valid id"),
                require_member: true,
            });
        });
        assert_eq!(
            state.matching_cards(&member, &scope_with_context).expect("match"),
            vec![cheap_card]
        );
        let outsider = query(Zone::Hand, |q| {
            q.group = Some(GroupFilter {
                group: BindingId::new("group").expect("valid id"),
                require_member: false,
            });
        });
        assert_eq!(
            state.matching_cards(&outsider, &scope_with_context).expect("match"),
            vec![dear_card]
        );
    }

    #[test]
    fn stat_reads_a_bound_characters_current_characteristic() {
        let mut state = GameState::new(0, &[Player::new(player_one()), Player::new(player_two())])
            .expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let hawk = definition("test-hawk", 4, 3, vec![]);
        let (bear_card, bear_object) = play_card(&mut state, &bear, player_one());
        let (hawk_card, _hawk_object) = play_card(&mut state, &hawk, player_one());
        // A continuous modifier proves the read answers the current
        // effective value, not the printed stat (CR 4.6.2).
        state
            .add_modifier(
                bear_object,
                Characteristic::Lore,
                crate::state::modifier::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::modifier::AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                crate::state::modifier::ApplicationMode::AppliedAtResolution,
                None,
                player_one(),
            )
            .expect("add modifier");

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid id"), [bear_card]);
        context.bind_cards(BindingId::new("other").expect("valid id"), [hawk_card]);
        let scope = EvalScope::state_only(None, None, player_one()).with_resolution(&context);
        let stat = |name: &str, characteristic: Characteristic| ValueExpr::Stat {
            characteristic,
            of: Box::new(ReferenceExpr::Binding(BindingId::new(name).expect("valid id"))),
        };

        assert_eq!(
            state
                .evaluate_value_with(&stat("chosen", Characteristic::Lore), &scope)
                .expect("read bound lore"),
            3,
            "the chosen character's current lore: printed 1 plus the +2 modifier"
        );
        assert_eq!(
            state
                .evaluate_value_with(&stat("other", Characteristic::Lore), &scope)
                .expect("read the other character's lore"),
            1,
            "the read follows the binding, so the untouched character answers its own lore"
        );
        assert_eq!(
            state
                .evaluate_value_with(&stat("chosen", Characteristic::Strength), &scope)
                .expect("read bound strength"),
            2,
            "an unmodified characteristic still reads its printed value"
        );
    }

    #[test]
    fn stat_of_an_unresolvable_binding_fails_loudly() {
        let mut state = GameState::new(0, &[Player::new(player_one())]).expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let hawk = definition("test-hawk", 4, 3, vec![]);
        let (bear_card, bear_object) = play_card(&mut state, &bear, player_one());
        let (hawk_card, _hawk_object) = play_card(&mut state, &hawk, player_one());

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid id"), [bear_card]);
        context.bind_cards(BindingId::new("empty").expect("valid id"), []);
        context.bind_cards(BindingId::new("pair").expect("valid id"), [bear_card, hawk_card]);
        context.bind_value(BindingId::new("scalar").expect("valid id"), 3);
        let scope = EvalScope::state_only(None, None, player_one()).with_resolution(&context);
        let stat_of = |name: &str| ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(ReferenceExpr::Binding(BindingId::new(name).expect("valid id"))),
        };

        // The chosen character is still in play: the read succeeds.
        state.evaluate_value_with(&stat_of("chosen"), &scope).expect("a live binding reads");

        // The chosen character dissolves: no live answer remains.
        state
            .apply_command(&crate::state::events::Command::MoveObject {
                object_id: bear_object,
                destination: Zone::Discard,
                destination_owner: player_one(),
                visibility: Visibility::FaceUp,
            })
            .expect("banish the chosen character");
        assert!(
            matches!(
                state.evaluate_value_with(&stat_of("chosen"), &scope),
                Err(GameStateError::UnsupportedValue(_))
            ),
            "a dissolved object has no live characteristic to read"
        );
        assert!(
            matches!(
                state.evaluate_value_with(&stat_of("empty"), &scope),
                Err(GameStateError::UnsupportedValue(_))
            ),
            "an empty binding has no single answer"
        );
        assert!(
            matches!(
                state.evaluate_value_with(&stat_of("pair"), &scope),
                Err(GameStateError::UnsupportedValue(_))
            ),
            "a multi-card binding has no single answer"
        );
        assert!(
            matches!(
                state.evaluate_value_with(&stat_of("scalar"), &scope),
                Err(GameStateError::UnsupportedValue(_))
            ),
            "a value binding is not a card group"
        );
        assert!(
            matches!(
                state.evaluate_value_with(&stat_of("missing"), &scope),
                Err(GameStateError::UnsupportedValue(_))
            ),
            "an unpopulated binding name has no answer"
        );
    }

    #[test]
    fn stat_of_source_and_this_card_keep_their_live_reads() {
        let mut state = GameState::new(0, &[Player::new(player_one()), Player::new(player_two())])
            .expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let hawk = definition("test-hawk", 4, 3, vec![]);
        let (_bear_card, bear_object) = play_card(&mut state, &bear, player_one());
        let (_hawk_card, hawk_object) = play_card(&mut state, &hawk, player_one());
        state
            .add_modifier(
                bear_object,
                Characteristic::Strength,
                crate::state::modifier::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::modifier::AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                crate::state::modifier::ApplicationMode::AppliedAtResolution,
                None,
                player_one(),
            )
            .expect("add modifier");

        let scope = EvalScope::state_only(Some(bear_object), Some(hawk_object), player_one());
        let stat_of = |reference: ReferenceExpr| ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(reference),
        };
        assert_eq!(
            state
                .evaluate_value_with(&stat_of(ReferenceExpr::Source), &scope)
                .expect("read source strength"),
            4,
            "the source read is live: printed 2 plus the +2 modifier"
        );
        assert_eq!(
            state
                .evaluate_value_with(&stat_of(ReferenceExpr::ThisCard), &scope)
                .expect("read this-card strength"),
            3,
            "the this-card read answers the target object"
        );

        // A dissolved source keeps failing loudly, as before.
        state
            .apply_command(&crate::state::events::Command::MoveObject {
                object_id: bear_object,
                destination: Zone::Discard,
                destination_owner: player_one(),
                visibility: Visibility::FaceUp,
            })
            .expect("banish the source");
        assert!(matches!(
            state.evaluate_value_with(&stat_of(ReferenceExpr::Source), &scope),
            Err(GameStateError::UnknownObject(_))
        ));
    }

    #[test]
    fn stat_of_paidwith_keeps_its_historical_read() {
        let mut state = GameState::new(0, &[Player::new(player_one())]).expect("valid state");
        let bear = definition("test-bear", 3, 2, vec![]);
        let (bear_card, bear_object) = play_card(&mut state, &bear, player_one());
        // The payment moved the card out of play, so a live read is
        // unanswerable; the payment recorded what the card was.
        state
            .apply_command(&crate::state::events::Command::MoveObject {
                object_id: bear_object,
                destination: Zone::Discard,
                destination_owner: player_one(),
                visibility: Visibility::FaceUp,
            })
            .expect("pay the character away");

        let paid = BindingId::new("paid").expect("valid id");
        let mut context = ResolutionContext::new();
        context.bind_paid_cards(
            paid.clone(),
            [bear_card],
            BTreeMap::from([((bear_card, Characteristic::Strength), 7)]),
        );
        let scope = EvalScope::state_only(None, None, player_one()).with_resolution(&context);
        let paid_stat = ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(ReferenceExpr::PaidWith(paid)),
        };
        assert_eq!(
            state
                .evaluate_value_with(&paid_stat, &scope)
                .expect("read the paid card's last-known strength"),
            7,
            "a recording payment answers from its last-known record, modifiers included"
        );

        // A payment binding without a record answers from the printed
        // definition, which the instance keeps.
        let printed = BindingId::new("printed").expect("valid id");
        let mut plain = ResolutionContext::new();
        plain.bind_cards(printed.clone(), [bear_card]);
        let plain_scope = EvalScope::state_only(None, None, player_one()).with_resolution(&plain);
        let printed_stat = ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(ReferenceExpr::PaidWith(printed)),
        };
        assert_eq!(
            state
                .evaluate_value_with(&printed_stat, &plain_scope)
                .expect("read the paid card's printed strength"),
            2,
            "a plain payment answers from the printed definition even after the card left play"
        );
    }
}
