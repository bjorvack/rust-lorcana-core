//! Payment history and the payment-modifier lifecycle, including cost
//! quoting against applicable modifiers.

use std::collections::BTreeSet;

use crate::expression::values::{ConditionExpr, Duration};
use crate::schema::CardDefinition;

use crate::state::id::{
    CardInstanceId, EffectInstanceId, ObjectInstanceId, PaymentId, PaymentModifierId, PlayerId,
};
use crate::state::payment::{PaymentModifier, PaymentModifierScope};
use crate::state::EvalScope;

use super::{GameState, GameStateError, TurnPhase};

impl GameState {
    /// The completed payment with `id`, if recorded.
    #[must_use]
    pub fn payment_record(&self, id: PaymentId) -> Option<&crate::state::planner::PaymentRecord> {
        self.payments.history.iter().find(|record| record.id == id)
    }

    /// Adds a payment modifier that adjusts the amount paid for matching
    /// costs.
    ///
    /// Negative adjustments reduce the quoted total. Payment modifiers never
    /// rewrite a declared cost (CR 1.5.4).
    ///
    /// `condition` is re-evaluated while the modifier is pending: it applies
    /// only while the condition holds, and its source-scoped reads resolve
    /// against `source_object`, the in-play object that created the
    /// modifier.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `controller` is not in
    /// the game, [`GameStateError::UnknownCard`] when a
    /// [`PaymentModifierScope::SpecificCard`] scope references an unknown
    /// instance, [`GameStateError::UnsupportedValue`] when `duration` needs
    /// turn sequencing, condition evaluation, or event tracking not yet
    /// modeled for payment modifiers, or [`GameStateError::Id`] when
    /// identifiers are exhausted.
    #[expect(
        clippy::too_many_arguments,
        reason = "the payment modifier record is constructed field by field at its single \
                  creation funnel; bundling the condition fields would hide them from callers"
    )]
    pub fn add_payment_modifier(
        &mut self,
        adjustment: i32,
        scope: PaymentModifierScope,
        controller: PlayerId,
        source: Option<EffectInstanceId>,
        duration: Duration,
        condition: Option<ConditionExpr>,
        source_object: Option<ObjectInstanceId>,
    ) -> Result<PaymentModifierId, GameStateError> {
        if !self.players.contains(controller) {
            return Err(GameStateError::UnknownPlayer(controller));
        }
        if let PaymentModifierScope::SpecificCard { instance } = &scope {
            if !self.instances.contains_key(instance) {
                return Err(GameStateError::UnknownCard(*instance));
            }
        }
        if matches!(duration, Duration::While(_)) {
            // Evaluating a condition for a payment modifier needs a scope the
            // payment layer does not model yet.
            return Err(GameStateError::UnsupportedValue(
                "condition evaluation is not yet modeled for payment modifiers",
            ));
        }
        if duration == Duration::DuringNextTurnOfTargetController {
            return Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            ));
        }
        let id = self.id_gens.payment_modifier.next_id()?;
        let modifier = PaymentModifier {
            id,
            adjustment,
            scope,
            controller,
            source,
            duration,
            created_turn: self.turn.number,
            created_sequence: self.events.sequence,
            condition,
            source_object,
        };
        self.payments.modifiers.insert(id, modifier);
        Ok(id)
    }

    /// Whether `modifier` currently applies.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_payment_modifier_active(
        &self,
        modifier: &PaymentModifier,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            // Active through the whole turn, including end-of-turn triggers;
            // removal happens at the turn boundary per CR 3.4.
            Duration::ThisTurn => Ok(modifier.created_turn == self.turn.number),
            // Consumption is the payment layer's decision when a quoted cost
            // is actually paid.
            Duration::UntilConsumed => Ok(true),
            Duration::UntilStartOfNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
                let next = self.next_turn_of(target, modifier.created_turn)?;
                Ok(self.turn.number < next
                    || (self.turn.number == next && self.turn.phase == TurnPhase::StartOfTurn))
            }
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
                Ok(self.turn.number == self.next_turn_of(target, modifier.created_turn)?)
            }
            Duration::UntilEvent(query) => {
                let watermark = (modifier.created_turn, modifier.created_sequence);
                Ok(!self.event_occurs_after(query, modifier.controller, watermark)?)
            }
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
            Duration::DuringNextTurnOfTargetController => Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            )),
            Duration::While(_) => Err(GameStateError::UnsupportedValue(
                "condition evaluation is not yet modeled for payment modifiers",
            )),
        }
    }

    /// Removes payment modifiers whose durations have ended.
    ///
    /// Like [`GameState::expire_modifiers`], this evaluates the duration's
    /// end rather than the current contribution.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// modifier set is left unchanged.
    pub(super) fn expire_payment_modifiers(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for modifier in self.payments.modifiers.values() {
            if !self.is_payment_modifier_expired(modifier)? {
                alive.insert(modifier.id);
            }
        }
        self.payments.modifiers.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Whether a payment modifier's duration has ended, which differs from
    /// whether it currently applies for turn-relative durations.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when the duration cannot
    /// be evaluated in the current engine state.
    pub(crate) fn is_payment_modifier_expired(
        &self,
        modifier: &PaymentModifier,
    ) -> Result<bool, GameStateError> {
        match &modifier.duration {
            Duration::ThisTurn => Ok(modifier.created_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, modifier.controller)?;
                Ok(self.turn.number > self.next_turn_of(target, modifier.created_turn)?)
            }
            Duration::UntilConsumed => Ok(false),
            Duration::IndefiniteWhileSourceInPlay
            | Duration::While(_)
            | Duration::UntilStartOfNextTurn(_)
            | Duration::UntilEvent(_) => Ok(!self.is_payment_modifier_active(modifier)?),
            Duration::DuringNextTurnOfTargetController => Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            )),
        }
    }

    /// Returns the payment modifiers that apply to `controller` playing
    /// `instance`, whose definition is `definition`, in identifier order.
    ///
    /// Expired, non-matching, or condition-failing modifiers are skipped. A
    /// modifier whose activation condition currently fails applies no
    /// discount and is not consumed; it remains pending until its duration
    /// expires, so a condition that holds again re-activates it.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a modifier duration or condition
    /// cannot be evaluated.
    pub fn applicable_payment_modifiers(
        &self,
        controller: PlayerId,
        instance: CardInstanceId,
        definition: &CardDefinition,
    ) -> Result<Vec<&PaymentModifier>, GameStateError> {
        let mut matching = Vec::new();
        for modifier in self.payments.modifiers.values() {
            if modifier.controller != controller {
                continue;
            }
            let scope_matches = match &modifier.scope {
                PaymentModifierScope::SpecificCard { instance: scoped } => *scoped == instance,
                PaymentModifierScope::NextCardPlayed { filter } => {
                    filter.map_or(true, |f| self.kind_matches(&definition.id, f))
                }
            };
            if scope_matches
                && self.is_payment_modifier_active(modifier)?
                && self.payment_modifier_condition_holds(modifier)?
            {
                matching.push(modifier);
            }
        }
        Ok(matching)
    }

    /// Whether a modifier's activation condition currently holds.
    ///
    /// The condition is evaluated state-only with the creating object as the
    /// scope's source, mirroring the continuous static reduction path: once
    /// the creating object has left play the condition has no subject, so
    /// the pending modifier goes inert instead of failing every later
    /// quotation, mirroring how `IndefiniteWhileSourceInPlay` treats a dead
    /// source. A condition that needs a source without one fails loudly
    /// through evaluation.
    fn payment_modifier_condition_holds(
        &self,
        modifier: &PaymentModifier,
    ) -> Result<bool, GameStateError> {
        let Some(condition) = &modifier.condition else { return Ok(true) };
        if let Some(source) = modifier.source_object {
            if !self.objects.contains_key(&source) {
                return Ok(false);
            }
        }
        let scope = EvalScope::state_only(modifier.source_object, None, modifier.controller);
        self.evaluate_condition_with(condition, &scope)
    }

    /// The quoted total cost for `controller` playing `instance`: the
    /// declared cost plus every applicable payment modifier, floored at
    /// zero.
    ///
    /// The declared cost on `definition` is never rewritten (CR 1.5.4).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a modifier duration cannot be
    /// evaluated.
    pub fn quoted_cost(
        &self,
        controller: PlayerId,
        instance: CardInstanceId,
        definition: &CardDefinition,
    ) -> Result<i32, GameStateError> {
        let mut total = i32::from(definition.cost);
        for modifier in self.applicable_payment_modifiers(controller, instance, definition)? {
            total = total.saturating_add(modifier.adjustment);
        }
        let static_adjustment =
            i32::try_from(self.static_payment_adjustment(controller, instance, definition)?)
                .unwrap_or(i32::MIN);
        total = total.saturating_add(static_adjustment);
        Ok(total.max(0))
    }

    /// Issues the next payment identifier for the payment layer.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn next_payment_id(&mut self) -> Result<PaymentId, GameStateError> {
        Ok(self.id_gens.payment.next_id()?)
    }
}
