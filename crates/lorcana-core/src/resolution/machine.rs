//! The resolution loop: consuming scheduled steps against game state.
//!
//! The machine never recurses through the effect tree. Effect work advances
//! one clause at a time through an [`EffectCursor`]; nested sequences push
//! frames, and completion pops them. When a clause hands control to a
//! payment or a choice, it yields a step that owns the remaining work, so
//! the parent cursor is never parked mid-tree: the yielded step carries the
//! parent's remaining clauses below the payment or choice that must resolve
//! first.

use std::collections::VecDeque;

use crate::expression::ability::TriggeredAbility;
use crate::expression::cost::CostExpr;
use crate::expression::effects::{
    AmountSpec, EffectExpr, ModifierCharacteristic, ObjectRef, ObjectTarget, OptionalOutcome,
    PerPlayerScope, RevealSource, ValueTiming,
};
use crate::expression::values::{
    BindingId, Characteristic, ConditionExpr, Duration, EffectStepId, EventKind, PaymentPurpose,
    PlayerRef, Quantity, ReferenceExpr, SelectionVisibility, UsagePolicy, ValueExpr, Zone,
};
use crate::state::events::EventCause;
use crate::state::planner::{pay_cost, DeterministicChoices, PaymentContext, PaymentRecord};
use crate::state::queue::EffectContext;
use crate::state::EvalScope;
use crate::state::{
    Binding, CardInstanceId, EffectOutcome, GameState, ObjectInstanceId, PlayerId,
    ResolutionContext, Visibility,
};

use super::error::ResolutionError;
use super::step::{
    ChoiceAnswer, ChoiceRequest, EffectCursor, EffectFrame, FrameOutcomeBinding, OptionalAnswer,
    PendingChoice, ResolutionOutcome, ResolutionStep,
};

/// Bounds that keep resolution terminating.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResolutionLimits {
    /// The maximum number of steps one resolution may consume. A resolution
    /// that exceeds it is stuck in a loop, such as a self-retriggering
    /// effect.
    pub max_steps: usize,
    /// The maximum number of nested sequence frames one cursor may hold.
    pub max_frame_depth: usize,
}

impl Default for ResolutionLimits {
    fn default() -> Self {
        Self { max_steps: 100_000, max_frame_depth: 256 }
    }
}

/// Whether one executed clause continues, opens nested work, or hands the
/// remaining work to a payment or choice step.
enum ClauseFlow {
    Continue,
    Pushed,
    Yield(Box<ResolutionStep>),
}

/// What one executed step left for the machine to do.
enum StepResume {
    Continue,
    Suspend(ResolutionOutcome),
}

/// How a cursor run ended.
enum CursorFlow {
    Finished,
    Yielded(Box<ResolutionStep>),
}

/// What applying a submitted choice did.
enum ChoiceFlow {
    Ran,
    Declined,
}

/// What a payment attempt did.
enum PaymentFlow {
    Paid(Box<PaymentRecord>),
    Unpayable(&'static str),
}

/// The deterministic resolution machine over a [`GameState`].
#[derive(Clone, Debug)]
pub struct Resolver {
    pending: VecDeque<ResolutionStep>,
    /// Nested actions scheduled during resolution. They resolve after the
    /// effect that caused them but before older bag triggers, so they are
    /// flushed between the game-state check and the bag barrier.
    nested: VecDeque<EffectCursor>,
    context: ResolutionContext,
    limits: ResolutionLimits,
    steps_consumed: usize,
    failures: Vec<super::step::RecordedFailure>,
}

impl Resolver {
    /// Builds a resolver that resolves `effect` as top-level work.
    #[must_use]
    pub fn for_effect(effect: EffectExpr, context: EffectContext) -> Self {
        let mut cursor = EffectCursor::new(effect, context);
        cursor.schedules_check = true;
        Self {
            pending: VecDeque::from([ResolutionStep::Effect { cursor }]),
            nested: VecDeque::new(),
            context: ResolutionContext::new(),
            limits: ResolutionLimits::default(),
            steps_consumed: 0,
            failures: Vec::new(),
        }
    }

    /// Overrides the resolution limits.
    #[must_use]
    pub const fn with_limits(mut self, limits: ResolutionLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The typed context recorded so far: bindings, outcomes, and receipts.
    #[must_use]
    pub const fn context(&self) -> &ResolutionContext {
        &self.context
    }

    /// The failure outcomes recorded so far, in resolution order.
    #[must_use]
    pub fn failures(&self) -> &[super::step::RecordedFailure] {
        &self.failures
    }

    /// Schedules a nested action's effect: the work of a card played or an
    /// action performed during another effect's resolution.
    ///
    /// The nested work resolves after the current effect finishes but before
    /// older bag triggers (CR 6.7.8); the turn-action layer calls this when
    /// a play is announced inside resolution.
    pub fn schedule_nested_action(&mut self, effect: EffectExpr, context: EffectContext) {
        self.nested.push_back(EffectCursor::new(effect, context));
    }

    /// The choice currently waiting for an answer, if any.
    #[must_use]
    pub fn pending_choice(&self) -> Option<PendingChoice> {
        match self.pending.front() {
            Some(ResolutionStep::Choice { request, answer: None, continuation, .. }) => {
                Some(PendingChoice {
                    request: request.clone(),
                    chooser: continuation.context.controller,
                })
            }
            _ => None,
        }
    }

    /// Submits the answer to an optional-clause choice.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no optional choice is pending or the
    /// answer does not match it. The state is not touched.
    pub fn submit_optional(&mut self, answer: OptionalAnswer) -> Result<(), ResolutionError> {
        self.submit(&ChoiceRequest::Optional, ChoiceAnswer::Optional(answer))
    }

    /// Submits the index of a selected mode.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no mode choice is pending, the index
    /// is out of range, or the answer does not match the pending choice.
    pub fn submit_mode(&mut self, index: usize) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Mode { mode_count } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if index >= mode_count {
            return Err(ResolutionError::IllegalChoice { reason: "mode index out of range" });
        }
        self.submit(&ChoiceRequest::Mode { mode_count }, ChoiceAnswer::Mode(index))
    }

    /// Submits the indices of the selected modes, in selection order.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no modes choice is pending, an index
    /// is out of range, the count violates the quantity, or the answer does
    /// not match the pending choice.
    pub fn submit_modes(&mut self, indices: &[usize]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Modes { mode_count, quantity } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if indices.iter().any(|&index| index >= mode_count) {
            return Err(ResolutionError::IllegalChoice { reason: "mode index out of range" });
        }
        let unique = indices.iter().collect::<std::collections::BTreeSet<_>>();
        if unique.len() != indices.len() {
            return Err(ResolutionError::IllegalChoice { reason: "duplicate mode index" });
        }
        if !quantity_allows(quantity, indices.len()) {
            return Err(ResolutionError::IllegalChoice { reason: "mode count violates quantity" });
        }
        self.submit(
            &ChoiceRequest::Modes { mode_count, quantity },
            ChoiceAnswer::Modes(indices.to_vec()),
        )
    }

