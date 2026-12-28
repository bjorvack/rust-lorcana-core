//! Reference and expression resolution: turning card-data references into
//! objects, cards, players and values, and recording outcomes and events.

use super::Resolver;
use crate::expression::effects::{ObjectRef, ObjectTarget};
use crate::expression::values::{
    BindingId, ConditionExpr, EffectStepId, EventKind, ReferenceExpr, ValueExpr,
};
use crate::resolution::error::ResolutionError;
use crate::resolution::step::EffectCursor;
use crate::state::events::EventCause;
use crate::state::queue::EffectContext;
use crate::state::EvalScope;
use crate::state::{Binding, CardInstanceId, EffectOutcome, GameState, ObjectInstanceId, PlayerId};
use std::collections::BTreeSet;

impl Resolver {
    /// Resolves a reference to card instances without requiring the cards
    /// to represent in-play objects. This is the post-zone-change path used
    /// by effects referring to "that card" after a banishment.
    pub(super) fn resolve_reference_cards(
        &self,
        reference: &ReferenceExpr,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<Vec<CardInstanceId>, ResolutionError> {
        match reference {
            ReferenceExpr::TriggeringCard => Ok(context.triggering_card.into_iter().collect()),
            ReferenceExpr::Binding(name) => match self.context.binding(name) {
                Some(Binding::Cards(cards)) => Ok(cards.iter().copied().collect()),
                _ => Err(ResolutionError::Unsupported(
                    "the reference must resolve to a bound card group",
                )),
            },
            ReferenceExpr::Source | ReferenceExpr::ThisCard => {
                let object = context.source.ok_or(ResolutionError::Unsupported(
                    "a source card reference requires a source object",
                ))?;
                Ok(state
                    .objects
                    .get(&object)
                    .and_then(crate::state::stack::Object::top_instance)
                    .into_iter()
                    .collect())
            }
            _ => Err(ResolutionError::Unsupported(
                "this card reference is not supported by movement effects yet",
            )),
        }
    }

    /// Resolves an object reference to in-play objects, deduplicated.
    pub(super) fn resolve_objects(
        &self,
        target: &ObjectRef,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<Vec<ObjectInstanceId>, ResolutionError> {
        let mut objects = Vec::new();
        let push = |object: ObjectInstanceId, objects: &mut Vec<ObjectInstanceId>| {
            if !objects.contains(&object) {
                objects.push(object);
            }
        };
        match target {
            ObjectRef::Source | ObjectRef::ThisCard => {
                if let Some(source) = context.source {
                    push(source, &mut objects);
                }
            }
            ObjectRef::Binding(name) => {
                let cards = match self.context.binding(name) {
                    Some(Binding::Cards(cards)) => cards.clone(),
                    Some(Binding::PerPlayer(parts)) => {
                        parts.values().flat_map(|part| part.cards.iter().copied()).collect()
                    }
                    _ => return Err(ResolutionError::UnknownBinding(name.clone())),
                };
                for card in cards {
                    if let Some(object) = state.object_for_instance(card) {
                        push(object, &mut objects);
                    }
                }
            }
            ObjectRef::PerPlayer(name) => {
                let parts = self
                    .context
                    .per_player_parts(name)
                    .ok_or_else(|| ResolutionError::UnknownBinding(name.clone()))?;
                for part in parts.values() {
                    for card in &part.cards {
                        if let Some(object) = state.object_for_instance(*card) {
                            push(object, &mut objects);
                        }
                    }
                }
            }
            ObjectRef::TriggeringChallengeBanisher => {
                let Some(event_id) = context.generation_event else {
                    return Err(ResolutionError::Unsupported(
                        "a challenge-banisher reference requires a triggering event",
                    ));
                };
                let Some(event) = state.events.log.iter().find(|event| event.id == event_id) else {
                    return Err(ResolutionError::Unsupported(
                        "a challenge-banisher reference cannot find its triggering event",
                    ));
                };
                let Some(provenance) = &event.challenge else {
                    return Err(ResolutionError::Unsupported(
                        "a challenge-banisher reference requires challenge provenance",
                    ));
                };
                push(provenance.banisher, &mut objects);
            }
            ObjectRef::TriggeringCard => {
                let Some(card) = context.triggering_card else {
                    return Err(ResolutionError::Unsupported(
                        "a triggering-card reference requires a triggering card",
                    ));
                };
                if let Some(object) = state.object_for_instance(card) {
                    push(object, &mut objects);
                }
            }
            // Inline selections suspend for a choice in their effect's clause
            // arm and never reach direct resolution.
            ObjectRef::Select(_) => {
                return Err(ResolutionError::Unsupported(
                    "an inline selection resolves through its effect's choice work",
                ));
            }
        }
        Ok(objects)
    }

    /// Resolves a move-to-location destination reference to exactly one
    /// in-play object. The move cost and the arrival announcement depend on
    /// the destination before any character moves, so an inline selection
    /// cannot serve: a chosen destination is composed through an earlier
    /// bound `Select` clause instead.
    pub(super) fn resolve_move_destination(
        &self,
        destination: &ObjectRef,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<ObjectInstanceId, ResolutionError> {
        if matches!(destination, ObjectRef::Select(_)) {
            return Err(ResolutionError::Unsupported(
                "a move-to-location destination must be named; choose it with an earlier bound \
                 selection",
            ));
        }
        let objects = self.resolve_objects(destination, context, state)?;
        match objects.as_slice() {
            [one] => Ok(*one),
            _ => Err(ResolutionError::Unsupported(
                "a move-to-location destination must name exactly one object",
            )),
        }
    }

    /// Resolves a damage-family target to in-play objects.
    pub(super) fn resolve_object_target(
        &self,
        target: &ObjectTarget,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<Vec<ObjectInstanceId>, ResolutionError> {
        match target {
            ObjectTarget::Referenced(reference) => self.resolve_objects(reference, context, state),
            ObjectTarget::Select(_) => Err(ResolutionError::Unsupported(
                "damage selections resolve with the choice work (task 2.1)",
            )),
        }
    }

    pub(super) fn evaluate_value(
        &self,
        expr: &ValueExpr,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<i64, ResolutionError> {
        let scope = EvalScope::state_only(context.source, context.source, context.controller)
            .with_resolution(&self.context)
            .with_iterated(context.iterated_player)
            .with_proposed_event(context.proposed_event.as_ref())
            .with_triggering_event(context.generation_event);
        Ok(state.evaluate_value_with(expr, &scope)?)
    }

    pub(super) fn evaluate_condition(
        &self,
        condition: &ConditionExpr,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<bool, ResolutionError> {
        let scope = EvalScope::state_only(context.source, context.source, context.controller)
            .with_resolution(&self.context)
            .with_iterated(context.iterated_player)
            .with_proposed_event(context.proposed_event.as_ref())
            .with_triggering_event(context.generation_event);
        Ok(state.evaluate_condition_with(condition, &scope)?)
    }

    /// Records what a clause achieved in the per-step outcome ledger.
    pub(super) fn record_outcome(
        &mut self,
        step_id: EffectStepId,
        fill: impl FnOnce(&mut EffectOutcome),
    ) {
        let mut outcome = EffectOutcome::default();
        fill(&mut outcome);
        self.context.record_outcome(step_id, outcome);
    }

    /// Records one provenance-bearing event whose affected cards are known
    /// directly, such as a card move. Zone moves pass their origin and
    /// destination so triggers can scope the move; other callers pass
    /// `None`.
    pub(super) fn record_card_event(
        state: &mut GameState,
        kind: EventKind,
        context: &EffectContext,
        source: Option<ObjectInstanceId>,
        cards: &[CardInstanceId],
        zones: Option<(Option<crate::state::ZoneLocation>, Option<crate::state::ZoneLocation>)>,
    ) -> Result<(), ResolutionError> {
        let controller = context.iterated_player.unwrap_or(context.controller);
        let (origin, destination) = zones.unwrap_or((None, None));
        state.record_event(
            kind,
            source,
            EventCause::Ability,
            controller,
            cards.to_vec(),
            Vec::new(),
            origin,
            destination,
            None,
            None,
            None,
        )?;
        Ok(())
    }

    /// Records one provenance-bearing event for a primitive execution.
    pub(super) fn record_event(
        state: &mut GameState,
        kind: EventKind,
        context: &EffectContext,
        objects: &[ObjectInstanceId],
        players: &[PlayerId],
    ) -> Result<(), ResolutionError> {
        let affected_cards: Vec<CardInstanceId> = objects
            .iter()
            .filter_map(|object| {
                state.objects.get(object).and_then(crate::state::stack::Object::top_instance)
            })
            .collect();
        Self::record_event_parts(state, kind, context.source, context, affected_cards, players)
    }

    /// Records an event with explicit provenance, for paths whose source or
    /// affected cards do not come from in-play objects.
    pub(super) fn record_event_parts(
        state: &mut GameState,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        context: &EffectContext,
        affected_cards: Vec<CardInstanceId>,
        players: &[PlayerId],
    ) -> Result<(), ResolutionError> {
        Self::record_event_parts_with_amount(
            state,
            kind,
            source,
            context,
            affected_cards,
            players,
            None,
        )
    }

    /// Records an event carrying a damage amount (CR 1.9), for the damage
    /// seams whose pre-Resist amount a "the same amount of damage" trigger
    /// must read back.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_event_parts_with_amount(
        state: &mut GameState,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        context: &EffectContext,
        affected_cards: Vec<CardInstanceId>,
        players: &[PlayerId],
        amount: Option<u32>,
    ) -> Result<(), ResolutionError> {
        let controller = context.iterated_player.unwrap_or(context.controller);
        let generated_effect = match context.usage_key {
            Some(crate::state::UsageKey::Effect(effect)) => Some(effect),
            _ => None,
        };
        state.record_event_with_amount(
            kind,
            source,
            EventCause::Ability,
            controller,
            affected_cards,
            players.to_vec(),
            None,
            None,
            None,
            generated_effect,
            None,
            amount,
        )?;
        Ok(())
    }

    /// The top card instances of `objects`, for outcome ledgers and
    /// bindings.
    pub(super) fn top_cards_of(
        objects: &[ObjectInstanceId],
        state: &GameState,
    ) -> BTreeSet<CardInstanceId> {
        objects
            .iter()
            .filter_map(|object| {
                state.objects.get(object).and_then(crate::state::stack::Object::top_instance)
            })
            .collect()
    }

    pub(super) fn bind_value(&mut self, bind: Option<BindingId>, value: i64) {
        if let Some(name) = bind {
            self.context.bind_value(name, value);
        }
    }

    pub(super) fn bind_cards(
        &mut self,
        bind: Option<BindingId>,
        cards: impl Iterator<Item = CardInstanceId>,
    ) {
        if let Some(name) = bind {
            self.context.bind_cards(name, cards);
        }
    }

    /// Binds successfully affected objects as card instances.
    pub(super) fn bind_affected(
        &mut self,
        bind: Option<BindingId>,
        objects: &[ObjectInstanceId],
        cursor: &EffectCursor,
        state: &GameState,
    ) {
        let _ = cursor;
        if let Some(name) = bind {
            let cards = objects.iter().filter_map(|object| {
                state.objects.get(object).and_then(crate::state::stack::Object::top_instance)
            });
            self.context.bind_cards(name, cards);
        }
    }
}
