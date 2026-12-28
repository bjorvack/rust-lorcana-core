//! Duration liveness for modifiers, rule modifiers, keyword grants, and events.

use std::collections::BTreeSet;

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
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
                let next = self.next_turn_of(target, modifier.generation_turn)?;
                // The effect ends during the Start-of-Turn Phase of the
                // referenced player's next turn (CR 3.2.1.3); at phase
                // granularity it stays active through that phase.
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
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
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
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
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
                let next = self.next_turn_of(target, modifier.generation_turn)?;
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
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
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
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

    /// Whether a permission modifier currently applies. Duration semantics
    /// match rule modifiers; a permission is the grant-side counterpart of
    /// a prevention.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_permission_modifier_active(
        &self,
        modifier: &crate::state::modifier::PermissionModifier,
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
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
                let next = self.next_turn_of(target, modifier.generation_turn)?;
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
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
                "duration requires consumption tracking not modeled for permission modifiers",
            )),
        }
    }

    /// Whether a permission modifier's duration has ended.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_permission_modifier_expired(
        &self,
        modifier: &crate::state::modifier::PermissionModifier,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            Duration::ThisTurn => Ok(modifier.generation_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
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
            | Duration::UntilEvent(_) => Ok(!self.is_permission_modifier_active(modifier)?),
            Duration::UntilConsumed => Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for permission modifiers",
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
                let target = self.resolve_duration_player(player_ref, grant.controller)?;
                let next = self.next_turn_of(target, grant.created_turn)?;
                // The grant ends during the Start-of-Turn Phase of the
                // referenced player's next turn (CR 3.2.1.3); at phase
                // granularity it stays active through that phase.
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, grant.controller)?;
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
                let target = self.resolve_duration_player(player_ref, grant.controller)?;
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

    /// The keyword families active on `object` from effects: granted
    /// instances and continuous statics, deduplicated and in family order.
    /// Configured keywords on the card definition are not included, so a
    /// view can report the printed and granted sets side by side.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a grant duration or static target
    /// cannot be evaluated.
    pub fn effect_keyword_families(
        &self,
        object: ObjectInstanceId,
    ) -> Result<Vec<KeywordKind>, GameStateError> {
        let mut granted = BTreeSet::new();
        for grant in self.active_keyword_grants(object)? {
            granted.insert(grant.keyword.kind());
        }
        for kind in KeywordKind::ALL {
            if !self.static_keyword_instances(object, kind, 0)?.is_empty() {
                granted.insert(kind);
            }
        }
        Ok(granted.into_iter().collect())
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

    /// The total Resist on `object`: every active instance contributes its
    /// own reduction (CR 8.8.1; CR 8.1.2 valued keywords stack).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a grant duration cannot be evaluated.
    pub fn resist_total(&self, object: ObjectInstanceId) -> Result<i32, GameStateError> {
        let mut total: i32 = 0;
        if let Some(definition) = self.definition_of_object(object) {
            for keyword in &definition.keywords {
                if let Keyword::Resist(amount) = keyword {
                    total = total.saturating_add(*amount);
                }
            }
        }
        for grant in self.modifier_registry.keyword_grants.values() {
            if grant.target != object || !self.is_keyword_grant_active(grant)? {
                continue;
            }
            if let Keyword::Resist(amount) = &grant.keyword {
                total = total.saturating_add(*amount);
            }
        }
        for keyword in self.static_keyword_instances(object, KeywordKind::Resist, 0)? {
            if let Keyword::Resist(amount) = keyword {
                total = total.saturating_add(*amount);
            }
        }
        Ok(total)
    }

    pub(super) fn count_events(
        &self,
        query: &EventQuery,
        scope: &EvalScope<'_>,
    ) -> Result<i64, GameStateError> {
        // "If no OTHER character has quested this turn": the query's
        // exclusion reference names the cards whose own events do not
        // count. Only value positions carry an evaluation scope, so the
        // exclusion resolves here and nowhere else.
        let excluded = self.event_query_exclusions(query, scope)?;
        let mut count: i64 = 0;
        for event in &self.events.log {
            if !self.event_satisfies(event, query, scope.controller)? {
                continue;
            }
            if let Some(exclusions) = &excluded {
                if event.source.is_some_and(|source| exclusions.contains(&source)) {
                    continue;
                }
            }
            count += 1;
        }
        Ok(count)
    }

    /// The source objects an event query excludes, resolved from its
    /// exclusion reference. Each resolved card contributes its in-play
    /// object; cards that are not in play exclude nothing.
    fn event_query_exclusions(
        &self,
        query: &EventQuery,
        scope: &EvalScope<'_>,
    ) -> Result<Option<BTreeSet<ObjectInstanceId>>, GameStateError> {
        let EventQuery::CountEvents { except: Some(reference), .. } = query else {
            return Ok(None);
        };
        let cards = self.reference_cards(reference, scope)?;
        let mut sources = BTreeSet::new();
        for card in cards {
            if let Some(object) = self.object_for_instance(card) {
                sources.insert(object);
            }
        }
        Ok(Some(sources))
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
            EventQuery::CountEvents { kind, owner, this_turn, .. } => {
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
                    PlayerRef::Iterated | PlayerRef::OwnerOf(_) => {
                        Err(GameStateError::UnsupportedValue(
                            "player reference not supported in event query",
                        ))
                    }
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
            EventQuery::CountKindPlayedThisTurn { kind } => {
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
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        self.count_events(query, scope).map(|count| count > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::ability::Permission;
    use crate::expression::values::{Characteristic, ValueExpr, Zone};
    use crate::schema::{CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::events::Command;
    use crate::state::id::{CardInstanceId, EffectInstanceId, ModifierId};
    use crate::state::modifier::{AmountTiming, ApplicationMode, ModifierOperation};
    use crate::state::player::Player;
    use crate::state::zone::Visibility;

    fn player_one() -> PlayerId {
        PlayerId::new(1)
    }

    fn player_two() -> PlayerId {
        PlayerId::new(2)
    }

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
            deck_copy_limit: None,
        }
    }

    fn two_player_state() -> GameState {
        GameState::new(0, &[Player::new(player_one()), Player::new(player_two())])
            .expect("valid state")
    }

    /// Creates a character for `controller` in play, returning the object id.
    fn character_in_play(
        state: &mut GameState,
        id: &str,
        controller: PlayerId,
    ) -> ObjectInstanceId {
        let definition = character_definition(id, 3, 3);
        state.add_definition(definition.clone());
        let card: CardInstanceId =
            state.create_instance(definition.id, controller).expect("create card");
        state
            .place_card(card, Zone::Play, controller, Visibility::FaceUp, Some(controller))
            .expect("place card");
        state.object_for_instance(card).expect("in-play object")
    }

    /// Moves an in-play object to its owner's discard, ending its presence.
    fn banish(state: &mut GameState, object: ObjectInstanceId) {
        state
            .apply_command(&Command::MoveObject {
                object_id: object,
                destination: Zone::Discard,
                destination_owner: player_one(),
                visibility: Visibility::FaceUp,
            })
            .expect("banish object");
    }

    fn strength_boost(
        target: ObjectInstanceId,
        source: Option<EffectInstanceId>,
        duration: Duration,
    ) -> Modifier {
        Modifier {
            id: ModifierId::new(9001),
            target,
            characteristic: Characteristic::Strength,
            operation: ModifierOperation::Add,
            amount: ValueExpr::Fixed(2),
            resolved_amount: None,
            timing: AmountTiming::Continuous,
            source,
            duration,
            application_mode: ApplicationMode::AppliedAtResolution,
            generation_event: None,
            controller: player_one(),
            generation_turn: 1,
            generation_sequence: 0,
        }
    }

    #[test]
    fn indefinite_characteristic_modifier_dies_with_its_source_object() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());
        let source = character_in_play(&mut state, "test-source", player_one());
        let effect = state
            .create_generated_effect(
                Some(source),
                player_one(),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                None,
            )
            .expect("generated effect");
        let id = state
            .add_modifier(
                target,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                Some(effect),
                Duration::IndefiniteWhileSourceInPlay,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");
        let modifier = state.modifier_registry.characteristic.get(&id).cloned().expect("stored");

        assert!(state.is_modifier_active(&modifier).expect("evaluated"));
        assert!(!state.is_modifier_expired(&modifier).expect("evaluated"));

        banish(&mut state, source);
        assert!(
            !state.is_modifier_active(&modifier).expect("evaluated"),
            "the modifier stops applying once its source object leaves play"
        );
        assert!(
            state.is_modifier_expired(&modifier).expect("evaluated"),
            "a dead source ends the duration"
        );
    }

    #[test]
    fn indefinite_modifier_without_a_source_outlives_objects_and_missing_effects_do_not_apply() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());

        // A generated effect with no source object keeps its modifiers alive.
        let floating = state
            .create_generated_effect(
                None,
                player_one(),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                None,
            )
            .expect("generated effect");
        let sourceless =
            strength_boost(target, Some(floating), Duration::IndefiniteWhileSourceInPlay);
        assert!(state.is_modifier_active(&sourceless).expect("evaluated"));

        // A dangling effect reference cannot resolve a source, so the
        // defensive arm reports the modifier as inactive and expired.
        let dangling = strength_boost(
            target,
            Some(EffectInstanceId::new(999)),
            Duration::IndefiniteWhileSourceInPlay,
        );
        assert!(!state.is_modifier_active(&dangling).expect("evaluated"));
        assert!(state.is_modifier_expired(&dangling).expect("evaluated"));
    }

    #[test]
    fn indefinite_rule_modifier_dies_with_its_source_object() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());
        let source = character_in_play(&mut state, "test-source", player_one());
        let effect = state
            .create_generated_effect(
                Some(source),
                player_one(),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                None,
            )
            .expect("generated effect");
        let id = state
            .add_rule_modifier(
                target,
                Permission::Quest,
                Some(effect),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                PlayerId::new(1),
                None,
            )
            .expect("add rule modifier");
        let modifier = state.modifier_registry.rule.get(&id).cloned().expect("stored");
        assert!(state.rule_modifier_prevents(target, Permission::Quest).expect("evaluated"));

        banish(&mut state, source);
        assert!(
            !state.rule_modifier_prevents(target, Permission::Quest).expect("evaluated"),
            "prevention ends when the source object leaves play"
        );
        assert!(state.is_rule_modifier_expired(&modifier).expect("evaluated"));

        // A rule modifier with no source outlives every object.
        state
            .add_rule_modifier(
                target,
                Permission::Challenge,
                None,
                Duration::IndefiniteWhileSourceInPlay,
                None,
                PlayerId::new(1),
                None,
            )
            .expect("add sourceless rule modifier");
        assert!(state.rule_modifier_prevents(target, Permission::Challenge).expect("evaluated"));
    }

    #[test]
    fn indefinite_keyword_grant_dies_with_its_source_object() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());
        let source = character_in_play(&mut state, "test-source", player_one());
        state
            .grant_keyword(
                target,
                Keyword::Evasive,
                Some(source),
                Duration::IndefiniteWhileSourceInPlay,
                player_one(),
                None,
            )
            .expect("grant keyword");
        assert!(state.has_keyword(target, KeywordKind::Evasive).expect("evaluated"));

        banish(&mut state, source);
        assert!(
            !state.has_keyword(target, KeywordKind::Evasive).expect("evaluated"),
            "the grant stops applying once its source object leaves play"
        );

        let dangling = KeywordGrant {
            id: crate::state::id::KeywordGrantId::new(9002),
            target,
            keyword: Keyword::Evasive,
            source: Some(ObjectInstanceId::new(999)),
            duration: Duration::IndefiniteWhileSourceInPlay,
            controller: player_one(),
            created_turn: 1,
            created_sequence: 0,
            generation_event: None,
        };
        assert!(!state.is_keyword_grant_active(&dangling).expect("evaluated"));
        assert!(state.is_keyword_grant_expired(&dangling).expect("evaluated"));

        // A grant with no source object outlives every object.
        state
            .grant_keyword(
                target,
                Keyword::Rush,
                None,
                Duration::IndefiniteWhileSourceInPlay,
                player_one(),
                None,
            )
            .expect("grant sourceless keyword");
        assert!(state.has_keyword(target, KeywordKind::Rush).expect("evaluated"));
    }

    #[test]
    fn until_start_of_next_turn_rule_modifier_covers_the_referenced_start_phase() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());
        state
            .add_rule_modifier(
                target,
                Permission::Challenge,
                None,
                Duration::UntilStartOfNextTurn(PlayerRef::Opponent),
                None,
                PlayerId::new(1),
                None,
            )
            .expect("add rule modifier");
        assert!(state.rule_modifier_prevents(target, Permission::Challenge).expect("evaluated"));

        // The opponent of the controller takes turn 2; the prevention holds
        // through its Start-of-Turn Phase (CR 3.2.1.3) and then ends.
        state.advance_turn().expect("turn 2");
        assert_eq!(state.turn.phase, TurnPhase::StartOfTurn);
        assert!(state.rule_modifier_prevents(target, Permission::Challenge).expect("evaluated"));

        state.begin_main_phase().expect("turn 2 main");
        assert!(!state.rule_modifier_prevents(target, Permission::Challenge).expect("evaluated"));
    }

    #[test]
    fn until_start_of_next_turn_keyword_grant_covers_the_referenced_start_phase() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());
        state
            .grant_keyword(
                target,
                Keyword::Rush,
                None,
                Duration::UntilStartOfNextTurn(PlayerRef::Opponent),
                player_one(),
                None,
            )
            .expect("grant keyword");
        assert!(state.has_keyword(target, KeywordKind::Rush).expect("evaluated"));

        state.advance_turn().expect("turn 2");
        assert!(state.has_keyword(target, KeywordKind::Rush).expect("evaluated"));

        state.begin_main_phase().expect("turn 2 main");
        assert!(!state.has_keyword(target, KeywordKind::Rush).expect("evaluated"));
        let grant = state.modifier_registry.keyword_grants.values().next().cloned().expect("grant");
        assert!(state.is_keyword_grant_expired(&grant).expect("evaluated"));
    }

    #[test]
    fn during_next_turn_of_target_controller_modifier_waits_without_ending() {
        let mut state = two_player_state();
        // The target is controlled by player 1, so the window opens on turn 3.
        let target = character_in_play(&mut state, "test-target", player_one());
        let modifier = strength_boost(target, None, Duration::DuringNextTurnOfTargetController);

        assert!(!state.is_modifier_active(&modifier).expect("evaluated"));
        assert!(
            !state.is_modifier_expired(&modifier).expect("evaluated"),
            "before its window a DuringNextTurn modifier has not ended"
        );

        state.advance_turn().expect("turn 2");
        assert!(!state.is_modifier_active(&modifier).expect("evaluated"));
        assert!(!state.is_modifier_expired(&modifier).expect("evaluated"));

        state.advance_turn().expect("turn 3");
        assert!(state.is_modifier_active(&modifier).expect("evaluated"));
        assert!(!state.is_modifier_expired(&modifier).expect("evaluated"));

        state.advance_turn().expect("turn 4");
        assert!(state.is_modifier_expired(&modifier).expect("evaluated"));
    }

    #[test]
    fn during_next_turn_of_target_controller_windows_cover_rule_modifiers_and_keyword_grants() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());
        state
            .add_rule_modifier(
                target,
                Permission::Quest,
                None,
                Duration::DuringNextTurnOfTargetController,
                None,
                PlayerId::new(1),
                None,
            )
            .expect("add rule modifier");
        state
            .grant_keyword(
                target,
                Keyword::Evasive,
                None,
                Duration::DuringNextTurnOfTargetController,
                player_one(),
                None,
            )
            .expect("grant keyword");

        state.advance_turn().expect("turn 2");
        assert!(!state.rule_modifier_prevents(target, Permission::Quest).expect("evaluated"));
        assert!(!state.has_keyword(target, KeywordKind::Evasive).expect("evaluated"));

        state.advance_turn().expect("turn 3");
        assert!(state.rule_modifier_prevents(target, Permission::Quest).expect("evaluated"));
        assert!(state.has_keyword(target, KeywordKind::Evasive).expect("evaluated"));

        state.advance_turn().expect("turn 4");
        assert!(!state.rule_modifier_prevents(target, Permission::Quest).expect("evaluated"));
        assert!(!state.has_keyword(target, KeywordKind::Evasive).expect("evaluated"));
    }

    #[test]
    fn until_consumed_durations_fail_loudly_for_every_modifier_family() {
        let mut state = two_player_state();
        let target = character_in_play(&mut state, "test-target", player_one());

        let modifier = strength_boost(target, None, Duration::UntilConsumed);
        assert!(matches!(
            state.is_modifier_active(&modifier),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.is_modifier_expired(&modifier),
            Err(GameStateError::UnsupportedValue(_))
        ));

        let rule = RuleModifier {
            id: ModifierId::new(9003),
            target,
            permission: Permission::Quest,
            source: None,
            duration: Duration::UntilConsumed,
            generation_event: None,
            controller: player_one(),
            generation_turn: 1,
            generation_sequence: 0,
            unless: None,
        };
        assert!(matches!(
            state.is_rule_modifier_active(&rule),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.is_rule_modifier_expired(&rule),
            Err(GameStateError::UnsupportedValue(_))
        ));

        let grant = KeywordGrant {
            id: crate::state::id::KeywordGrantId::new(9004),
            target,
            keyword: Keyword::Evasive,
            source: None,
            duration: Duration::UntilConsumed,
            controller: player_one(),
            created_turn: 1,
            created_sequence: 0,
            generation_event: None,
        };
        assert!(matches!(
            state.is_keyword_grant_active(&grant),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.is_keyword_grant_expired(&grant),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }
}