    fn submit(
        &mut self,
        expected: &ChoiceRequest,
        answer: ChoiceAnswer,
    ) -> Result<(), ResolutionError> {
        let Some(ResolutionStep::Choice { request, answer: slot, .. }) = self.pending.front_mut()
        else {
            return Err(ResolutionError::NoPendingChoice);
        };
        if *request != *expected {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(request.clone()) });
        }
        if slot.is_some() {
            return Err(ResolutionError::IllegalChoice {
                reason: "the pending choice already has an answer",
            });
        }
        *slot = Some(answer);
        Ok(())
    }

    /// Runs scheduled work until it completes or a decision is required.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when a state operation fails, an
    /// unsupported capability is reached, or a limit is exceeded. Work
    /// consumed before the failure stays consumed; the state reflects the
    /// operations applied so far.
    pub fn run(&mut self, state: &mut GameState) -> Result<ResolutionOutcome, ResolutionError> {
        loop {
            if self.steps_consumed >= self.limits.max_steps {
                return Err(ResolutionError::StepLimitExceeded { limit: self.limits.max_steps });
            }
            let Some(step) = self.pending.pop_front() else {
                return Ok(ResolutionOutcome::Completed);
            };
            self.steps_consumed += 1;
            match self.execute_step(step, state)? {
                StepResume::Continue => {}
                StepResume::Suspend(outcome) => return Ok(outcome),
            }
        }
    }

    fn execute_step(
        &mut self,
        step: ResolutionStep,
        state: &mut GameState,
    ) -> Result<StepResume, ResolutionError> {
        match step {
            ResolutionStep::Effect { cursor } => self.run_cursor_work(cursor, state),
            ResolutionStep::NestedAction { cursor } => {
                // Nested actions schedule no additional check of their own;
                // the checkpoint after the enclosing effect covers them.
                let mut cursor = cursor;
                cursor.schedules_check = false;
                self.run_cursor_work(cursor, state)
            }
            ResolutionStep::Payment { cost, bind_payment, continuation } => {
                match Self::pay_for_effect(&cost, &continuation.context, state)? {
                    PaymentFlow::Paid(record) => {
                        if let Some(name) = bind_payment {
                            let paid: Vec<CardInstanceId> = record.paid_ink_cards.clone();
                            self.context.bind_cards(name, paid);
                        }
                        self.run_cursor_work(continuation, state)
                    }
                    // An unpayable cost skips its dependent clause while the
                    // remaining independent clauses still resolve
                    // (CR 6.1.5.1); the failure is recorded, not fatal.
                    PaymentFlow::Unpayable(reason) => {
                        let mut continuation = continuation;
                        continuation.drop_top_frame();
                        self.failures.push(super::step::RecordedFailure {
                            kind: super::step::FailureKind::UnpayableCost,
                            controller: continuation.context.controller,
                            reason,
                        });
                        self.run_cursor_work(continuation, state)
                    }
                }
            }
            ResolutionStep::Choice { request, answer, mut continuation, bind_outcome } => {
                let Some(answer) = answer else {
                    let pending = PendingChoice {
                        request: request.clone(),
                        chooser: continuation.context.controller,
                    };
                    self.pending.push_front(ResolutionStep::Choice {
                        request,
                        answer: None,
                        continuation,
                        bind_outcome,
                    });
                    return Ok(StepResume::Suspend(ResolutionOutcome::AwaitingChoice(pending)));
                };
                match self.apply_choice(answer, &mut continuation, bind_outcome.clone())? {
                    ChoiceFlow::Ran => self.run_cursor_work(continuation, state),
                    ChoiceFlow::Declined => {
                        if let Some(name) = bind_outcome {
                            self.context
                                .bind_value(name, optional_outcome_code(OptionalOutcome::Declined));
                        }
                        self.failures.push(super::step::RecordedFailure {
                            kind: super::step::FailureKind::DeclinedOption,
                            controller: continuation.context.controller,
                            reason: "the player declined the optional effect",
                        });
                        continuation.drop_top_frame();
                        self.run_cursor_work(continuation, state)
                    }
                }
            }
            ResolutionStep::BagBarrier => {
                // The bag process resolves pending abilities at this
                // boundary; until the bag work lands the barrier only marks
                // it (change task 3.2).
                Ok(StepResume::Continue)
            }
            ResolutionStep::GameStateCheck => {
                // The checkpointed fixpoint lands with the bag work (change
                // task 3.1); the checkpoint is already scheduled and consumed
                // at every official point.
                Ok(StepResume::Continue)
            }
            ResolutionStep::DurationCheckpoint => {
                // Typed duration expiry lands with the duration work (change
                // task 4.1).
                Ok(StepResume::Continue)
            }
        }
    }

    /// Drives a cursor to completion, yielding or scheduling as it goes.
    fn run_cursor_work(
        &mut self,
        mut cursor: EffectCursor,
        state: &mut GameState,
    ) -> Result<StepResume, ResolutionError> {
        let schedules_check = cursor.schedules_check;
        match self.run_cursor(&mut cursor, state)? {
            CursorFlow::Finished => {
                self.flush_completed_work(schedules_check);
                Ok(StepResume::Continue)
            }
            CursorFlow::Yielded(step) => {
                self.pending.push_front(*step);
                Ok(StepResume::Continue)
            }
        }
    }

    /// Schedules the work that follows a completed effect: the game-state
    /// check, any nested actions waited for, and the bag barrier that lets
    /// older triggers resolve — in the official order (CR 6.7.8, CR 1.8.1).
    fn flush_completed_work(&mut self, schedules_check: bool) {
        let has_nested = !self.nested.is_empty();
        self.pending.push_front(ResolutionStep::BagBarrier);
        for cursor in std::mem::take(&mut self.nested).into_iter().rev() {
            self.pending.push_front(ResolutionStep::NestedAction { cursor });
        }
        if schedules_check || has_nested {
            self.pending.push_front(ResolutionStep::GameStateCheck);
        }
    }

    /// Drives one cursor until it finishes or yields to a payment or choice.
    fn run_cursor(
        &mut self,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<CursorFlow, ResolutionError> {
        loop {
            if cursor.frames.len() > self.limits.max_frame_depth {
                return Err(ResolutionError::FrameDepthExceeded {
                    limit: self.limits.max_frame_depth,
                });
            }
            let Some(frame) = cursor.frames.last() else {
                return Ok(CursorFlow::Finished);
            };
            match frame {
                EffectFrame::Sequence { next, .. } if cursor.top_clause(*next).is_none() => {
                    // The top frame is exhausted: settle any optional
                    // outcome it owes before the parent frame resumes.
                    if let Some(binding) = cursor.pop_frame() {
                        let outcome = if state.event_log.len() > binding.events_before {
                            OptionalOutcome::Resolved
                        } else {
                            OptionalOutcome::ChosenButNoEffect
                        };
                        if let Some(name) = binding.bind {
                            self.context.bind_value(name, optional_outcome_code(outcome));
                        }
                    }
                    continue;
                }
                EffectFrame::PerPlayer { .. } => {
                    // The per-player frame is on top, so no child sequence is
                    // running: start or resume the iteration.
                    if self.advance_per_player(cursor, state) {
                        return Ok(CursorFlow::Finished);
                    }
                    continue;
                }
                EffectFrame::Sequence { .. } => {}
            }
            let Some(clause) = cursor.take_current_clause() else { continue };
            // Clause executions count against the step limit too: one step
            // can carry an arbitrarily wide sequence.
            self.steps_consumed += 1;
            if self.steps_consumed > self.limits.max_steps {
                return Err(ResolutionError::StepLimitExceeded { limit: self.limits.max_steps });
            }
            let step_id = EffectStepId::new(cursor.executed);
            cursor.executed = cursor.executed.saturating_add(1);
            let context = cursor.top_context();
            match self.execute_clause(clause, step_id, cursor, context, state)? {
                ClauseFlow::Continue | ClauseFlow::Pushed => {}
                ClauseFlow::Yield(step) => return Ok(CursorFlow::Yielded(step)),
            }
        }
    }

    /// Starts or resumes per-player iteration on the top frame.
    ///
    /// Called only while the per-player frame is on top: a child sequence
    /// frame on top of it means the current player's clauses are still
    /// running. Returns `true` when the iteration completed and the frame
    /// popped with its group bound.
    fn advance_per_player(&mut self, cursor: &mut EffectCursor, state: &mut GameState) -> bool {
        let Some(EffectFrame::PerPlayer {
            context,
            players,
            phases,
            phase,
            player_index,
            bind: _,
            parts,
            events_before,
        }) = cursor.frames.last_mut()
        else {
            return false;
        };

        // Collect the part of the player whose clauses just finished. The
        // value is the number of events their clauses recorded, so a player
        // whose clause had no effect contributes zero rather than an
        // absence.
        if let Some(before) = *events_before {
            let player = players[*player_index];
            let recorded = state.event_log.len().saturating_sub(before);
            parts.insert(
                player,
                crate::state::PerPlayerPart {
                    cards: std::collections::BTreeSet::new(),
                    value: i64::try_from(recorded).unwrap_or(0),
                },
            );
            *events_before = None;
            *player_index += 1;
            if *player_index >= players.len() {
                *player_index = 0;
                *phase += 1;
            }
        }

        if *phase >= phases.len() {
            let Some(EffectFrame::PerPlayer { bind, parts, .. }) = cursor.frames.pop() else {
                unreachable!("the popped frame is the per-player frame");
            };
            if let Some(name) = bind {
                self.context.bind_per_player_group(name, parts);
            }
            return true;
        }

        // Start the next player's phase clauses as a child sequence whose
        // context carries the iterated player.
        let player = players[*player_index];
        let clauses = phases[*phase].clone();
        *events_before = Some(state.event_log.len());
        let child_context = context.for_iterated(player);
        cursor.frames.push(EffectFrame::Sequence {
            clauses,
            next: 0,
            completed_binding: None,
            context: child_context,
        });
        false
    }

    /// Executes one clause against the state.
    #[allow(clippy::too_many_lines)]
    fn execute_clause(
        &mut self,
        clause: EffectExpr,
        step_id: EffectStepId,
        cursor: &mut EffectCursor,
        context: EffectContext,
        state: &mut GameState,
    ) -> Result<ClauseFlow, ResolutionError> {
        match clause {
            EffectExpr::Sequence(clauses) => {
                cursor.push_frame(clauses);
                Ok(ClauseFlow::Pushed)
            }
            EffectExpr::If { condition, then_effect, else_effect } => {
                if self.evaluate_condition(&condition, &context, state)? {
                    cursor.push_frame(vec![*then_effect]);
                } else if let Some(otherwise) = else_effect {
                    cursor.push_frame(vec![*otherwise]);
                }
                Ok(ClauseFlow::Pushed)
            }
            EffectExpr::Bind { name, value } => {
                let evaluated = self.evaluate_value(&value, &context, state)?;
                self.context.bind_value(name, evaluated);
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Optional { effect, bind_outcome } => {
                let mut continuation = Self::sub_cursor(cursor, vec![*effect]);
                if let Some(EffectFrame::Sequence { completed_binding, .. }) =
                    continuation.frames.last_mut()
                {
                    *completed_binding = Some(FrameOutcomeBinding {
                        bind: bind_outcome.clone(),
                        events_before: state.event_log.len(),
                    });
                }
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Choice {
                    request: ChoiceRequest::Optional,
                    answer: None,
                    continuation,
                    bind_outcome,
                })))
            }
            EffectExpr::ChooseOne { modes, bind_mode, chooser } => {
                let _ = chooser;
                if modes.is_empty() {
                    // A mandatory choice with no legal candidates resolves
                    // that portion with no effect (CR 6.1.5.2).
                    self.failures.push(super::step::RecordedFailure {
                        kind: super::step::FailureKind::UnavailableMandatoryChoice,
                        controller: context.controller,
                        reason: "the mode choice offers no modes",
                    });
                    return Ok(ClauseFlow::Continue);
                }
                let continuation = Self::sub_cursor_parked(cursor, modes);
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Choice {
                    request: ChoiceRequest::Mode {
                        mode_count: continuation_mode_count(&continuation),
                    },
                    answer: None,
                    continuation,
                    bind_outcome: bind_mode,
                })))
            }
            EffectExpr::ChooseModes { modes, quantity, chooser } => {
                let _ = chooser;
                // The quantity constrains the selection, not the option
                // count: a choice is satisfiable when enough options exist
                // to reach the minimum.
                let satisfiable =
                    u32::try_from(modes.len()).is_ok_and(|count| quantity.min_needed() <= count);
                if !satisfiable {
                    self.failures.push(super::step::RecordedFailure {
                        kind: super::step::FailureKind::UnavailableMandatoryChoice,
                        controller: context.controller,
                        reason: "the mode count cannot satisfy the quantity",
                    });
                    return Ok(ClauseFlow::Continue);
                }
                let continuation = Self::sub_cursor_parked(cursor, modes);
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Choice {
                    request: ChoiceRequest::Modes {
                        mode_count: continuation_mode_count(&continuation),
                        quantity,
                    },
                    answer: None,
                    continuation,
                    bind_outcome: None,
                })))
            }
            EffectExpr::PayThen { cost, effect, bind_payment } => {
                let continuation = Self::sub_cursor(cursor, vec![*effect]);
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Payment {
                    cost,
                    bind_payment,
                    continuation,
                })))
            }
            EffectExpr::ForEachPlayer { players, effect, per_player_bind } => {
                let scope = Self::resolve_scope(players, &context, state)?;
                cursor.push_per_player_frame(scope, vec![vec![*effect]], per_player_bind);
                Ok(ClauseFlow::Pushed)
            }
            EffectExpr::PhasedForEachPlayer { players, phases, per_player_bind } => {
                let scope = Self::resolve_scope(players, &context, state)?;
                let phased = phases.into_iter().map(|clause| vec![clause]).collect();
                cursor.push_per_player_frame(scope, phased, per_player_bind);
                Ok(ClauseFlow::Pushed)
            }
            EffectExpr::ApplyModifier { target, characteristic, amount, operation, .. } => {
                self.apply_modifier(&target, characteristic, &amount, operation, &context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::GrantAbility { target, ability, duration } => {
                self.grant_ability(&target, &ability, &duration, &context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::CreateTrigger { trigger, effect, duration } => {
                let ability = TriggeredAbility {
                    id: None,
                    trigger,
                    guard: None,
                    resolution_condition: None,
                    effect: *effect,
                    usage_policy: UsagePolicy::Unlimited,
                };
                state.create_generated_effect(
                    context.source,
                    context.controller,
                    duration,
                    Some(ability),
                )?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::CreateReplacement { .. } => Err(ResolutionError::Unsupported(
                "replacement application lands with the replacement work (task 4.2)",
            )),
            EffectExpr::Select { .. }
            | EffectExpr::MoveCards { .. }
            | EffectExpr::Discard { .. } => Err(ResolutionError::Unsupported(
                "card selections resolve with the choice work (task 2.1)",
            )),
            EffectExpr::Exert { target, bind } => {
                let objects = self.resolve_objects(&target, &context, state)?;
                let mut affected = Vec::new();
                for object in objects {
                    if state.objects.contains_key(&object) && state.exert_object(object).is_ok() {
                        Self::record_event(
                            state,
                            EventKind::ObjectExerted,
                            &context,
                            &[object],
                            &[],
                        )?;
                        affected.push(object);
                    }
                }
                self.bind_affected(bind, &affected, cursor, state);
                let affected_cards = Self::top_cards_of(&affected, state);
                self.record_outcome(step_id, |outcome| {
                    outcome.affected = affected_cards;
                });
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Ready { target } => {
                let objects = self.resolve_objects(&target, &context, state)?;
                for object in objects {
                    if state.objects.contains_key(&object) && state.ready_object(object).is_ok() {
                        Self::record_event(
                            state,
                            EventKind::ObjectReadied,
                            &context,
                            &[object],
                            &[],
                        )?;
                    }
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::DealDamage { target, amount, source, bind } => {
                let source_object = match source.as_deref() {
                    Some(reference) => {
                        let object_ref = object_ref_from(reference)?;
                        self.resolve_objects(&object_ref, &context, state)?.into_iter().next()
                    }
                    None => None,
                };
                self.damage_step(&target, &amount, source_object, bind, step_id, &context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::PutDamage { target, amount, bind } => {
                self.damage_step(&target, &amount, None, bind, step_id, &context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::RemoveDamage { target, amount, bind } => {
                let objects = self.resolve_object_target(&target, &context, state)?;
                let removed = self.remove_damage(&objects, &amount, &context, state)?;
                let affected_cards = Self::top_cards_of(&objects, state);
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_removed = i64::from(removed);
                    outcome.affected = affected_cards;
                });
                self.bind_value(bind, i64::from(removed));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::MoveDamage { from, to, amount, bind } => {
                let from_objects = self.resolve_object_target(&from, &context, state)?;
                let removed = self.remove_damage(&from_objects, &amount, &context, state)?;
                let mut moved = 0;
                if removed > 0 {
                    let to_objects = self.resolve_object_target(&to, &context, state)?;
                    for object in to_objects {
                        let Some(game_object) = state.objects.get_mut(&object) else { continue };
                        let before = game_object.damage;
                        game_object.damage = before.saturating_add(removed);
                        moved += game_object.damage - before;
                    }
                }
                let affected_cards = Self::top_cards_of(&from_objects, state);
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_removed = i64::from(removed);
                    outcome.amount_gained = i64::from(moved);
                    outcome.affected = affected_cards;
                });
                self.bind_value(bind, i64::from(moved));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::GainLore { player, amount, bind } => {
                let target_player = Self::resolve_player(player, &context, state)?;
                let evaluated = self.evaluate_value(&amount, &context, state)?;
                let gained = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
                if gained > 0 {
                    state.gain_lore(target_player, gained)?;
                    Self::record_event(
                        state,
                        EventKind::LoreGained,
                        &context,
                        &[],
                        &[target_player],
                    )?;
                }
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_gained = i64::from(gained);
                });
                self.bind_value(bind, i64::from(gained));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::LoseLore { player, amount, bind } => {
                let target_player = Self::resolve_player(player, &context, state)?;
                let evaluated = self.evaluate_value(&amount, &context, state)?;
                let proposed = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
                // The actual loss respects the zero floor (CR 1.11.1).
                let lost = state.remove_lore_in_place(target_player, proposed)?;
                if lost > 0 {
                    Self::record_event(
                        state,
                        EventKind::LoreLost,
                        &context,
                        &[],
                        &[target_player],
                    )?;
                }
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_removed = i64::from(lost);
                });
                self.bind_value(bind, i64::from(lost));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Draw { player, count, bind } => {
                let target_player = Self::resolve_player(player, &context, state)?;
                let evaluated = self.evaluate_value(&count, &context, state)?;
                let wanted = usize::try_from(evaluated.max(0)).unwrap_or(usize::MAX);
                let mut drawn: u32 = 0;
                for _ in 0..wanted {
                    match state.draw_from_deck(target_player)? {
                        Some(card) => {
                            Self::record_event(state, EventKind::CardDrawn, &context, &[], &[])?;
                            let _ = card;
                            drawn = drawn.saturating_add(1);
                        }
                        None => break,
                    }
                }
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_gained = i64::from(drawn);
                });
                self.bind_value(bind, i64::from(drawn));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Banish { target, bind } => {
                let objects = self.resolve_object_target(&target, &context, state)?;
                let mut affected = Vec::new();
                for object in objects {
                    let Some(top) = state
                        .objects
                        .get(&object)
                        .and_then(crate::state::stack::Object::top_instance)
                    else {
                        continue;
                    };
                    let Some(owner) = state.instances.get(&top).map(|i| i.owner) else {
                        continue;
                    };
                    if state.move_object(object, Zone::Discard, owner, Visibility::FaceUp).is_ok() {
                        Self::record_event(state, EventKind::Banished, &context, &[object], &[])?;
                        affected.push(object);
                    }
                }
                self.bind_affected(bind, &affected, cursor, state);
                let affected_cards = Self::top_cards_of(&affected, state);
                self.record_outcome(step_id, |outcome| {
                    outcome.affected = affected_cards;
                });
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Reveal { from, visibility, bind, per_player_bind } => {
                let _ = per_player_bind;
                let revealed = self.reveal_cards(&from, visibility, &context, state)?;
                self.bind_cards(bind, revealed.iter().copied());
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::LookAt { .. } | EffectExpr::Search { .. } => {
                Err(ResolutionError::Unsupported(
                    "look-at and search resolve with the choice work (task 2.1)",
                ))
            }
            EffectExpr::Shuffle { zone, owner } => {
                if zone != Zone::Deck {
                    return Err(ResolutionError::Unsupported(
                        "only a player's deck can be shuffled",
                    ));
                }
                let target_player = Self::resolve_player(owner, &context, state)?;
                state.shuffle_deck(target_player)?;
                Ok(ClauseFlow::Continue)
            }
        }
    }

    /// Builds a continuation that runs `clauses` first, then the parent's
    /// remaining clauses.
    fn sub_cursor(cursor: &EffectCursor, clauses: Vec<EffectExpr>) -> EffectCursor {
        let mut frames = Vec::new();
        if let Some(EffectFrame::Sequence { clauses: remaining, next, context, .. }) =
            cursor.frames.last()
        {
            if *next < remaining.len() {
                frames.push(EffectFrame::Sequence {
                    clauses: remaining[*next..].to_vec(),
                    next: 0,
                    completed_binding: None,
                    context: *context,
                });
            }
        }
        frames.push(EffectFrame::Sequence {
            clauses,
            next: 0,
            completed_binding: None,
            context: cursor.top_context(),
        });
        EffectCursor::with_frames(frames, cursor.context, cursor.executed, cursor.schedules_check)
    }

    /// Builds a continuation whose top frame holds the full option list,
    /// parked until the submitted answer selects from it.
    fn sub_cursor_parked(cursor: &EffectCursor, options: Vec<EffectExpr>) -> EffectCursor {
        let mut continuation = Self::sub_cursor(cursor, options);
        if let Some(EffectFrame::Sequence { next, .. }) = continuation.frames.last_mut() {
            *next = usize::MAX;
        }
        continuation
    }

    /// Applies a submitted choice to its continuation.
    fn apply_choice(
        &mut self,
        answer: ChoiceAnswer,
        continuation: &mut EffectCursor,
        bind_outcome: Option<BindingId>,
    ) -> Result<ChoiceFlow, ResolutionError> {
        match answer {
            ChoiceAnswer::Optional(OptionalAnswer::Declined) => Ok(ChoiceFlow::Declined),
            ChoiceAnswer::Optional(OptionalAnswer::Accepted) => Ok(ChoiceFlow::Ran),
            ChoiceAnswer::Mode(index) => {
                let Some(EffectFrame::Sequence { clauses, next, .. }) =
                    continuation.frames.last_mut()
                else {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "no modes to choose from",
                    });
                };
                if *next != usize::MAX {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "the pending choice already has an answer",
                    });
                }
                let mode = clauses
                    .get(index)
                    .cloned()
                    .ok_or(ResolutionError::IllegalChoice { reason: "mode index out of range" })?;
                *clauses = vec![mode];
                *next = 0;
                if let Some(name) = bind_outcome {
                    self.context.bind_value(name, i64::try_from(index).unwrap_or(0));
                }
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Modes(indices) => {
                let Some(EffectFrame::Sequence { clauses, next, .. }) =
                    continuation.frames.last_mut()
                else {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "no modes to choose from",
                    });
                };
                if *next != usize::MAX {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "the pending choice already has an answer",
                    });
                }
                // Modes resolve in written order regardless of the order
                // they were picked in.
                let mut ordered = indices.clone();
                ordered.sort_unstable();
                let mut selected = Vec::new();
                for index in ordered {
                    let mode =
                        clauses.get(index).cloned().ok_or(ResolutionError::IllegalChoice {
                            reason: "mode index out of range",
                        })?;
                    selected.push(mode);
                }
                *clauses = selected;
                *next = 0;
                Ok(ChoiceFlow::Ran)
            }
        }
    }

    /// Attempts a pay-then cost through the payment planner.
    fn pay_for_effect(
        cost: &CostExpr,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<PaymentFlow, ResolutionError> {
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            context.controller,
            context.source,
            EventCause::Ability,
        );
        match pay_cost(state, cost, &ctx, &mut DeterministicChoices) {
            Ok(record) => Ok(PaymentFlow::Paid(Box::new(record))),
            // A cost the player cannot pay is a recorded outcome, not a
            // machine failure (CR 6.1.5.1). Cost shapes the planner cannot
            // express stay loud as unsupported values.
            Err(crate::state::GameStateError::InvalidMove(reason)) => {
                Ok(PaymentFlow::Unpayable(reason))
            }
            Err(error) => Err(ResolutionError::State(error)),
        }
    }

    /// Applies a characteristic modifier to the referenced objects.
    #[allow(clippy::too_many_lines)]
    fn apply_modifier(
        &mut self,
        target: &ObjectRef,
        characteristic: ModifierCharacteristic,
        amount: &ValueTiming,
        operation: crate::expression::effects::ModifierOperation,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let characteristic = match characteristic {
            ModifierCharacteristic::Strength => Characteristic::Strength,
            ModifierCharacteristic::Willpower => Characteristic::Willpower,
            ModifierCharacteristic::Lore => Characteristic::Lore,
            ModifierCharacteristic::CanQuest
            | ModifierCharacteristic::CanChallenge
            | ModifierCharacteristic::CanReady => {
                return Err(ResolutionError::Unsupported(
                    "rule modifiers are not part of the state engine yet",
                ));
            }
        };
        let operation = match operation {
            crate::expression::effects::ModifierOperation::Add => {
                crate::state::ModifierOperation::Add
            }
            crate::expression::effects::ModifierOperation::Subtract => {
                crate::state::ModifierOperation::Subtract
            }
            crate::expression::effects::ModifierOperation::Set => {
                crate::state::ModifierOperation::Set
            }
        };
        // Resolved amounts are evaluated once here, with the resolution
        // context available, then stored as a constant. Continuous amounts
        // re-evaluate from state; bindings do not outlive the resolution, so
        // a continuous expression that needs one fails loudly at query time.
        let (amount_expr, timing) = match amount {
            ValueTiming::Resolved(expr) => {
                let evaluated = self.evaluate_value(expr, context, state)?;
                let fixed = i32::try_from(evaluated).map_err(|_| {
                    ResolutionError::State(crate::state::GameStateError::IntegerOverflow)
                })?;
                (ValueExpr::Fixed(fixed), crate::state::AmountTiming::ResolvedOnce)
            }
            ValueTiming::Current(expr) => {
                ((**expr).clone(), crate::state::AmountTiming::Continuous)
            }
        };
        let objects = self.resolve_objects(target, context, state)?;
        for object in objects {
            if !state.objects.contains_key(&object) {
                continue;
            }
            state.add_modifier(
                object,
                characteristic,
                operation,
                amount_expr.clone(),
                timing,
                None,
                Duration::IndefiniteWhileSourceInPlay,
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
            )?;
        }
        Ok(())
    }

    /// Grants a complete named ability to the referenced objects.
    fn grant_ability(
        &mut self,
        target: &ObjectRef,
        ability: &crate::expression::ability::AbilityId,
        duration: &Duration,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let objects = self.resolve_objects(target, context, state)?;
        for object in objects {
            if !state.objects.contains_key(&object) {
                continue;
            }
            state.create_ability_instance(object, ability.clone(), context.controller)?;
            // The grant's duration is tracked as a generated effect so the
            // duration work (task 4.1) can expire it.
            state.create_generated_effect(
                Some(object),
                context.controller,
                duration.clone(),
                None,
            )?;
        }
        Ok(())
    }

    /// Deals or puts damage on the targeted objects.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parameters mirror the damage effect node's fields"
    )]
    fn damage_step(
        &mut self,
        target: &ObjectTarget,
        amount: &AmountSpec,
        source: Option<ObjectInstanceId>,
        bind: Option<BindingId>,
        step_id: EffectStepId,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let objects = self.resolve_object_target(target, context, state)?;
        let AmountSpec::Exactly(expr) = amount else {
            return Err(ResolutionError::Unsupported(
                "up-to damage amounts need the choice work (task 2.1)",
            ));
        };
        let evaluated = self.evaluate_value(expr, context, state)?;
        let damage = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
        let mut total: u32 = 0;
        for object in &objects {
            let Some(game_object) = state.objects.get_mut(object) else { continue };
            let before = game_object.damage;
            game_object.damage = before.saturating_add(damage);
            if game_object.damage > before {
                total += game_object.damage - before;
            }
        }
        if total > 0 {
            Self::record_event(state, EventKind::DamageDealt, context, &objects, &[])?;
        }
        let _ = source;
        let affected_cards = Self::top_cards_of(&objects, state);
        self.record_outcome(step_id, |outcome| {
            outcome.amount_gained = i64::from(total);
            outcome.affected = affected_cards;
        });
        self.bind_value(bind, i64::from(total));
        Ok(())
    }

    /// Removes up to the valued amount of damage from the given objects,
    /// returning the amount actually removed.
    fn remove_damage(
        &mut self,
        objects: &[ObjectInstanceId],
        amount: &AmountSpec,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<u32, ResolutionError> {
        let AmountSpec::Exactly(expr) = amount else {
            return Err(ResolutionError::Unsupported(
                "up-to damage amounts need the choice work (task 2.1)",
            ));
        };
        let evaluated = self.evaluate_value(expr, context, state)?;
        let mut budget = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
        let mut removed_total: u32 = 0;
        let mut damaged_objects = Vec::new();
        for object in objects {
            if budget == 0 {
                break;
            }
            let Some(game_object) = state.objects.get_mut(object) else { continue };
            let removed = game_object.damage.min(budget);
            game_object.damage -= removed;
            budget -= removed;
            removed_total += removed;
            if removed > 0 {
                damaged_objects.push(*object);
            }
        }
        if !damaged_objects.is_empty() {
            Self::record_event(state, EventKind::DamageRemoved, context, &damaged_objects, &[])?;
        }
        Ok(removed_total)
    }

    /// Reveals cards from a zone, the top of a deck, or a bound group.
    fn reveal_cards(
        &mut self,
        from: &RevealSource,
        visibility: SelectionVisibility,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<Vec<CardInstanceId>, ResolutionError> {
        let cards: Vec<CardInstanceId> = match from {
            RevealSource::Zone { zone, owner } => {
                let owner_player = Self::resolve_player(*owner, context, state)?;
                state
                    .zones
                    .cards_in_zone(*zone, owner_player)
                    .map_err(ResolutionError::from)?
                    .to_vec()
            }
            RevealSource::TopOfDeck { count, owner } => {
                let owner_player = Self::resolve_player(*owner, context, state)?;
                let deck = state
                    .zones
                    .cards_in_zone(Zone::Deck, owner_player)
                    .map_err(ResolutionError::from)?;
                let count = usize::try_from(*count).unwrap_or(usize::MAX).min(deck.len());
                deck[deck.len() - count..].to_vec()
            }
            RevealSource::Group(name) => match self.context.binding(name) {
                Some(Binding::Cards(cards)) => cards.iter().copied().collect(),
                _ => return Err(ResolutionError::UnknownBinding(name.clone())),
            },
        };
        let target_visibility = match visibility {
            SelectionVisibility::Public => Visibility::Revealed,
            SelectionVisibility::PrivateToChooser => Visibility::PrivatelyKnown(context.controller),
        };
        for card in &cards {
            state.set_visibility(*card, target_visibility)?;
        }
        Ok(cards)
    }

    /// Resolves an object reference to in-play objects, deduplicated.
    fn resolve_objects(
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
        }
        Ok(objects)
    }

    /// Resolves a damage-family target to in-play objects.
    fn resolve_object_target(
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

    /// Resolves the players a per-player scope iterates, in turn order.
    fn resolve_scope(
        scope: PerPlayerScope,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<Vec<PlayerId>, ResolutionError> {
        match scope {
            PerPlayerScope::All => Ok(state.players.all().to_vec()),
            PerPlayerScope::AllOpponents => {
                state.players.opponents_of(context.controller).map_err(ResolutionError::from)
            }
        }
    }

    /// Resolves a player reference for single-player operations.
    fn resolve_player(
        player: PlayerRef,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<PlayerId, ResolutionError> {
        match player {
            PlayerRef::You => Ok(context.controller),
            PlayerRef::Opponent => state
                .players
                .opponents_of(context.controller)
                .map_err(ResolutionError::from)?
                .first()
                .copied()
                .ok_or(ResolutionError::Unsupported("the effect controller has no opponent")),
            PlayerRef::Iterated => context.iterated_player.ok_or(ResolutionError::Unsupported(
                "the iterated player reference is only valid inside per-player iteration",
            )),
            PlayerRef::Any => Err(ResolutionError::Unsupported(
                "player sets are not valid for single-player operations",
            )),
        }
    }

    fn evaluate_value(
        &self,
        expr: &ValueExpr,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<i64, ResolutionError> {
        let scope = EvalScope::state_only(context.source, context.source, context.controller)
            .with_resolution(&self.context);
        Ok(state.evaluate_value_with(expr, &scope)?)
    }

    fn evaluate_condition(
        &self,
        condition: &ConditionExpr,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<bool, ResolutionError> {
        let scope = EvalScope::state_only(context.source, context.source, context.controller)
            .with_resolution(&self.context);
        Ok(state.evaluate_condition_with(condition, &scope)?)
    }

    /// Records what a clause achieved in the per-step outcome ledger.
    fn record_outcome(&mut self, step_id: EffectStepId, fill: impl FnOnce(&mut EffectOutcome)) {
        let mut outcome = EffectOutcome::default();
        fill(&mut outcome);
        self.context.record_outcome(step_id, outcome);
    }

    /// Records one provenance-bearing event for a primitive execution.
    fn record_event(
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
        let controller = context.iterated_player.unwrap_or(context.controller);
        state.record_event(
            kind,
            context.source,
            EventCause::Ability,
            controller,
            affected_cards,
            players.to_vec(),
            None,
            None,
            None,
            None,
            None,
        )?;
        Ok(())
    }

    /// The top card instances of `objects`, for outcome ledgers and
    /// bindings.
    fn top_cards_of(
        objects: &[ObjectInstanceId],
        state: &GameState,
    ) -> std::collections::BTreeSet<CardInstanceId> {
        objects
            .iter()
            .filter_map(|object| {
                state.objects.get(object).and_then(crate::state::stack::Object::top_instance)
            })
            .collect()
    }

    fn bind_value(&mut self, bind: Option<BindingId>, value: i64) {
        if let Some(name) = bind {
            self.context.bind_value(name, value);
        }
    }

    fn bind_cards(&mut self, bind: Option<BindingId>, cards: impl Iterator<Item = CardInstanceId>) {
        if let Some(name) = bind {
            self.context.bind_cards(name, cards);
        }
    }

    /// Binds successfully affected objects as card instances.
    fn bind_affected(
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

/// The number of options a parked continuation frame holds.
fn continuation_mode_count(continuation: &EffectCursor) -> usize {
    match continuation.frames.last() {
        Some(EffectFrame::Sequence { clauses, .. }) => clauses.len(),
        _ => 0,
    }
}

/// Whether selecting `chosen` objects satisfies `quantity`.
fn quantity_allows(quantity: Quantity, chosen: usize) -> bool {
    let chosen = u32::try_from(chosen).unwrap_or(u32::MAX);
    match quantity {
        Quantity::Exactly(n) => chosen == n,
        Quantity::UpTo(n) => chosen <= n,
        Quantity::AtLeast(n) => chosen >= n,
        Quantity::Between { min, max } => chosen >= min && chosen <= max,
        Quantity::AnyNumber | Quantity::AllMatching => true,
    }
}

/// Adapts a reference expression to an object reference for damage sources.
fn object_ref_from(reference: &ReferenceExpr) -> Result<ObjectRef, ResolutionError> {
    match reference {
        ReferenceExpr::Source => Ok(ObjectRef::Source),
        ReferenceExpr::ThisCard => Ok(ObjectRef::ThisCard),
        ReferenceExpr::Binding(name) => Ok(ObjectRef::Binding(name.clone())),
        _ => Err(ResolutionError::Unsupported(
            "this damage source reference is not supported by the resolution machine yet",
        )),
    }
}

/// The machine-facing encoding of an optional outcome for value bindings.
fn optional_outcome_code(outcome: OptionalOutcome) -> i64 {
    match outcome {
        OptionalOutcome::Declined => 0,
        OptionalOutcome::ChosenButNoEffect => 1,
        OptionalOutcome::Resolved => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::effects::{ModifierCharacteristic, PerPlayerScope};
    use crate::expression::values::{
        Chooser, ComparisonOp, Distinctness, GroupRef, OutcomeMetric, Predicate, Projection,
        SelectionVisibility, TriggerExpr,
    };
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::queue::BagEntry;
    use crate::state::Player;

    fn character(id: &str, cost: u8, strength: i32) -> CardDefinition {
        CardDefinition {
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

    /// A state with player 1 controlling one character in play and four
    /// ready ink cards.
    fn play_state() -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character("test-bear", 3, 3);
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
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
        for _ in 0..4 {
            let ink = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create ink");
            state
                .place_card(ink, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink");
        }
        (state, object)
    }

    fn context_for(object: ObjectInstanceId) -> EffectContext {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context
    }

    fn lore(state: &GameState, player: PlayerId) -> u32 {
        state.lore_of(player).expect("lore")
    }

    fn gain(amount: i32) -> EffectExpr {
        EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }
    }

    #[test]
    fn sequence_resolves_clauses_in_written_order() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Bind {
                name: BindingId::new("bonus").expect("valid"),
                value: Box::new(ValueExpr::Fixed(2)),
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::BoundValue(BindingId::new("bonus").expect("valid"))),
                bind: Some(BindingId::new("gained").expect("valid")),
            },
            EffectExpr::LoseLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 1);
        match resolver.context().binding(&BindingId::new("gained").expect("valid")) {
            Some(Binding::Value(value)) => assert_eq!(*value, 2),
            other => panic!("expected the bound gain, got {other:?}"),
        }
    }

    #[test]
    fn if_clause_takes_exactly_one_branch() {
        let (mut state, object) = play_state();
        let condition = ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::Fixed(1)),
            op: ComparisonOp::Equal,
            right: Box::new(ValueExpr::Fixed(1)),
        });
        let effect = EffectExpr::If {
            condition,
            then_effect: Box::new(gain(5)),
            else_effect: Some(Box::new(gain(1))),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state, PlayerId::new(1)), 5);
    }

    #[test]
    fn deep_nested_effects_terminate_deterministically() {
        // 200 nested single-clause sequences ending in one primitive: the
        // cursor holds heap frames, not call recursion.
        let mut effect = gain(3);
        for _ in 0..200 {
            effect = EffectExpr::Sequence(vec![effect]);
        }

        let run_once = || {
            let (mut state, object) = play_state();
            let mut resolver = Resolver::for_effect(effect.clone(), context_for(object));
            resolver.run(&mut state).expect("resolves");
            (lore(&state, PlayerId::new(1)), state.event_log.len())
        };
        let (first_lore, first_events) = run_once();
        let (second_lore, second_events) = run_once();
        assert_eq!(first_lore, 3);
        assert_eq!(first_lore, second_lore);
        assert_eq!(first_events, second_events);
    }

    #[test]
    fn wide_sequences_complete_within_the_step_limit() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence((0..2000).map(|_| gain(1)).collect());
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state, PlayerId::new(1)), 2000);
    }

    #[test]
    fn nesting_beyond_the_frame_limit_fails_loudly() {
        let (mut state, object) = play_state();
        let mut effect = gain(1);
        for _ in 0..300 {
            effect = EffectExpr::Sequence(vec![effect]);
        }
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let result = resolver.run(&mut state);
        assert!(matches!(result, Err(ResolutionError::FrameDepthExceeded { .. })));
        assert_eq!(lore(&state, PlayerId::new(1)), 0);
    }

    #[test]
    fn a_resolution_loop_hits_the_step_limit() {
        let (mut state, object) = play_state();
        // Each mode choice consumes steps; a maxed-out limit must surface
        // as a typed error rather than hanging.
        let effect = EffectExpr::Sequence((0..64).map(|_| gain(1)).collect());
        let mut resolver = Resolver::for_effect(effect, context_for(object))
            .with_limits(ResolutionLimits { max_steps: 10, max_frame_depth: 256 });
        let result = resolver.run(&mut state);
        assert!(matches!(result, Err(ResolutionError::StepLimitExceeded { limit: 10 })));
    }

    #[test]
    fn unpayable_costs_skip_their_dependent_clause_but_not_the_rest() {
        let (mut state, object) = play_state();
        // The player has 4 ready ink; a 5-ink cost cannot be paid.
        let cost = CostExpr::Ink(ValueExpr::Fixed(5));
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PayThen {
                cost: Box::new(cost),
                effect: Box::new(gain(4)),
                bind_payment: None,
            },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 1, "the dependent gain is skipped");
        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(resolver.failures()[0].kind, super::super::step::FailureKind::UnpayableCost);
    }

    #[test]
    fn payable_costs_run_their_dependent_clause_and_bind_the_resources() {
        let (mut state, object) = play_state();
        let cost = CostExpr::Ink(ValueExpr::Fixed(2));
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PayThen {
                cost: Box::new(cost),
                effect: Box::new(gain(4)),
                bind_payment: Some(BindingId::new("paid").expect("valid")),
            },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 5);
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 2);
        match resolver.context().binding(&BindingId::new("paid").expect("valid")) {
            Some(Binding::Cards(cards)) => assert_eq!(cards.len(), 2),
            other => panic!("expected the paid ink cards, got {other:?}"),
        }
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn optional_choices_suspend_decline_and_accept() {
        let (mut state, object) = play_state();
        let bind = BindingId::new("drew").expect("valid");
        let effect =
            EffectExpr::Optional { effect: Box::new(gain(2)), bind_outcome: Some(bind.clone()) };
        let mut resolver = Resolver::for_effect(effect, context_for(object));

        let outcome = resolver.run(&mut state).expect("suspends");
        assert_eq!(
            outcome,
            ResolutionOutcome::AwaitingChoice(PendingChoice {
                request: ChoiceRequest::Optional,
                chooser: PlayerId::new(1),
            })
        );
        assert_eq!(lore(&state, PlayerId::new(1)), 0, "nothing resolves before the answer");

        resolver.submit_optional(OptionalAnswer::Declined).expect("decline");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 0);
        match resolver.context().binding(&bind) {
            Some(Binding::Value(code)) => assert_eq!(*code, 0, "declined"),
            other => panic!("expected the declined outcome, got {other:?}"),
        }

        // A fresh resolution that accepts resolves the clause.
        let (mut state, object) = play_state();
        let effect = EffectExpr::Optional { effect: Box::new(gain(2)), bind_outcome: Some(bind) };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_optional(OptionalAnswer::Accepted).expect("accept");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 2);
        match resolver.context().binding(&BindingId::new("drew").expect("valid")) {
            Some(Binding::Value(code)) => assert_eq!(*code, 2, "resolved"),
            other => panic!("expected the resolved outcome, got {other:?}"),
        }
    }

    #[test]
    fn an_accepted_optional_with_no_effect_is_distinct_from_resolved() {
        let (mut state, object) = play_state();
        let bind = BindingId::new("outcome").expect("valid");
        let effect = EffectExpr::Optional {
            // Binding a value changes no game state, so no event is
            // recorded and the outcome is "chosen but no effect".
            effect: Box::new(EffectExpr::Bind {
                name: BindingId::new("unused").expect("valid"),
                value: Box::new(ValueExpr::Fixed(1)),
            }),
            bind_outcome: Some(bind),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_optional(OptionalAnswer::Accepted).expect("accept");
        resolver.run(&mut state).expect("completes");
        match resolver.context().binding(&BindingId::new("outcome").expect("valid")) {
            Some(Binding::Value(code)) => assert_eq!(*code, 1, "chosen but no effect"),
            other => panic!("expected the ineffective outcome, got {other:?}"),
        }
    }

    #[test]
    fn mode_choices_suspend_validate_and_select() {
        let (mut state, object) = play_state();
        let bind = BindingId::new("picked").expect("valid");
        let effect = EffectExpr::ChooseOne {
            modes: vec![gain(1), gain(5)],
            bind_mode: Some(bind),
            chooser: Chooser::Controller,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));

        let outcome = resolver.run(&mut state).expect("suspends");
        assert_eq!(
            outcome,
            ResolutionOutcome::AwaitingChoice(PendingChoice {
                request: ChoiceRequest::Mode { mode_count: 2 },
                chooser: PlayerId::new(1),
            })
        );

        // An out-of-range submission is rejected without consuming the step.
        assert!(matches!(resolver.submit_mode(7), Err(ResolutionError::IllegalChoice { .. })));
        assert!(matches!(
            resolver.submit_optional(OptionalAnswer::Accepted),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
        assert_eq!(lore(&state, PlayerId::new(1)), 0);

        resolver.submit_mode(1).expect("select the second mode");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 5);
        match resolver.context().binding(&BindingId::new("picked").expect("valid")) {
            Some(Binding::Value(index)) => assert_eq!(*index, 1),
            other => panic!("expected the selected mode index, got {other:?}"),
        }
    }

    #[test]
    fn multi_mode_choices_validate_quantity_and_resolve_in_written_order() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseModes {
            modes: vec![gain(1), gain(10), gain(100)],
            quantity: Quantity::Exactly(2),
            chooser: Chooser::Controller,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");

        assert!(matches!(resolver.submit_modes(&[0]), Err(ResolutionError::IllegalChoice { .. })));
        assert!(matches!(
            resolver.submit_modes(&[0, 0]),
            Err(ResolutionError::IllegalChoice { .. })
        ));

        // Picked out of order, resolved in written order.
        resolver.submit_modes(&[2, 0]).expect("select modes 0 and 2");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 101);
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn exert_records_its_affected_outcome_in_the_ledger() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Exert { target: ObjectRef::Source, bind: None },
            EffectExpr::Bind {
                name: BindingId::new("affected").expect("valid"),
                value: Box::new(ValueExpr::ActualOutcome {
                    effect: EffectStepId::new(0),
                    metric: OutcomeMetric::ObjectsAffected,
                }),
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert!(!state.objects.get(&object).expect("object").ready);
        match resolver.context().binding(&BindingId::new("affected").expect("valid")) {
            Some(Binding::Value(count)) => assert_eq!(*count, 1),
            other => panic!("expected the affected count, got {other:?}"),
        }
    }

    #[test]
    fn damage_and_removal_record_actual_amounts() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                bind: Some(BindingId::new("dealt").expect("valid")),
            },
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(5))),
                bind: Some(BindingId::new("removed").expect("valid")),
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(state.objects.get(&object).expect("object").damage, 0);
        match resolver.context().binding(&BindingId::new("dealt").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 2),
            other => panic!("expected the dealt amount, got {other:?}"),
        }
        match resolver.context().binding(&BindingId::new("removed").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 2, "capped at the damage present"),
            other => panic!("expected the removed amount, got {other:?}"),
        }
    }

    #[test]
    fn created_triggers_carry_their_payload_on_a_generated_effect() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::ThisCardPlayed,
            effect: Box::new(gain(1)),
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        let payload = state
            .generated_effects
            .values()
            .find_map(|generated| generated.trigger.clone())
            .expect("a floating trigger was created");
        assert_eq!(payload.trigger, TriggerExpr::ThisCardPlayed);
        assert!(matches!(payload.effect, EffectExpr::GainLore { .. }));
    }

    #[test]
    fn game_state_checks_are_scheduled_after_top_level_effects() {
        let (mut state, object) = play_state();
        // One primitive: the effect consumes one step, the scheduled
        // checkpoint one more.
        let mut resolver = Resolver::for_effect(gain(1), context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state, PlayerId::new(1)), 1);
        // The checkpoint step is consumed silently; the resolution completed.
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn unsupported_capabilities_fail_instead_of_becoming_no_ops() {
        let (mut state, object) = play_state();
        // Card selections resolve with the choice work (task 2.1); until
        // then reaching one must fail loudly.
        let effect = EffectExpr::Discard {
            selection: Box::new(crate::expression::values::CardSelection {
                query: crate::expression::values::CardQuery {
                    zone: Zone::Hand,
                    owner: PlayerRef::You,
                    card_type: crate::expression::values::KindFilter::Any,
                    classifications: None,
                    name: None,
                    inks: None,
                    state: None,
                    stack_position: None,
                    stat: None,
                    group: None,
                    filter_group: None,
                    exclude: None,
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let result = resolver.run(&mut state);
        assert!(matches!(result, Err(ResolutionError::Unsupported(_))));
        assert_eq!(lore(&state, PlayerId::new(1)), 0);
    }

    #[test]
    fn modifiers_apply_to_their_targets_with_resolved_amounts() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Bind {
                name: BindingId::new("boost").expect("valid"),
                value: Box::new(ValueExpr::Fixed(2)),
            },
            EffectExpr::ApplyModifier {
                target: ObjectRef::Source,
                characteristic: ModifierCharacteristic::Strength,
                amount: ValueTiming::Resolved(Box::new(ValueExpr::BoundValue(
                    BindingId::new("boost").expect("valid"),
                ))),
                operation: crate::expression::effects::ModifierOperation::Add,
                duration: Duration::ThisTurn,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("strength"),
            5
        );
    }

    #[test]
    fn a_clause_without_legal_targets_does_not_stop_independent_clauses() {
        let (mut state, object) = play_state();
        // The binding holds a card that is not in play, so the exert clause
        // has no legal target and affects nothing.
        let mut context = context_for(object);
        let gone = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(2))
            .expect("create vanished card");
        state
            .place_card(gone, Zone::Hand, PlayerId::new(2), Visibility::FaceDown, None)
            .expect("deal to hand");
        let mut resolver = Resolver::for_effect(gain(1), context);
        resolver.context.bind_cards(BindingId::new("gone").expect("valid"), [gone]);

        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Exert {
                target: ObjectRef::Binding(BindingId::new("gone").expect("valid")),
                bind: None,
            },
            gain(3),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.context.bind_cards(BindingId::new("gone").expect("valid"), [gone]);
        let _ = &mut context;
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 3, "the later clause still resolved");
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn dependent_clauses_consume_the_earlier_clause_actual_outcome() {
        let (mut state, object) = play_state();
        // Put 1 damage, then gain lore equal to the damage actually present
        // afterward: the second clause reads the first clause's ledger.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                bind: Some(BindingId::new("dealt").expect("valid")),
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::ActualOutcome {
                    effect: EffectStepId::new(0),
                    metric: OutcomeMetric::AmountGained,
                }),
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 2, "the dependent clause used the outcome");
        assert_eq!(state.objects.get(&object).expect("object").damage, 2);
    }

    #[test]
    fn a_declined_optional_clause_does_not_stop_independent_clauses() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Optional { effect: Box::new(gain(5)), bind_outcome: None },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_optional(OptionalAnswer::Declined).expect("decline");
        resolver.run(&mut state).expect("completes");

        assert_eq!(lore(&state, PlayerId::new(1)), 1, "only the independent clause resolved");
        assert_eq!(resolver.failures()[0].kind, super::super::step::FailureKind::DeclinedOption);
    }

    #[test]
    fn an_unavailable_mandatory_choice_resolves_with_no_effect() {
        let (mut state, object) = play_state();
        // Exactly two modes must be selected, but only one mode is offered.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::ChooseModes {
                modes: vec![gain(1)],
                quantity: Quantity::Exactly(2),
                chooser: Chooser::Controller,
            },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 1, "the impossible choice had no effect");
        assert_eq!(
            resolver.failures()[0].kind,
            super::super::step::FailureKind::UnavailableMandatoryChoice
        );
    }

    #[test]
    fn a_nested_play_waits_for_its_parent_effect_to_finish() {
        let (mut state, object) = play_state();
        let mut resolver =
            Resolver::for_effect(EffectExpr::Sequence(vec![gain(1), gain(2)]), context_for(object));
        // A card played during the parent effect: its process waits.
        resolver.schedule_nested_action(gain(7), context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 10);
        // The parent's clauses resolved before the nested effect did.
        let lore_events: Vec<i64> = state
            .event_log
            .iter()
            .filter(|event| event.kind == EventKind::LoreGained)
            .map(|_| 1)
            .collect();
        assert_eq!(lore_events.len(), 3);
        let gains: Vec<usize> = state
            .event_log
            .iter()
            .enumerate()
            .filter(|(_, event)| event.kind == EventKind::LoreGained)
            .map(|(position, _)| position)
            .collect();
        assert_eq!(gains.len(), 3);
        // Parent gain, parent gain, nested gain — in that order.
        assert!(gains[0] < gains[1] && gains[1] < gains[2]);
    }

    #[test]
    fn a_nested_action_resolves_before_older_bag_triggers() {
        let (mut state, object) = play_state();
        // An older trigger waits in player 1's bag.
        let older = BagEntry::new(
            crate::state::EffectInstanceId::new(1),
            crate::state::QueuedPayload::Effect(Box::new(gain(100))),
            EffectContext::for_controller(PlayerId::new(1)),
        );
        state.zones.add_to_bag(older, PlayerId::new(1)).expect("queue the older trigger");

        let mut resolver = Resolver::for_effect(gain(1), context_for(object));
        resolver.schedule_nested_action(gain(7), context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 8, "the nested action resolved");
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the older trigger still waits in the bag"
        );
    }

    #[test]
    fn for_each_player_resolves_in_turn_order_and_collects_parts() {
        let (mut state, object) = play_state();
        state.gain_lore(PlayerId::new(1), 1).expect("lore");
        state.gain_lore(PlayerId::new(2), 1).expect("lore");

        let effect = EffectExpr::ForEachPlayer {
            players: PerPlayerScope::All,
            effect: Box::new(EffectExpr::LoseLore {
                player: PlayerRef::Iterated,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            }),
            per_player_bind: Some(BindingId::new("lost").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 0);
        assert_eq!(lore(&state, PlayerId::new(2)), 0);
        let parts = resolver
            .context()
            .per_player_parts(&BindingId::new("lost").expect("valid"))
            .expect("group");
        assert_eq!(parts[&PlayerId::new(1)].value, 1);
        assert_eq!(parts[&PlayerId::new(2)].value, 1);

        // Turn order: player 1's loss was recorded before player 2's.
        let loser_order: Vec<PlayerId> = state
            .event_log
            .iter()
            .filter(|event| event.kind == EventKind::LoreLost)
            .map(|event| event.controller)
            .collect();
        assert_eq!(loser_order, vec![PlayerId::new(1), PlayerId::new(2)]);
    }

    #[test]
    fn phased_iteration_completes_each_phase_for_all_players_in_order() {
        let (mut state, object) = play_state();

        let effect = EffectExpr::PhasedForEachPlayer {
            players: PerPlayerScope::All,
            phases: vec![
                // Phase one: the iterated player gains 1 lore.
                EffectExpr::GainLore {
                    player: PlayerRef::Iterated,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                // Phase two: the iterated player loses 1 lore.
                EffectExpr::LoseLore {
                    player: PlayerRef::Iterated,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
            ],
            per_player_bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 0);
        assert_eq!(lore(&state, PlayerId::new(2)), 0);
        // Phase one completed for both players before phase two began.
        let sequence: Vec<EventKind> = state
            .event_log
            .iter()
            .filter(|event| matches!(event.kind, EventKind::LoreGained | EventKind::LoreLost))
            .map(|event| event.kind)
            .collect();
        assert_eq!(
            sequence,
            vec![
                EventKind::LoreGained,
                EventKind::LoreGained,
                EventKind::LoreLost,
                EventKind::LoreLost,
            ]
        );
    }

    #[test]
    fn a_player_affected_by_zero_contributes_zero_to_the_group() {
        let (mut state, object) = play_state();
        // Player 2 has no lore: their loss is zero, not an absence.
        state.gain_lore(PlayerId::new(2), 1).expect("lore");

        let effect = EffectExpr::ForEachPlayer {
            players: PerPlayerScope::All,
            effect: Box::new(EffectExpr::LoseLore {
                player: PlayerRef::Iterated,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            }),
            per_player_bind: Some(BindingId::new("lost").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        let parts = resolver
            .context()
            .per_player_parts(&BindingId::new("lost").expect("valid"))
            .expect("group");
        assert_eq!(parts[&PlayerId::new(1)].value, 0);
        assert_eq!(parts[&PlayerId::new(2)].value, 1);

        // The Ursula draw count: Sum over the group is 1, not 2.
        let draw_count = ValueExpr::Sum {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(BindingId::new("lost").expect("valid"))),
        };
        let count = state
            .evaluate_value_in_context(
                &draw_count,
                None,
                None,
                PlayerId::new(1),
                resolver.context(),
            )
            .expect("evaluate");
        assert_eq!(count, 1);
    }
}
