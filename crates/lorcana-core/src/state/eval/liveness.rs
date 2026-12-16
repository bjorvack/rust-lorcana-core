//! Duration liveness for modifiers, rule modifiers, keyword grants, and events.

use crate::expression::keyword::{Keyword, KeywordKind};
use crate::expression::values::{Duration, EventKind, EventQuery, PaymentKind, PlayerRef};

use crate::state::game::{GameState, GameStateError, TurnPhase};
use crate::state::id::{ObjectInstanceId, PlayerId};
use crate::state::keyword::KeywordGrant;
use crate::state::modifier::{Modifier, RuleModifier};

use super::EvalScope;

impl GameState {
    pub(crate) fn is_modifier_active(&self, modifier: &Modifier) -> Result<bool, GameStateError> {
        self.is_modifier_active_at(modifier, 0)
    }

    pub(crate) fn is_modifier_active_at(
        &self,
        modifier: &Modifier,
        depth: usize,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            // Active through the whole turn, including end-of-turn triggers;
            // removal happens at the turn boundary per CR 3.4.
            Duration::ThisTurn => Ok(modifier.generation_turn == self.turn.number),
            Duration::IndefiniteWhileSourceInPlay => Ok(match modifier.source {
                Some(effect_id) => match self.durations.generated.get(&effect_id) {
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
                    .and_then(|s| self.durations.generated.get(&s))
                    .and_then(|e| e.source);
                let controller = modifier
                    .source
                    .and_then(|s| self.durations.generated.get(&s))
                    .map_or(self.players.active(), |e| e.controller);
                let excluded = [modifier.id];
                let scope = EvalScope::state_only(source_object, Some(modifier.target), controller)
                    .with_excluded(&excluded)
                    .with_depth(depth);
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
            Duration::DuringNextTurnOfTargetController => {
                let target = self
                    .objects
                    .get(&modifier.target)
                    .ok_or(GameStateError::UnknownObject(modifier.target))?
                    .controller;
                Ok(self.turn.number == self.next_turn_of(target, modifier.generation_turn)?)
            }
            Duration::UntilEvent(query) => {
                // Only events strictly after the modifier's creation can end
                // it; the generating event itself happened before creation.
                let watermark = match modifier.generation_event {
                    Some(event_id) => {
                        self.events.log.iter().find(|event| event.id == event_id).map_or(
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
            Duration::DuringNextTurnOfTargetController => {
                let target = self
                    .objects
                    .get(&modifier.target)
                    .ok_or(GameStateError::UnknownObject(modifier.target))?
                    .controller;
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

    /// Whether a rule modifier currently applies. Duration semantics match
    /// generated characteristic modifiers; the rule modifier itself is a
    /// monotonic prevention rather than a numeric value.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_rule_modifier_active(
        &self,
        modifier: &RuleModifier,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            Duration::IndefiniteWhileSourceInPlay => Ok(match modifier.source {
                Some(effect_id) => match self.durations.generated.get(&effect_id) {
                    Some(effect) => match effect.source {
                        Some(object_id) => self.objects.contains_key(&object_id),
                        None => true,
                    },
                    None => false,
                },
                None => true,
            }),
            Duration::ThisTurn => Ok(modifier.generation_turn == self.turn.number),
            Duration::While(condition) => {
                let scope = EvalScope::state_only(None, Some(modifier.target), modifier.controller);
                self.evaluate_condition_with(condition, &scope)
            }
            Duration::UntilStartOfNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                let next = self.next_turn_of(target, modifier.generation_turn)?;
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                Ok(self.turn.number == self.next_turn_of(target, modifier.generation_turn)?)
            }
            Duration::DuringNextTurnOfTargetController => {
                let target = self
                    .objects
                    .get(&modifier.target)
                    .ok_or(GameStateError::UnknownObject(modifier.target))?
                    .controller;
                Ok(self.turn.number == self.next_turn_of(target, modifier.generation_turn)?)
            }
            Duration::UntilEvent(query) => {
                let watermark = match modifier.generation_event {
                    Some(event_id) => {
                        self.events.log.iter().find(|event| event.id == event_id).map_or(
                            (modifier.generation_turn, modifier.generation_sequence),
                            |event| (event.turn_number, event.sequence),
                        )
                    }
                    None => (modifier.generation_turn, modifier.generation_sequence),
                };
                Ok(!self.event_occurs_after(query, modifier.controller, watermark)?)
            }
            Duration::UntilConsumed => Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for rule modifiers",
            )),
        }
    }

    /// Whether a rule modifier's duration has ended, distinct from whether
    /// it currently applies before a `DuringNextTurn` window begins.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_rule_modifier_expired(
        &self,
        modifier: &RuleModifier,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            Duration::ThisTurn => Ok(modifier.generation_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(*player_ref, modifier.controller)?;
                Ok(self.turn.number > self.next_turn_of(target, modifier.generation_turn)?)
            }
            Duration::DuringNextTurnOfTargetController => {
                let target = self
                    .objects
                    .get(&modifier.target)
                    .ok_or(GameStateError::UnknownObject(modifier.target))?
                    .controller;
                Ok(self.turn.number > self.next_turn_of(target, modifier.generation_turn)?)
            }
            Duration::IndefiniteWhileSourceInPlay
            | Duration::While(_)
            | Duration::UntilStartOfNextTurn(_)
            | Duration::UntilEvent(_) => Ok(!self.is_rule_modifier_active(modifier)?),
            Duration::UntilConsumed => Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for rule modifiers",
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
            Duration::DuringNextTurnOfTargetController => {
                let target = self
                    .objects
                    .get(&grant.target)
                    .ok_or(GameStateError::UnknownObject(grant.target))?
                    .controller;
                Ok(self.turn.number == self.next_turn_of(target, grant.created_turn)?)
            }
            Duration::UntilEvent(query) => {
                // Only events strictly after the grant's creation can end
                // it; the generating event itself happened before creation.
                let watermark = match grant.generation_event {
                    Some(event_id) => self
                        .events
                        .log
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
            Duration::DuringNextTurnOfTargetController => {
                let target = self
                    .objects
                    .get(&grant.target)
                    .ok_or(GameStateError::UnknownObject(grant.target))?
                    .controller;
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
        for grant in self.modifier_registry.keyword_grants.values() {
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
        self.has_keyword_at(object, kind, 0)
    }

    /// Depth-capped keyword evaluation. A keyword filter in a static's
    /// target query re-enters this function — "grant X to characters with
    /// Y" while another static grants Y to characters with X — so the same
    /// cycle philosophy as characteristic evaluation applies: acyclic
    /// cross-static chains evaluate normally, cyclic encodings fail loudly
    /// instead of recursing forever or silently dropping the filter.
    pub(super) fn has_keyword_at(
        &self,
        object: ObjectInstanceId,
        kind: KeywordKind,
        depth: usize,
    ) -> Result<bool, GameStateError> {
        if depth >= 64 {
            return Err(GameStateError::UnsupportedValue(
                "keyword evaluation depth exceeded: cyclic static keyword dependency",
            ));
        }
        if self
            .definition_of_object(object)
            .is_some_and(|definition| definition.keywords.iter().any(|k| k.kind() == kind))
        {
            return Ok(true);
        }
        for grant in self.modifier_registry.keyword_grants.values() {
            if grant.target == object
                && grant.keyword.kind() == kind
                && self.is_keyword_grant_active(grant)?
            {
                return Ok(true);
            }
        }
        Ok(!self.static_keyword_instances(object, kind, depth)?.is_empty())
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
        for grant in self.modifier_registry.keyword_grants.values() {
            if grant.target != object || !self.is_keyword_grant_active(grant)? {
                continue;
            }
            if let Keyword::Challenger(amount) = &grant.keyword {
                total = total.saturating_add(*amount);
            }
        }
        for keyword in self.static_keyword_instances(object, KeywordKind::Challenger, 0)? {
            if let Keyword::Challenger(amount) = keyword {
                total = total.saturating_add(*amount);
            }
        }
        Ok(total)
    }

    pub(super) fn count_events(
        &self,
        query: &EventQuery,
        controller: PlayerId,
    ) -> Result<i64, GameStateError> {
        let mut count: i64 = 0;
        for event in &self.events.log {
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
        event: &crate::state::events::EventRecord,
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

    pub(super) fn event_matches(
        &self,
        query: &EventQuery,
        controller: PlayerId,
    ) -> Result<bool, GameStateError> {
        self.count_events(query, controller).map(|count| count > 0)
    }
}
