//! The resolution loop: consuming scheduled steps against game state.
//!
//! The machine never recurses through the effect tree. Effect work advances
//! one clause at a time through an [`EffectCursor`]; nested sequences push
//! frames, and completion pops them. When a clause hands control to a
//! payment or a choice, it yields a step that owns the remaining work, so
//! the parent cursor is never parked mid-tree: the yielded step carries the
//! parent's remaining clauses below the payment or choice that must resolve
//! first.

use std::collections::{BTreeSet, VecDeque};

use crate::expression::ability::{ConditionTiming, TriggeredAbility};
use crate::expression::cost::{CostExpr, Placement};
use crate::expression::effects::{
    AmountSpec, DestinationOwner, EffectExpr, EffectPlayCost, ModifierCharacteristic, ObjectRef,
    ObjectTarget, OptionalOutcome, PerPlayerScope, RevealSource, ValueTiming,
};
use crate::expression::keyword::KeywordKind;
use crate::expression::values::{
    BindingId, CardSelection, ChallengeDeclarationParticipation, Characteristic, Chooser,
    ConditionExpr, Distinctness, Duration, EffectStepId, EventKind, PaymentPurpose, PlayerRef,
    Quantity, ReferenceExpr, SelectionVisibility, ShuffleScope, UsagePolicy, ValueExpr, Zone,
};
use crate::state::events::EventCause;
use crate::state::planner::{
    pay_cost, DeterministicChoices, PaymentChoices, PaymentContext, PaymentRecord,
};
use crate::state::queue::EffectContext;
use crate::state::EvalScope;
use crate::state::{
    Binding, CardInstanceId, EffectOutcome, GameEndReason, GameResult, GameState, ObjectInstanceId,
    PlayerId, ResolutionContext, Visibility,
};

use super::error::ResolutionError;
use super::step::{
    ChoiceAnswer, ChoiceRequest, EffectCursor, EffectFrame, FrameOutcomeBinding, OptionalAnswer,
    PendingChoice, PendingPayment, ResolutionOutcome, ResolutionStep, SelectionAction,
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
    /// The choice resolved; the continuation runs.
    Ran,
    /// The choice requeued follow-up work that owns the continuation.
    Requeued,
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
    /// How many event-log entries the trigger scan has processed; only new
    /// events queue triggers.
    scanned_events: usize,
    /// Replacement instances already applied to the node currently being
    /// proposed: one application per event, and duplicates do not stack.
    applied_replacements: BTreeSet<crate::state::EffectInstanceId>,
    context: ResolutionContext,
    limits: ResolutionLimits,
    steps_consumed: usize,
    failures: Vec<super::step::RecordedFailure>,
}

#[derive(Clone, Copy)]
struct TriggerWatcher<'a> {
    object_id: ObjectInstanceId,
    controller: PlayerId,
    definition: &'a crate::schema::CardDefinition,
    source_left_play: bool,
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
            scanned_events: 0,
            applied_replacements: BTreeSet::new(),
            context: ResolutionContext::new(),
            limits: ResolutionLimits::default(),
            steps_consumed: 0,
            failures: Vec::new(),
        }
    }

    /// Builds a resolver for `effect` whose trigger scan starts at
    /// `watermark`, the event-log length when the enclosing turn action
    /// began. Only events the action commits are scanned, so a mid-game
    /// resolution never re-queues historical triggers.
    #[must_use]
    pub fn for_effect_with_watermark(
        effect: EffectExpr,
        context: EffectContext,
        watermark: usize,
    ) -> Self {
        let mut resolver = Self::for_effect(effect, context);
        resolver.scanned_events = watermark;
        resolver
    }

    /// Builds a resolver that runs only official checkpoint work: a
    /// game-state check followed by the bag barrier where queued triggers
    /// resolve (CR 1.8.1, CR 7.7). Turn actions run one of these after each
    /// commit; `watermark` is the event-log length captured before the
    /// action's events were recorded.
    #[must_use]
    pub fn for_turn_checkpoints(watermark: usize) -> Self {
        Self {
            pending: VecDeque::from([ResolutionStep::GameStateCheck, ResolutionStep::BagBarrier]),
            nested: VecDeque::new(),
            scanned_events: watermark,
            applied_replacements: BTreeSet::new(),
            context: ResolutionContext::new(),
            limits: ResolutionLimits::default(),
            steps_consumed: 0,
            failures: Vec::new(),
        }
    }

    /// Builds a resolver that runs only a game-state check: the
    /// checkpointed fixpoint over new events, without a bag barrier
    /// (CR 1.8.1). The turn machine uses this where the official process
    /// checks state but resolves the bag later, such as the Ready step of
    /// the Start-of-Turn Phase (CR 3.2.1.4, CR 3.2.2.3).
    #[must_use]
    pub fn for_state_check(watermark: usize) -> Self {
        Self {
            pending: VecDeque::from([ResolutionStep::GameStateCheck]),
            nested: VecDeque::new(),
            scanned_events: watermark,
            applied_replacements: BTreeSet::new(),
            context: ResolutionContext::new(),
            limits: ResolutionLimits::default(),
            steps_consumed: 0,
            failures: Vec::new(),
        }
    }

    /// Overrides whether completing this resolution schedules a duration
    /// checkpoint, game-state check, and bag barrier. The turn machine
    /// clears this for an action card's effect, whose follow-up work (the
    /// move to the discard, then the checkpoints) runs in official order.
    pub fn set_schedules_check(&mut self, schedules_check: bool) {
        if let Some(ResolutionStep::Effect { cursor }) = self.pending.front_mut() {
            cursor.schedules_check = schedules_check;
        }
    }

    /// Attaches the usage receipt a completed resolution consumes, for
    /// machine-scheduled ability work (CR 6.1.13.2).
    pub fn set_usage_completion(&mut self, key: crate::state::UsageKey, policy: UsagePolicy) {
        if let Some(ResolutionStep::Effect { cursor }) = self.pending.front_mut() {
            cursor.usage_completion = Some((key, policy));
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
            Some(ResolutionStep::Choice { request, answer: None, chooser, .. }) => {
                Some(PendingChoice { request: request.clone(), chooser: *chooser })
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
        let unique = indices.iter().collect::<BTreeSet<_>>();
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

    /// The payment currently waiting for a cost-branch submission, if any.
    #[must_use]
    pub fn pending_payment(&self) -> Option<PendingPayment> {
        match self.pending.front() {
            Some(ResolutionStep::Payment { cost, continuation, branch: None, .. }) => {
                Some(PendingPayment { cost: cost.clone(), payer: continuation.context.controller })
            }
            _ => None,
        }
    }

    /// Submits the [`CostExpr::OneOf`] branch to pay.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no payment is pending, the cost has
    /// no branches, or the index is out of range.
    pub fn submit_cost_branch(&mut self, index: usize) -> Result<(), ResolutionError> {
        let Some(ResolutionStep::Payment { cost, branch: slot, .. }) = self.pending.front_mut()
        else {
            return Err(ResolutionError::NoPendingChoice);
        };
        let CostExpr::OneOf(branches) = &**cost else {
            return Err(ResolutionError::ChoiceMismatch {
                pending: Box::new(ChoiceRequest::CostBranch { branch_count: 0 }),
            });
        };
        if index >= branches.len() {
            return Err(ResolutionError::IllegalChoice { reason: "branch index out of range" });
        }
        if slot.is_some() {
            return Err(ResolutionError::IllegalChoice {
                reason: "the pending payment already has a branch",
            });
        }
        *slot = Some(index);
        Ok(())
    }

    /// Submits the cards chosen for a pending card selection.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no card selection is pending, a card
    /// is outside the offered candidates, the count violates the quantity,
    /// or duplicates are submitted for a distinct selection.
    pub fn submit_cards(&mut self, cards: &[CardInstanceId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Cards { candidates, quantity } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if cards.iter().any(|card| !candidates.contains(card)) {
            return Err(ResolutionError::IllegalChoice {
                reason: "a submitted card is not among the offered candidates",
            });
        }
        let unique = cards.iter().collect::<BTreeSet<_>>();
        if unique.len() != cards.len() {
            return Err(ResolutionError::IllegalChoice { reason: "duplicate card submission" });
        }
        if !quantity_allows(quantity, cards.len()) {
            return Err(ResolutionError::IllegalChoice { reason: "count violates the quantity" });
        }
        self.submit(
            &ChoiceRequest::Cards { candidates, quantity },
            ChoiceAnswer::Cards(cards.to_vec()),
        )
    }

    /// Submits the players chosen for a pending player selection.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no player selection is pending, a
    /// player is outside the offered candidates, or the count violates the
    /// quantity.
    pub fn submit_players(&mut self, players: &[PlayerId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Players { candidates, quantity } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if players.iter().any(|player| !candidates.contains(player)) {
            return Err(ResolutionError::IllegalChoice {
                reason: "a submitted player is not among the offered candidates",
            });
        }
        if !quantity_allows(quantity, players.len()) {
            return Err(ResolutionError::IllegalChoice { reason: "count violates the quantity" });
        }
        self.submit(
            &ChoiceRequest::Players { candidates, quantity },
            ChoiceAnswer::Players(players.to_vec()),
        )
    }

    /// Submits the named card name.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no naming choice is pending or the
    /// name is not part of any loaded definition's namespace.
    pub fn submit_name(&mut self, name: &str, state: &GameState) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        if !matches!(pending.request, ChoiceRequest::Name) {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        }
        if !state.known_card_name(name) {
            return Err(ResolutionError::IllegalChoice {
                reason: "the named card is not in the loaded card namespace",
            });
        }
        self.submit(&ChoiceRequest::Name, ChoiceAnswer::Name(name.to_owned()))
    }

    /// Submits the ordering of the offered cards, from the bottom of the
    /// group to the top.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no ordering choice is pending or the
    /// submission is not a permutation of the offered cards.
    pub fn submit_ordering(&mut self, order: &[CardInstanceId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Ordering { cards } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        let mut sorted_submitted = order.to_vec();
        sorted_submitted.sort();
        let mut sorted_offered = cards.clone();
        sorted_offered.sort();
        if sorted_submitted != sorted_offered {
            return Err(ResolutionError::IllegalChoice {
                reason: "the submitted order is not a permutation of the offered cards",
            });
        }
        self.submit(&ChoiceRequest::Ordering { cards }, ChoiceAnswer::Ordering(order.to_vec()))
    }

    /// Submits which cards to mulligan.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no mulligan choice is pending or a
    /// submitted card is not in the offered hand.
    pub fn submit_mulligan(&mut self, cards: &[CardInstanceId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Mulligan { hand } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if cards.iter().any(|card| !hand.contains(card)) {
            return Err(ResolutionError::IllegalChoice {
                reason: "a submitted card is not in the offered hand",
            });
        }
        self.submit(&ChoiceRequest::Mulligan { hand }, ChoiceAnswer::Mulligan(cards.to_vec()))
    }

    /// Submits which applicable replacement rewrites the proposed node.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no replacement choice is pending or
    /// the chosen replacement was not offered.
    pub fn submit_replacement(
        &mut self,
        replacement_id: crate::state::EffectInstanceId,
    ) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Replacement { options } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if !options.contains(&replacement_id) {
            return Err(ResolutionError::IllegalChoice {
                reason: "the chosen replacement was not among the offered options",
            });
        }
        self.submit(
            &ChoiceRequest::Replacement { options },
            ChoiceAnswer::Replacement(replacement_id),
        )
    }

    /// Submits which pending bag ability to resolve.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no bag-ability choice is pending or
    /// the entry is not among the offered ones.
    pub fn submit_bag_ability(
        &mut self,
        effect_id: crate::state::EffectInstanceId,
    ) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::BagAbility { entries } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if !entries.contains(&effect_id) {
            return Err(ResolutionError::IllegalChoice {
                reason: "the selected ability is not among the offered bag entries",
            });
        }
        self.submit(&ChoiceRequest::BagAbility { entries }, ChoiceAnswer::BagAbility(effect_id))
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
            // The game has ended; no further resolution happens (CR 1.8.1).
            if state.result.is_some() {
                return Ok(ResolutionOutcome::Completed);
            }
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

    #[expect(
        clippy::too_many_lines,
        reason = "one match arm per scheduled step kind keeps dispatch readable"
    )]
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
            ResolutionStep::Payment { cost, bind_payment, continuation, branch } => {
                // An interactive OneOf cost waits for a branch submission
                // before the planner runs.
                if branch.is_none() {
                    if let CostExpr::OneOf(branches) = &*cost {
                        if branches.len() > 1 {
                            let pending = PendingPayment {
                                cost: cost.clone(),
                                payer: continuation.context.controller,
                            };
                            self.pending.push_front(ResolutionStep::Payment {
                                cost,
                                bind_payment,
                                continuation,
                                branch: None,
                            });
                            return Ok(StepResume::Suspend(ResolutionOutcome::AwaitingPayment(
                                pending,
                            )));
                        }
                    }
                }
                match Self::pay_for_effect(&cost, &continuation.context, state, branch)? {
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
            ResolutionStep::Choice {
                request,
                answer,
                mut continuation,
                bind_outcome,
                action,
                chooser,
            } => {
                let Some(answer) = answer else {
                    let pending = PendingChoice { request: request.clone(), chooser };
                    self.pending.push_front(ResolutionStep::Choice {
                        request,
                        answer: None,
                        continuation,
                        bind_outcome,
                        action,
                        chooser,
                    });
                    return Ok(StepResume::Suspend(ResolutionOutcome::AwaitingChoice(pending)));
                };
                match self.apply_choice(
                    answer,
                    &mut continuation,
                    bind_outcome.clone(),
                    action.as_ref(),
                    chooser,
                    state,
                )? {
                    ChoiceFlow::Ran => self.run_cursor_work(continuation, state),
                    ChoiceFlow::Requeued => Ok(StepResume::Continue),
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
            ResolutionStep::BagBarrier => self.run_bag_barrier(state),
            ResolutionStep::BagResolution { player, effect_id } => {
                self.run_bag_resolution(player, effect_id, state)
            }
            ResolutionStep::BagFinish { .. } => Ok(self.run_bag_finish()),
            ResolutionStep::GameStateCheck => {
                self.run_game_state_check(state)?;
                Ok(StepResume::Continue)
            }
            ResolutionStep::DurationCheckpoint => {
                Self::run_duration_checkpoint(state)?;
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
                // A bag ability's receipt is spent as its work completes —
                // before nested actions or a bag pass it schedules could
                // offer the same ability again (CR 6.1.13.2).
                if let Some((key, policy)) = cursor.usage_completion {
                    match policy {
                        UsagePolicy::OncePerTurn => state.mark_usage_used(key),
                        UsagePolicy::OncePerResolution => self.context.mark_receipt_used(key),
                        UsagePolicy::Unlimited => {}
                    }
                }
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
    ///
    /// Continuations that complete parked work (bag choices, answered
    /// selections) schedule nothing of their own; their owning steps queue
    /// the follow-up work.
    fn flush_completed_work(&mut self, schedules_check: bool) {
        let has_nested = !self.nested.is_empty();
        if !schedules_check && !has_nested {
            return;
        }
        self.pending.push_front(ResolutionStep::BagBarrier);
        for cursor in std::mem::take(&mut self.nested).into_iter().rev() {
            self.pending.push_front(ResolutionStep::NestedAction { cursor });
        }
        if schedules_check {
            self.pending.push_front(ResolutionStep::GameStateCheck);
            // Expiry runs ahead of the check so state-based results see the
            // post-expiry state (CR 1.8.1 checkpoint ordering).
            self.pending.push_front(ResolutionStep::DurationCheckpoint);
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
                    // outcome it owes before the parent frame resumes. A
                    // completed rewrite resets the per-node replacement set.
                    let was_replacement = cursor.top_frame_from_replacement();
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
                    if was_replacement {
                        self.applied_replacements.clear();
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
            // The replacement pipeline runs before the node occurs (CR 6.5):
            // self-replacements first, one application per node, duplicates
            // do not stack, and the affected player chooses among multiple
            // applicable replacements. A rewritten node executes the
            // replacement's clause instead of the proposed one; sibling
            // clauses continue as originally defined. The pipeline never
            // re-proposes its own output.
            if !cursor.top_frame_from_replacement() {
                let context = cursor.top_context();
                self.applied_replacements.clear();
                let candidates = self.applicable_replacements(&context, state)?;
                match candidates.len() {
                    0 => {}
                    1 => {
                        let chosen = candidates[0];
                        let _ = cursor.take_current_clause();
                        self.apply_node_replacement(chosen, cursor, state)?;
                        continue;
                    }
                    _ => {
                        // The affected player chooses which replacement
                        // rewrites this node; the choice step owns the
                        // remaining work.
                        let _ = cursor.take_current_clause();
                        let continuation = Self::sub_cursor(cursor, Vec::new());
                        let chooser = continuation.context.controller;
                        return Ok(CursorFlow::Yielded(Box::new(ResolutionStep::Choice {
                            request: ChoiceRequest::Replacement { options: candidates },
                            answer: None,
                            continuation,
                            bind_outcome: None,
                            action: None,
                            chooser,
                        })));
                    }
                }
            }
            let Some(clause) = cursor.take_current_clause() else { continue };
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
                    cards: BTreeSet::new(),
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
            // Completing the iteration does not complete any parent
            // sequence that follows it; only an empty frame stack means
            // the whole cursor is finished.
            return cursor.frames.is_empty();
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
            from_replacement: false,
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
            // Placeholders are rejected at game setup and can never reach
            // resolution; reaching this arm means a placeholder slipped
            // through, so it fails loudly instead of resolving as a no-op.
            EffectExpr::Unencoded { .. } => Err(ResolutionError::Unsupported(
                "an unencoded placeholder cannot resolve; encode the effect first",
            )),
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
                let chooser = context.controller;
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Choice {
                    request: ChoiceRequest::Optional,
                    answer: None,
                    continuation,
                    bind_outcome,
                    action: None,
                    chooser,
                })))
            }
            EffectExpr::ChooseOne { modes, bind_mode, chooser } => {
                let chooser = Self::resolve_chooser(chooser, &context, state)?;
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
                let mode_count = continuation_mode_count(&continuation);
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Choice {
                    request: ChoiceRequest::Mode { mode_count },
                    answer: None,
                    continuation,
                    bind_outcome: bind_mode,
                    action: None,
                    chooser,
                })))
            }
            EffectExpr::ChooseModes { modes, quantity, chooser } => {
                let chooser = Self::resolve_chooser(chooser, &context, state)?;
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
                let mode_count = continuation_mode_count(&continuation);
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Choice {
                    request: ChoiceRequest::Modes { mode_count, quantity },
                    answer: None,
                    continuation,
                    bind_outcome: None,
                    action: None,
                    chooser,
                })))
            }
            EffectExpr::PayThen { cost, effect, bind_payment } => {
                let continuation = Self::sub_cursor(cursor, vec![*effect]);
                Ok(ClauseFlow::Yield(Box::new(ResolutionStep::Payment {
                    cost,
                    bind_payment,
                    continuation,
                    branch: None,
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
            EffectExpr::ApplyModifier { target, characteristic, amount, operation, duration } => {
                if let ObjectRef::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        None,
                        SelectionAction::ApplyModifier {
                            characteristic,
                            amount,
                            operation,
                            duration,
                        },
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_objects(&target, &context, state)?;
                self.apply_modifier_to_objects(
                    objects,
                    characteristic,
                    &amount,
                    operation,
                    &duration,
                    &context,
                    state,
                )?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::GrantAbility { target, ability, duration } => {
                if let ObjectRef::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        None,
                        SelectionAction::GrantAbility { ability, duration },
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_objects(&target, &context, state)?;
                Self::grant_ability_to_objects(objects, &ability, &duration, &context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::GrantKeyword { target, keyword, duration } => {
                if let ObjectRef::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        None,
                        SelectionAction::GrantKeyword { keyword, duration },
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_objects(&target, &context, state)?;
                Self::grant_keyword_to_objects(objects, &keyword, &duration, &context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::CreateTrigger { trigger, effect, duration } => {
                let ability = TriggeredAbility {
                    id: None,
                    trigger,
                    triggers: Vec::new(),
                    origin: None,
                    name: None,
                    text: None,
                    condition: None,
                    condition_timing: ConditionTiming::AtTrigger,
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
                    context.generation_event,
                )?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::PlayCards { cards, player, cost, restrictions } => {
                self.play_cards_for_effect(&cards, player, &cost, &restrictions, &context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::CreatePaymentReduction { amount, kind, duration } => {
                let amount = self.evaluate_value(&amount, &context, state)?;
                if amount < 0 || amount > i64::from(i32::MAX) {
                    return Err(ResolutionError::Unsupported(
                        "payment reductions require a nonnegative representable amount",
                    ));
                }
                let adjustment = -i32::try_from(amount).map_err(|_| {
                    ResolutionError::State(crate::state::GameStateError::IntegerOverflow)
                })?;
                state.add_payment_modifier(
                    adjustment,
                    crate::state::PaymentModifierScope::NextCardPlayed { filter: kind },
                    context.controller,
                    None,
                    duration.clone(),
                )?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::CreateReplacement { applies_to, effect, duration } => {
                state.create_replacement(
                    context.source,
                    context.controller,
                    applies_to,
                    *effect,
                    duration,
                )?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Select { selection, bind } => {
                if let Some(step) =
                    self.card_selection_step(&selection, Some(bind), None, cursor, state)?
                {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::MoveReferencedCards {
                reference,
                expected_zone,
                destination,
                placement,
                destination_owner,
                reveal,
                enter_exerted,
                bind,
            } => {
                let context = cursor.top_context();
                let mut cards = self
                    .resolve_reference_cards(&reference, &context, state)?
                    .into_iter()
                    .filter(|card| {
                        expected_zone.map_or(true, |zone| {
                            state
                                .instances
                                .get(card)
                                .and_then(|instance| instance.location)
                                .is_some_and(|location| location.zone == zone)
                        })
                    })
                    .collect::<Vec<_>>();
                cards.sort_unstable();
                cards.dedup();
                Self::move_cards(
                    &cards,
                    destination,
                    placement,
                    destination_owner,
                    reveal,
                    enter_exerted,
                    &context,
                    state,
                )?;
                self.bind_cards(bind, cards.iter().copied());
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::MoveCards {
                selection,
                destination,
                placement,
                destination_owner,
                enter_exerted,
                bind,
            } => {
                if let Some(step) = self.card_selection_step(
                    &selection,
                    bind,
                    Some(SelectionAction::Move {
                        destination,
                        placement,
                        destination_owner,
                        reveal: false,
                        enter_exerted,
                    }),
                    cursor,
                    state,
                )? {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Discard { selection, bind } => {
                if let Some(step) = self.card_selection_step(
                    &selection,
                    bind,
                    Some(SelectionAction::Discard),
                    cursor,
                    state,
                )? {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Exert { target, bind } => {
                if let ObjectRef::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        bind,
                        SelectionAction::Exert,
                        cursor,
                        state,
                    );
                }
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
                if let ObjectRef::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        None,
                        SelectionAction::Ready,
                        cursor,
                        state,
                    );
                }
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
                if let Some(step) = self.damage_step(
                    &target,
                    &amount,
                    source_object,
                    bind,
                    step_id,
                    cursor,
                    &context,
                    state,
                )? {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::PutDamage { target, amount, bind } => {
                if let Some(step) = self
                    .damage_step(&target, &amount, None, bind, step_id, cursor, &context, state)?
                {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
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
                            Self::record_event_parts(
                                state,
                                EventKind::CardDrawn,
                                context.source,
                                &context,
                                vec![card],
                                &[],
                            )?;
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
                if let ObjectTarget::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        bind,
                        SelectionAction::Banish,
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_object_target(&target, &context, state)?;
                let mut affected = Vec::new();
                for object in objects {
                    let Some(game_object) = state.objects.get(&object) else { continue };
                    let victim_controller = game_object.controller;
                    let Some(top) = game_object.top_instance() else { continue };
                    let mut subject_keywords = Vec::new();
                    for kind in KeywordKind::ALL {
                        if state.has_keyword(object, kind)? {
                            subject_keywords.push(kind);
                        }
                    }
                    let Some(owner) = state.instances.get(&top).map(|i| i.owner) else {
                        continue;
                    };
                    if state.move_object(object, Zone::Discard, owner, Visibility::FaceUp).is_ok() {
                        state
                            .record_event_with_banishment_details(
                                EventKind::Banished,
                                Some(object),
                                EventCause::Ability,
                                victim_controller,
                                vec![top],
                                None,
                                subject_keywords,
                            )
                            .map_err(ResolutionError::from)?;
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
            EffectExpr::LookAt { from, quantity, chooser: _, bind } => {
                let looked = Self::look_at_cards(&from, quantity, &self.context, &context, state)?;
                self.bind_cards(Some(bind), looked.iter().copied());
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Search {
                from,
                query,
                quantity,
                reveal,
                destination,
                placement,
                destination_owner,
                enter_exerted,
                bind,
            } => {
                // Only zone searches are supported; the source names the
                // zone and the queried owner.
                let ZoneSource { zone, owner } = search_source(&from)?;
                let mut selection = CardSelection {
                    query: *query,
                    quantity,
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::PrivateToChooser,
                    distinct_by: Distinctness::CardInstance,
                };
                selection.query.zone = zone;
                selection.query.owner = owner;
                let action = SelectionAction::Move {
                    destination,
                    placement,
                    destination_owner,
                    reveal,
                    enter_exerted,
                };
                if let Some(step) =
                    self.card_selection_step(&selection, bind, Some(action), cursor, state)?
                {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Shuffle { zone, owner } => {
                if zone != Zone::Deck {
                    return Err(ResolutionError::Unsupported(
                        "only a player's deck can be shuffled",
                    ));
                }
                for player in self.resolve_shuffle_scope(&owner, &context, state)? {
                    state.shuffle_deck(player)?;
                    Self::record_event_parts(
                        state,
                        EventKind::DeckShuffled,
                        context.source,
                        &context,
                        Vec::new(),
                        &[player],
                    )?;
                }
                Ok(ClauseFlow::Continue)
            }
        }
    }

    /// Builds a continuation that runs `clauses` first, then the parent's
    /// remaining clauses.
    ///
    /// Every frame below the top one is carried unchanged so work parked
    /// across a choice — such as a nested action's follow-up clause after a
    /// per-player selection — resumes when the continuation finishes; only
    /// the top sequence frame is truncated at its pending clause.
    fn sub_cursor(cursor: &EffectCursor, clauses: Vec<EffectExpr>) -> EffectCursor {
        let mut frames: Vec<EffectFrame> =
            cursor.frames[..cursor.frames.len().saturating_sub(1)].to_vec();
        if let Some(EffectFrame::Sequence { clauses: remaining, next, context, .. }) =
            cursor.frames.last()
        {
            if *next < remaining.len() {
                frames.push(EffectFrame::Sequence {
                    clauses: remaining[*next..].to_vec(),
                    next: 0,
                    completed_binding: None,
                    context: *context,
                    from_replacement: false,
                });
            }
        }
        frames.push(EffectFrame::Sequence {
            clauses,
            next: 0,
            completed_binding: None,
            context: cursor.top_context(),
            from_replacement: false,
        });
        EffectCursor::with_frames(
            frames,
            cursor.context,
            cursor.executed,
            cursor.schedules_check,
            cursor.usage_completion,
        )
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
    #[allow(clippy::too_many_lines)]
    fn apply_choice(
        &mut self,
        answer: ChoiceAnswer,
        continuation: &mut EffectCursor,
        bind_outcome: Option<BindingId>,
        action: Option<&SelectionAction>,
        chooser: PlayerId,
        state: &mut GameState,
    ) -> Result<ChoiceFlow, ResolutionError> {
        match answer {
            ChoiceAnswer::Optional(OptionalAnswer::Declined) => Ok(ChoiceFlow::Declined),
            ChoiceAnswer::Optional(OptionalAnswer::Accepted) => Ok(ChoiceFlow::Ran),
            ChoiceAnswer::Cards(cards) => {
                if let Some(name) = bind_outcome {
                    let selected: Vec<CardInstanceId> = cards.clone();
                    self.context.bind_cards(name, selected);
                }
                match action {
                    None => Ok(ChoiceFlow::Ran),
                    Some(SelectionAction::Discard) => {
                        let context = continuation.top_context();
                        Self::discard_cards(&cards, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Move {
                        destination,
                        placement,
                        destination_owner,
                        reveal,
                        enter_exerted,
                    }) => {
                        // Multi-card deck moves wait for the owner's ordering
                        // choice before the cards land.
                        if *destination == Zone::Deck && cards.len() > 1 {
                            let requeued = ResolutionStep::Choice {
                                request: ChoiceRequest::Ordering { cards },
                                answer: None,
                                continuation: continuation.clone(),
                                bind_outcome: None,
                                action: action.cloned(),
                                chooser,
                            };
                            self.pending.push_front(requeued);
                            return Ok(ChoiceFlow::Requeued);
                        }
                        let context = continuation.top_context();
                        Self::move_cards(
                            &cards,
                            *destination,
                            *placement,
                            *destination_owner,
                            *reveal,
                            *enter_exerted,
                            &context,
                            state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Damage { amount, source }) => {
                        let context = continuation.top_context();
                        let mut objects = Vec::new();
                        for card in &cards {
                            if let Some(object) = state.object_for_instance(*card) {
                                if !objects.contains(&object) {
                                    objects.push(object);
                                }
                            }
                        }
                        Self::apply_damage(&objects, *amount, *source, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Exert) => {
                        let context = continuation.top_context();
                        Self::exert_selected_objects(&cards, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Ready) => {
                        let context = continuation.top_context();
                        Self::ready_selected_objects(&cards, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Banish) => {
                        let _context = continuation.top_context();
                        Self::banish_selected_objects(&cards, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::ApplyModifier {
                        characteristic,
                        amount,
                        operation,
                        duration,
                    }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        self.apply_modifier_to_objects(
                            objects,
                            *characteristic,
                            amount,
                            *operation,
                            duration,
                            &context,
                            state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::GrantKeyword { keyword, duration }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        Self::grant_keyword_to_objects(
                            objects, keyword, duration, &context, state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::GrantAbility { ability, duration }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        Self::grant_ability_to_objects(
                            objects, ability, duration, &context, state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                }
            }
            ChoiceAnswer::Ordering(order) => {
                let Some(SelectionAction::Move {
                    destination,
                    placement,
                    destination_owner,
                    reveal,
                    enter_exerted,
                }) = action
                else {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "the pending ordering choice has no move to apply",
                    });
                };
                let context = continuation.top_context();
                Self::move_cards(
                    &order,
                    *destination,
                    *placement,
                    *destination_owner,
                    *reveal,
                    *enter_exerted,
                    &context,
                    state,
                )?;
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Name(name) => {
                // The cost-produced name binds for later name-matching
                // queries; a name choice with no binding is still validated.
                if let Some(binding) = bind_outcome {
                    self.context.bind_name(binding, name);
                }
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Players(players) => {
                if let Some(binding) = bind_outcome {
                    self.context.bind_players(binding, players);
                }
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Mulligan(_) => {
                // The mulligan process applies the answer once the setup
                // stage lands; the choice itself validates legality.
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::BagAbility(effect_id) => {
                // The continuation is empty by construction: running it
                // would count as completed work and flush nested actions
                // ahead of the very resolution the player just chose.
                let player = continuation.context.controller;
                self.pending.push_front(ResolutionStep::BagResolution { player, effect_id });
                Ok(ChoiceFlow::Requeued)
            }
            ChoiceAnswer::Replacement(replacement_id) => {
                // The chosen replacement rewrites this node: its clause
                // executes in place of the proposed one, and it is consumed
                // for this node so duplicates cannot stack.
                self.apply_node_replacement(replacement_id, continuation, state)?;
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::CostBranch(_) => Err(ResolutionError::IllegalChoice {
                reason: "cost branches are submitted through submit_cost_branch",
            }),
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

    /// Applies an automatic selection's action without offering a subset
    /// choice. Deck moves still suspend for the required ordering decision.
    fn apply_immediate_selection_action(
        &mut self,
        cards: Vec<CardInstanceId>,
        action: Option<SelectionAction>,
        cursor: &mut EffectCursor,
        chooser: PlayerId,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        let Some(action) = action else { return Ok(None) };
        match action {
            SelectionAction::Discard => {
                let context = cursor.top_context();
                Self::discard_cards(&cards, &context, state)?;
            }
            SelectionAction::Damage { amount, source } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(&cards, state);
                Self::apply_damage(&objects, amount, source, &context, state)?;
            }
            SelectionAction::Exert => {
                let context = cursor.top_context();
                Self::exert_selected_objects(&cards, &context, state)?;
            }
            SelectionAction::Ready => {
                let context = cursor.top_context();
                Self::ready_selected_objects(&cards, &context, state)?;
            }
            SelectionAction::Banish => {
                let _context = cursor.top_context();
                Self::banish_selected_objects(&cards, &context, state)?;
            }
            SelectionAction::ApplyModifier { characteristic, amount, operation, duration } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(&cards, state);
                self.apply_modifier_to_objects(
                    objects,
                    characteristic,
                    &amount,
                    operation,
                    &duration,
                    &context,
                    state,
                )?;
            }
            SelectionAction::GrantKeyword { keyword, duration } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(&cards, state);
                Self::grant_keyword_to_objects(objects, &keyword, &duration, &context, state)?;
            }
            SelectionAction::GrantAbility { ability, duration } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(&cards, state);
                Self::grant_ability_to_objects(objects, &ability, &duration, &context, state)?;
            }
            SelectionAction::Move {
                destination,
                placement,
                destination_owner,
                reveal,
                enter_exerted,
            } => {
                if destination == Zone::Deck && cards.len() > 1 {
                    let continuation = Self::sub_cursor(cursor, Vec::new());
                    return Ok(Some(ResolutionStep::Choice {
                        request: ChoiceRequest::Ordering { cards },
                        answer: None,
                        continuation,
                        bind_outcome: None,
                        action: Some(SelectionAction::Move {
                            destination,
                            placement,
                            destination_owner,
                            reveal,
                            enter_exerted,
                        }),
                        chooser,
                    }));
                }
                let context = cursor.top_context();
                Self::move_cards(
                    &cards,
                    destination,
                    placement,
                    destination_owner,
                    reveal,
                    enter_exerted,
                    &context,
                    state,
                )?;
            }
        }
        Ok(None)
    }

    /// Enumerates a selection's candidates and yields the choice step that
    /// resolves them, or resolves immediately when no choice is possible.
    ///
    /// A mandatory selection with no legal candidate records an
    /// unavailable-choice failure and binds nothing; an optional one with no
    /// candidates binds an empty group without suspending.
    ///
    /// Returns the choice step to yield when a decision is required; the
    /// caller must then stop the cursor so the parked continuation — which
    /// carries the sequence's remaining clauses — runs after the answer.
    fn card_selection_step(
        &mut self,
        selection: &CardSelection,
        bind: Option<BindingId>,
        action: Option<SelectionAction>,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        let context = cursor.top_context();
        let scope = EvalScope::state_only(context.source, context.source, context.controller)
            .with_resolution(&self.context)
            .with_iterated(context.iterated_player);
        let chooser = Self::resolve_chooser(selection.chooser, &context, state)?;
        // CR 8.15.1: an opponent can't choose a Ward character when
        // resolving an effect. The Ward character's controller choosing it
        // is not blocked, and effects that do not choose still affect it
        // (CR 8.15.2), so only this choice seam filters.
        let player_chooses = !matches!(selection.quantity, Quantity::AllMatching);
        let mut candidates = Vec::new();
        for card in state.matching_cards(&selection.query, &scope)? {
            let warded_against_chooser = player_chooses
                && match state.object_for_instance(card) {
                    Some(object_id) => {
                        let opponent_owns = state
                            .objects
                            .get(&object_id)
                            .is_some_and(|object| object.controller != chooser);
                        opponent_owns && state.has_keyword(object_id, KeywordKind::Ward)?
                    }
                    None => false,
                };
            if !warded_against_chooser {
                candidates.push(card);
            }
        }
        if candidates.is_empty() {
            if selection.quantity.allows_zero() {
                if let Some(name) = bind {
                    self.context.bind_cards(name, std::iter::empty());
                }
                return Ok(None);
            }
            self.failures.push(super::step::RecordedFailure {
                kind: super::step::FailureKind::UnavailableMandatoryChoice,
                controller: context.controller,
                reason: "the mandatory selection has no legal candidate",
            });
            if let Some(name) = bind {
                self.context.bind_cards(name, std::iter::empty());
            }
            return Ok(None);
        }
        // Fewer candidates than the quantity's minimum is a shortfall, not
        // a fizzle: the selection resolves with the available candidates
        // (CR 1.2.3, CR 6.1.2 "do as much as you can"), so the minimum is
        // clamped to what exists. Only a zero-candidate mandatory selection
        // has no legal choice at all and resolves with no effect (CR 1.7.7).
        let available = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
        let quantity = if selection.quantity.min_needed() > available {
            selection.quantity.with_clamped_min(available)
        } else {
            selection.quantity
        };
        if matches!(quantity, Quantity::AllMatching) {
            if let Some(name) = bind {
                self.context.bind_cards(name, candidates.iter().copied());
            }
            return self
                .apply_immediate_selection_action(candidates, action, cursor, chooser, state);
        }

        let continuation = Self::sub_cursor(cursor, Vec::new());
        Ok(Some(ResolutionStep::Choice {
            request: ChoiceRequest::Cards { candidates, quantity },
            answer: None,
            continuation,
            bind_outcome: bind,
            action,
            chooser,
        }))
    }

    /// Moves the answered cards to the destination zone, recording events.
    #[allow(clippy::too_many_arguments)]
    fn move_cards(
        cards: &[CardInstanceId],
        destination: Zone,
        placement: Placement,
        destination_owner: DestinationOwner,
        reveal: bool,
        enter_exerted: bool,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let visibility = match destination {
            Zone::Play | Zone::Discard => Visibility::FaceUp,
            Zone::Hand | Zone::Deck | Zone::Inkwell => Visibility::FaceDown,
            Zone::Bag => {
                return Err(ResolutionError::Unsupported(
                    "cards never move into the bag; the bag holds resolving effects",
                ));
            }
        };
        let visibility = if reveal { Visibility::Revealed } else { visibility };
        // Bottom placement lands the group underneath the existing contents,
        // in the submitted order from bottom to top.
        if destination == Zone::Deck && placement == Placement::Bottom {
            let mut bottom_first: Vec<CardInstanceId> = cards.to_vec();
            bottom_first.reverse();
            for card in bottom_first {
                Self::move_one_card(
                    card,
                    destination,
                    destination_owner,
                    visibility,
                    enter_exerted,
                    context,
                    state,
                )?;
                let owner = state.instances.get(&card).map(|instance| instance.owner).ok_or(
                    ResolutionError::State(crate::state::GameStateError::UnknownCard(card)),
                )?;
                state.zones.move_to_deck_bottom(card, owner).map_err(ResolutionError::from)?;
            }
            return Ok(());
        }
        for card in cards {
            Self::move_one_card(
                *card,
                destination,
                destination_owner,
                visibility,
                enter_exerted,
                context,
                state,
            )?;
        }
        Ok(())
    }

    /// Moves one card, resolving the destination owner and recording the
    /// zone-change event. Ink landing exerted cannot pay until it is
    /// legally readied (CR 7.5.6).
    #[allow(clippy::too_many_arguments)]
    fn move_one_card(
        card: CardInstanceId,
        destination: Zone,
        destination_owner: DestinationOwner,
        visibility: Visibility,
        enter_exerted: bool,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let Some(instance) = state.instances.get(&card) else {
            return Err(ResolutionError::State(crate::state::GameStateError::UnknownCard(card)));
        };
        let origin = instance.location;
        let owner = match destination_owner {
            DestinationOwner::EffectController => context.controller,
            DestinationOwner::CardOwner => instance.owner,
            DestinationOwner::IteratedPlayer => {
                context.iterated_player.unwrap_or(context.controller)
            }
        };
        let controller = if destination == Zone::Play { Some(context.controller) } else { None };
        state.move_card(card, destination, owner, visibility, controller)?;
        if destination == Zone::Inkwell && enter_exerted {
            state.set_ink_ready_in_place(card, false)?;
        }
        let kind = match (origin.map(|l| l.zone), destination) {
            (Some(Zone::Play), _) => EventKind::CardLeftPlay,
            (_, Zone::Play) => EventKind::PlayedCard,
            _ => EventKind::CardMoved,
        };
        // A play's event provenance names the in-play object created for
        // the card, matching command-driven plays.
        let event_source =
            if destination == Zone::Play { state.object_for_instance(card) } else { None };
        Self::record_card_event(state, kind, context, event_source, &[card])?;
        Ok(())
    }

    /// Discards the answered cards to their owners' discard piles.
    fn discard_cards(
        cards: &[CardInstanceId],
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for card in cards {
            let Some(instance) = state.instances.get(card) else { continue };
            let owner = instance.owner;
            state.move_card(*card, Zone::Discard, owner, Visibility::FaceUp, None)?;
            Self::record_card_event(state, EventKind::CardDiscarded, context, None, &[*card])?;
        }
        Ok(())
    }

    /// Expires modifiers and generated effects whose durations ended at
    /// this checkpoint (CR 6.1.13). A floating trigger whose duration
    /// expired is removed, so it can no longer queue.
    ///
    /// Expiry-trigger queueing (triggers caused by an effect expiring) is
    /// extendable by the turn-action work: the vocabulary has no
    /// expiration trigger yet, so expiry itself records no event.
    fn run_duration_checkpoint(state: &mut GameState) -> Result<(), ResolutionError> {
        let mut expired_modifiers = Vec::new();
        for modifier in state.modifiers.values() {
            if state.is_modifier_expired(modifier)? {
                expired_modifiers.push(modifier.id);
            }
        }
        for id in expired_modifiers {
            state.modifiers.remove(&id);
        }
        let mut expired_rule_modifiers = Vec::new();
        for modifier in state.rule_modifiers.values() {
            if state.is_rule_modifier_expired(modifier)? {
                expired_rule_modifiers.push(modifier.id);
            }
        }
        for id in expired_rule_modifiers {
            state.rule_modifiers.remove(&id);
        }
        let mut expired_effects = Vec::new();
        for effect in state.generated_effects.values() {
            if state.is_generated_effect_expired(effect)? {
                expired_effects.push(effect.id);
            }
        }
        for id in expired_effects {
            state.generated_effects.remove(&id);
        }
        state.expire_replacements()?;
        Ok(())
    }

    /// Collects the replacements that may rewrite the node currently being
    /// proposed, ordered self-replacements first (CR 6.5.2). Replacements
    /// already applied to this node are excluded: one application applies
    /// per event, and duplicate instances do not stack.
    fn applicable_replacements(
        &mut self,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<Vec<crate::state::EffectInstanceId>, ResolutionError> {
        let mut applicable = Vec::new();
        for replacement in state.replacements.values() {
            if self.applied_replacements.contains(&replacement.id) {
                continue;
            }
            let scope = EvalScope::state_only(context.source, context.source, context.controller)
                .with_resolution(&self.context);
            let applies = state.evaluate_condition_with(&replacement.applies_to, &scope)?;
            if !applies {
                continue;
            }
            if replacement.source == context.source {
                applicable.insert(0, replacement.id);
            } else {
                applicable.push(replacement.id);
            }
        }
        Ok(applicable)
    }

    /// Applies the chosen replacement to the node being proposed: the
    /// rewriting clause becomes the node, the replacement is consumed for
    /// this node so duplicates cannot stack, and the instance is spent so
    /// it rewrites exactly one node — sibling clauses continue as
    /// originally defined. Event-shape predicates that let one instance
    /// rewrite every matching event land with richer event descriptions.
    fn apply_node_replacement(
        &mut self,
        replacement_id: crate::state::EffectInstanceId,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let Some(replacement) = state.replacements.remove(&replacement_id) else {
            return Err(ResolutionError::Unsupported("the chosen replacement no longer exists"));
        };
        let rewrite = replacement.effect.clone();
        self.applied_replacements.insert(replacement_id);
        let context = cursor.top_context();
        cursor.frames.push(EffectFrame::Sequence {
            clauses: vec![rewrite],
            next: 0,
            completed_binding: None,
            context,
            from_replacement: true,
        });
        Ok(())
    }

    /// Runs the checkpointed game-state-check fixpoint: scan new events
    /// and queue matching triggers without resolving them, apply all
    /// state-based results found in the check, and repeat until a full pass
    /// finds neither new conditions nor new events (CR 1.8.1).
    ///
    /// Because results apply only at the checkpoint, transient internal
    /// states — such as lethal damage that a later clause removes — never
    /// apply.
    fn run_game_state_check(&mut self, state: &mut GameState) -> Result<(), ResolutionError> {
        loop {
            let queued = self.queue_triggers_for_new_events(state)?;
            let applied = Self::apply_state_conditions(state)?;
            if !queued && !applied {
                break;
            }
        }
        // CR 1.8.1.4: damage attributes a banishment only since the last
        // game state check, so the attribution window closes when this
        // check completes.
        for object in state.objects.values_mut() {
            object.challenge_damage = None;
        }
        Ok(())
    }

    /// Queues triggered abilities for events committed since the last
    /// check. Guards evaluate at trigger time; a false guard blocks
    /// queueing entirely. Returns whether anything was queued.
    fn queue_triggers_for_new_events(
        &mut self,
        state: &mut GameState,
    ) -> Result<bool, ResolutionError> {
        let mut events = Vec::new();
        while self.scanned_events < state.event_log.len() {
            events.push(state.event_log[self.scanned_events].clone());
            self.scanned_events += 1;
        }
        // CR 1.8.2 leaves-play checks: objects banished in this batch still
        // scan every simultaneous event, not only their own banishment —
        // a banisher dying in the same damage step still sees the
        // banishment it caused.
        let mut banished_watchers = Vec::new();
        for event in &events {
            if !matches!(event.kind, EventKind::CharacterBanishedInChallenge | EventKind::Banished)
            {
                continue;
            }
            let (Some(object), Some(card)) = (event.source, event.affected_cards.first()) else {
                continue;
            };
            let Some(instance) = state.instances.get(card) else { continue };
            let Some(definition) = state.definition(&instance.definition_id) else { continue };
            banished_watchers.push((object, event.controller, *card, definition.clone()));
        }
        let mut queued = false;
        for event in &events {
            queued = self.queue_object_triggers(state, event)? || queued;
            for (object, controller, _card, definition) in &banished_watchers {
                queued = self.queue_watcher_triggers(
                    state,
                    event,
                    TriggerWatcher {
                        object_id: *object,
                        controller: *controller,
                        definition,
                        source_left_play: true,
                    },
                )? || queued;
            }
            queued = self.queue_generated_triggers(state, event)? || queued;
        }
        Ok(queued)
    }

    /// Queues one event's triggers from card abilities on in-play objects:
    /// the scan reads the object's top card definition, so a card's
    /// abilities work without a separate registration step. Usage receipts
    /// key by a stable ability instance per object and ability.
    fn queue_object_triggers(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
    ) -> Result<bool, ResolutionError> {
        let mut queued = false;
        let object_ids: Vec<ObjectInstanceId> = state.objects.keys().copied().collect();
        for object_id in object_ids {
            let Some(object) = state.objects.get(&object_id) else { continue };
            if !object.is_in_play() {
                continue;
            }
            let controller = object.controller;
            let Some(definition) = state.definition_of_object(object_id) else {
                continue;
            };
            let definition = definition.clone();
            queued = self.queue_watcher_triggers(
                state,
                event,
                TriggerWatcher {
                    object_id,
                    controller,
                    definition: &definition,
                    source_left_play: false,
                },
            )? || queued;
        }
        Ok(queued)
    }

    /// Queues one event's triggers from one watcher object's triggered
    /// abilities, evaluating match, guard, and usage identity the same way
    /// whether the watcher is in play or a banished victim read through
    /// event provenance.
    fn queue_watcher_triggers(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
        watcher: TriggerWatcher<'_>,
    ) -> Result<bool, ResolutionError> {
        let object_id = watcher.object_id;
        let controller = watcher.controller;
        let mut queued = false;
        let triggered_abilities: Vec<(usize, TriggeredAbility)> = watcher
            .definition
            .abilities
            .iter()
            .enumerate()
            .filter_map(|(index, ability)| match ability {
                crate::expression::ability::AbilityExpr::Triggered(triggered) => {
                    Some((index, (**triggered).clone()))
                }
                _ => None,
            })
            .collect();
        for (ability_index, triggered) in triggered_abilities {
            // Card data may omit optional local IDs. A positional ID is
            // stable for the loaded definition and keeps usage receipts
            // distinct without silently dropping the ability. A printed
            // name addresses the ability through its derived ID.
            let ability_id = crate::expression::ability::effective_ability_id(
                triggered.id.as_ref(),
                triggered.name.as_deref(),
            )
            .or_else(|| {
                crate::expression::ability::AbilityId::new(&format!("triggered_{ability_index}"))
                    .ok()
            })
            .ok_or(ResolutionError::Unsupported("cannot create positional ability id"))?;
            // Each listed occurrence is an independent trigger opportunity;
            // one event may satisfy several, queueing one entry each.
            for trigger in triggered.trigger_occurrences() {
                if !event_matches_trigger(state, event, trigger, Some(object_id), controller)? {
                    continue;
                }
                let instance_id = if watcher.source_left_play {
                    state.leaves_play_ability_instance(object_id, ability_id.clone(), controller)?
                } else {
                    state.ability_instance_for(object_id, ability_id.clone(), controller)?
                };
                let context = EffectContext {
                    source: Some(object_id),
                    controller,
                    triggering_card: event.affected_cards.first().copied(),
                    triggering_player: Some(event.controller),
                    generation_event: Some(event.id),
                    iterated_player: None,
                    usage_key: Some(crate::state::UsageKey::Ability(instance_id)),
                };
                if !self.evaluate_guard(triggered.queue_condition(), &context, state)? {
                    continue;
                }
                let entry = crate::state::BagEntry::new(
                    next_bag_entry_id(state)?,
                    crate::state::QueuedPayload::Ability(Box::new(triggered.clone())),
                    context,
                );
                state.zones.add_to_bag(entry, controller).map_err(ResolutionError::from)?;
                queued = true;
            }
        }
        Ok(queued)
    }

    /// Queues one event's floating and delayed triggers carried by
    /// generated effects; they stay active outside their source card's
    /// presence in play.
    fn queue_generated_triggers(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
    ) -> Result<bool, ResolutionError> {
        let mut queued = false;
        let generated: Vec<_> = state
            .generated_effects
            .values()
            .filter(|effect| effect.trigger.is_some())
            .cloned()
            .collect();
        for effect in generated {
            // Expiry is swept at turn boundaries and duration
            // checkpoints, but phase-granular durations can lapse in
            // between: a dead trigger must not queue work.
            if state.is_generated_effect_expired(&effect)? {
                continue;
            }
            let Some(triggered) = effect.trigger.clone() else { continue };
            let source = effect.source;
            if !event_matches_trigger(state, event, &triggered.trigger, source, effect.controller)?
            {
                continue;
            }
            let context = EffectContext {
                source,
                controller: effect.controller,
                triggering_card: event.affected_cards.first().copied(),
                triggering_player: Some(event.controller),
                generation_event: Some(event.id),
                iterated_player: None,
                usage_key: Some(crate::state::UsageKey::Effect(effect.id)),
            };
            if !self.evaluate_guard(triggered.queue_condition(), &context, state)? {
                continue;
            }
            let entry = crate::state::BagEntry::new(
                next_bag_entry_id(state)?,
                crate::state::QueuedPayload::Ability(Box::new(triggered)),
                context,
            );
            state.zones.add_to_bag(entry, effect.controller).map_err(ResolutionError::from)?;
            queued = true;
        }
        Ok(queued)
    }

    /// Applies all state-based results found in the check: the 20-lore
    /// victory (CR 1.8.1.1), and in-play objects whose damage has reached
    /// their willpower (CR 1.8.1.4). Returns whether anything was applied.
    fn apply_state_conditions(state: &mut GameState) -> Result<bool, ResolutionError> {
        // CR 1.8.1.1 with CR 1.8.5: the condition is met when the check
        // occurs, so current lore totals decide; event history is not
        // consulted. Several eligible players resolve in turn order
        // (CR 1.8.4) — the scan starts at the active player, matching
        // `next_bag_player`'s rotation.
        if state.result.is_none() {
            let order = state.players.all();
            let start =
                order.iter().position(|&player| player == state.players.active()).unwrap_or(0);
            let eligible = (0..order.len()).find_map(|offset| {
                let player = order[(start + offset) % order.len()];
                state.lore_of(player).is_ok_and(|lore| lore >= 20).then_some(player)
            });
            if let Some(winner) = eligible {
                state.result = Some(GameResult { winner, reason: GameEndReason::LoreReached20 });
                return Ok(false);
            }
        }
        let mut lethal = Vec::new();
        for (object_id, object) in &state.objects {
            if !object.is_in_play() || object.damage == 0 {
                continue;
            }
            let willpower =
                i64::from(state.effective_characteristic(*object_id, Characteristic::Willpower)?);
            if i64::from(object.damage) >= willpower {
                lethal.push(*object_id);
            }
        }
        if lethal.is_empty() {
            return Ok(false);
        }
        // All results found in this check apply together, preserving
        // simultaneous causation. Victim provenance is captured before the
        // move because leaving play dissolves the object.
        for object_id in lethal {
            let Some(object) = state.objects.get(&object_id) else { continue };
            let victim_controller = object.controller;
            let challenge_damage = object.challenge_damage;
            let mut subject_keywords = Vec::new();
            for kind in KeywordKind::ALL {
                if state.has_keyword(object_id, kind)? {
                    subject_keywords.push(kind);
                }
            }
            let Some(top) = object.top_instance() else { continue };
            let Some(owner) = state.instances.get(&top).map(|instance| instance.owner) else {
                continue;
            };
            state.move_object(object_id, Zone::Discard, owner, Visibility::FaceUp)?;
            // CR 1.8.1.4: a victim of damage taken from a character in
            // a challenge since the last check is banished in the
            // challenge, provenance-distinct from any other banishment.
            state
                .record_event_with_banishment_details(
                    if challenge_damage.is_some() {
                        EventKind::CharacterBanishedInChallenge
                    } else {
                        EventKind::Banished
                    },
                    Some(object_id),
                    EventCause::Rule,
                    victim_controller,
                    vec![top],
                    challenge_damage,
                    subject_keywords,
                )
                .map_err(ResolutionError::from)?;
        }
        Ok(true)
    }

    /// Evaluates a trigger guard at queue time; no guard means the ability
    /// may always trigger.
    fn evaluate_guard(
        &self,
        guard: Option<&ConditionExpr>,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<bool, ResolutionError> {
        match guard {
            None => Ok(true),
            Some(condition) => self.evaluate_condition(condition, context, state),
        }
    }

    /// Runs the bag process at a barrier: the next player in turn order
    /// with pending abilities chooses one, it resolves fully, a game-state
    /// check runs, and the player continues while they still have abilities
    /// (CR 7.7). New triggers join later passes.
    fn run_bag_barrier(&mut self, state: &mut GameState) -> Result<StepResume, ResolutionError> {
        let Some(player) = Self::next_bag_player(state) else {
            return Ok(StepResume::Continue);
        };
        let entries: Vec<crate::state::EffectInstanceId> = state
            .zones
            .bag(player)
            .map_err(ResolutionError::from)?
            .iter()
            .map(|entry| entry.effect_id)
            .collect();
        // The empty continuation only carries the chooser: the bag logic
        // runs when the selection resolves.
        let chooser_context = EffectContext::for_controller(player);
        self.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::BagAbility { entries: entries.clone() },
            answer: None,
            continuation: EffectCursor::new(EffectExpr::Sequence(Vec::new()), chooser_context),
            bind_outcome: None,
            action: None,
            chooser: player,
        });
        Ok(StepResume::Suspend(ResolutionOutcome::AwaitingChoice(PendingChoice {
            request: ChoiceRequest::BagAbility { entries },
            chooser: player,
        })))
    }

    /// The next player in turn order, starting from the active player, with
    /// pending bag abilities.
    fn next_bag_player(state: &GameState) -> Option<PlayerId> {
        let order = state.players.all();
        let start = order.iter().position(|&p| p == state.players.active()).unwrap_or(0);
        (0..order.len()).find_map(|offset| {
            let player = order[(start + offset) % order.len()];
            let has_entries = state.zones.bag_is_empty(player).is_ok_and(|empty| !empty);
            has_entries.then_some(player)
        })
    }

    /// Resolves one bag ability: takes the chosen entry from the bag,
    /// evaluates its resolution condition and usage receipts, and schedules
    /// the ability's effect before the finish step.
    fn run_bag_resolution(
        &mut self,
        player: PlayerId,
        effect_id: crate::state::EffectInstanceId,
        state: &mut GameState,
    ) -> Result<StepResume, ResolutionError> {
        let entry = state.zones.take_from_bag(player, effect_id).map_err(ResolutionError::from)?;
        let crate::state::QueuedPayload::Ability(ability) = entry.payload else {
            return Err(ResolutionError::Unsupported(
                "only triggered abilities resolve from the bag",
            ));
        };
        let context = entry.context;
        // The usage key comes from the entry's origin: card abilities key by
        // their ability instance, floating triggers by their generated
        // effect. The queueing step recorded it in the entry's context.
        let usage_key = context.usage_key;

        // The resolution condition is evaluated late, at resolution time.
        if let Some(condition) = ability.resolve_condition() {
            let holds = self.evaluate_condition(condition, &context, state)?;
            if !holds {
                // The ability resolves according to the resolution-time
                // condition: no effect, but it still counts as resolving.
                self.continue_bag_process();
                return Ok(StepResume::Continue);
            }
        }

        // Once-per-turn and once-per-resolution receipts are checked here,
        // at resolution; queueing never consumes them (CR 6.1.13.2).
        if let Some(key) = usage_key {
            let exhausted = match ability.usage_policy {
                UsagePolicy::OncePerTurn => state.usage_used_this_turn(key),
                UsagePolicy::OncePerResolution => self.context.receipt_is_used(key),
                UsagePolicy::Unlimited => false,
            };
            if exhausted {
                self.failures.push(super::step::RecordedFailure {
                    kind: super::step::FailureKind::UsageExhausted,
                    controller: context.controller,
                    reason: "the ability's usage receipt is already spent",
                });
                self.continue_bag_process();
                return Ok(StepResume::Continue);
            }
        }

        self.pending.push_front(ResolutionStep::BagFinish { player });
        let mut cursor = EffectCursor::new(ability.effect.clone(), context);
        cursor.schedules_check = false;
        cursor.usage_completion = usage_key.map(|key| (key, ability.usage_policy));
        self.pending.push_front(ResolutionStep::Effect { cursor });
        Ok(StepResume::Continue)
    }

    /// Continues the bag process: a game-state check, then the next bag
    /// pass (CR 7.7).
    fn continue_bag_process(&mut self) {
        self.pending.push_front(ResolutionStep::BagBarrier);
        self.pending.push_front(ResolutionStep::GameStateCheck);
    }

    /// Continues the bag process after a resolved ability: a game-state
    /// check, then the next bag pass. The usage receipt was consumed when
    /// the ability's work completed, before any work that completion
    /// scheduled.
    fn run_bag_finish(&mut self) -> StepResume {
        self.continue_bag_process();
        StepResume::Continue
    }

    /// Attempts a pay-then cost through the payment planner.
    fn pay_for_effect(
        cost: &CostExpr,
        context: &EffectContext,
        state: &mut GameState,
        branch: Option<usize>,
    ) -> Result<PaymentFlow, ResolutionError> {
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            context.controller,
            context.source,
            EventCause::Ability,
        );
        let mut choices: Box<dyn PaymentChoices> = match branch {
            Some(index) => Box::new(FixedBranchChoice::new(index)),
            None => Box::new(DeterministicChoices),
        };
        match pay_cost(state, cost, &ctx, choices.as_mut()) {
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
    #[allow(clippy::too_many_arguments)]
    /// Applies a modifier to the resolved objects.
    fn apply_modifier_to_objects(
        &mut self,
        objects: Vec<ObjectInstanceId>,
        characteristic: ModifierCharacteristic,
        amount: &ValueTiming,
        operation: crate::expression::effects::ModifierOperation,
        duration: &Duration,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let rule_permission = match characteristic {
            ModifierCharacteristic::CanQuest => Some(crate::expression::ability::Permission::Quest),
            ModifierCharacteristic::CanChallenge => {
                Some(crate::expression::ability::Permission::Challenge)
            }
            ModifierCharacteristic::CanReady => Some(crate::expression::ability::Permission::Ready),
            ModifierCharacteristic::Strength
            | ModifierCharacteristic::Willpower
            | ModifierCharacteristic::Lore => None,
        };
        if let Some(permission) = rule_permission {
            if operation != crate::expression::effects::ModifierOperation::Set {
                return Err(ResolutionError::Unsupported(
                    "rule modifiers only support setting permission to false",
                ));
            }
            let ValueTiming::Resolved(value) = amount else {
                return Err(ResolutionError::Unsupported(
                    "rule modifiers require a resolved false permission value",
                ));
            };
            if self.evaluate_value(value, context, state)? != 0 {
                return Err(ResolutionError::Unsupported(
                    "granting rules permissions is not a meaningful generated modifier",
                ));
            }
            for object in objects {
                if !state.objects.contains_key(&object) {
                    continue;
                }
                state.add_rule_modifier(
                    object,
                    permission,
                    None,
                    duration.clone(),
                    context.generation_event,
                )?;
            }
            return Ok(());
        }
        let characteristic = match characteristic {
            ModifierCharacteristic::Strength => Characteristic::Strength,
            ModifierCharacteristic::Willpower => Characteristic::Willpower,
            ModifierCharacteristic::Lore => Characteristic::Lore,
            ModifierCharacteristic::CanQuest
            | ModifierCharacteristic::CanChallenge
            | ModifierCharacteristic::CanReady => unreachable!("rule modifiers returned above"),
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
                duration.clone(),
                crate::state::ApplicationMode::AppliedAtResolution,
                context.generation_event,
            )?;
        }
        Ok(())
    }

    /// Grants a complete named ability to the resolved objects.
    fn grant_ability_to_objects(
        objects: Vec<ObjectInstanceId>,
        ability: &crate::expression::ability::AbilityId,
        duration: &Duration,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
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
                context.generation_event,
            )?;
        }
        Ok(())
    }

    /// Grants a typed keyword instance to the resolved objects. The
    /// granting object anchors `IndefiniteWhileSourceInPlay` grants.
    fn grant_keyword_to_objects(
        objects: Vec<ObjectInstanceId>,
        keyword: &crate::expression::keyword::Keyword,
        duration: &Duration,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in objects {
            if !state.objects.contains_key(&object) {
                continue;
            }
            state.grant_keyword(
                object,
                keyword.clone(),
                context.source,
                duration.clone(),
                context.controller,
                context.generation_event,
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
        cursor: &mut EffectCursor,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        if let ObjectTarget::Select(selection) = target {
            let AmountSpec::Exactly(expr) = amount else {
                return Err(ResolutionError::Unsupported(
                    "up-to damage amounts need the choice work (task 2.1)",
                ));
            };
            let evaluated = self.evaluate_value(expr, context, state)?;
            let amount = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
            let step = self.card_selection_step(
                selection,
                bind,
                Some(SelectionAction::Damage { amount, source }),
                cursor,
                state,
            )?;
            return Ok(step);
        }
        let objects = self.resolve_object_target(target, context, state)?;
        let AmountSpec::Exactly(expr) = amount else {
            return Err(ResolutionError::Unsupported(
                "up-to damage amounts need the choice work (task 2.1)",
            ));
        };
        let evaluated = self.evaluate_value(expr, context, state)?;
        let damage = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
        let total = Self::apply_damage(&objects, damage, source, context, state)?;
        let affected_cards = Self::top_cards_of(&objects, state);
        self.record_outcome(step_id, |outcome| {
            outcome.amount_gained = i64::from(total);
            outcome.affected = affected_cards;
        });
        self.bind_value(bind, i64::from(total));
        Ok(None)
    }

    /// Applies `amount` damage to each object, returning the total actually
    /// dealt, with one provenance-bearing event for the batch.
    fn apply_damage(
        objects: &[ObjectInstanceId],
        amount: u32,
        source: Option<ObjectInstanceId>,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<u32, ResolutionError> {
        let mut total: u32 = 0;
        for object in objects {
            let Some(game_object) = state.objects.get_mut(object) else { continue };
            let before = game_object.damage;
            game_object.damage = before.saturating_add(amount);
            if game_object.damage > before {
                total += game_object.damage - before;
            }
        }
        if total > 0 {
            let affected_cards: Vec<CardInstanceId> =
                Self::top_cards_of(objects, state).into_iter().collect();
            // An explicit damage source is the event's provenance; absent
            // one, the effect's own source is responsible for the damage.
            Self::record_event_parts(
                state,
                EventKind::DamageDealt,
                source.or(context.source),
                context,
                affected_cards,
                &[],
            )?;
        }
        Ok(total)
    }

    /// The in-play objects for the answered cards, deduplicated.
    fn objects_of_cards(cards: &[CardInstanceId], state: &GameState) -> Vec<ObjectInstanceId> {
        let mut objects = Vec::new();
        for card in cards {
            if let Some(object) = state.object_for_instance(*card) {
                if !objects.contains(&object) {
                    objects.push(object);
                }
            }
        }
        objects
    }

    /// Exerts the selected objects, recording one event per exerted object.
    fn exert_selected_objects(
        cards: &[CardInstanceId],
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in Self::objects_of_cards(cards, state) {
            if state.objects.contains_key(&object) && state.exert_object(object).is_ok() {
                Self::record_event(state, EventKind::ObjectExerted, context, &[object], &[])?;
            }
        }
        Ok(())
    }

    /// Readies the selected objects, recording one event per readied object.
    fn ready_selected_objects(
        cards: &[CardInstanceId],
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in Self::objects_of_cards(cards, state) {
            if state.objects.contains_key(&object) && state.ready_object(object).is_ok() {
                Self::record_event(state, EventKind::ObjectReadied, context, &[object], &[])?;
            }
        }
        Ok(())
    }

    /// Banishes the selected objects with effect provenance, mirroring the
    /// direct `Banish` clause's event details.
    fn banish_selected_objects(
        cards: &[CardInstanceId],
        _context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in Self::objects_of_cards(cards, state) {
            let Some(game_object) = state.objects.get(&object) else { continue };
            let victim_controller = game_object.controller;
            let Some(top) = game_object.top_instance() else { continue };
            let mut subject_keywords = Vec::new();
            for kind in KeywordKind::ALL {
                if state.has_keyword(object, kind)? {
                    subject_keywords.push(kind);
                }
            }
            let Some(owner) = state.instances.get(&top).map(|instance| instance.owner) else {
                continue;
            };
            if state.move_object(object, Zone::Discard, owner, Visibility::FaceUp).is_ok() {
                state
                    .record_event_with_banishment_details(
                        EventKind::Banished,
                        Some(object),
                        EventCause::Ability,
                        victim_controller,
                        vec![top],
                        None,
                        subject_keywords,
                    )
                    .map_err(ResolutionError::from)?;
            }
        }
        Ok(())
    }

    /// Removes damage from each of the given objects, returning the total
    /// amount actually removed.
    ///
    /// The amount applies per object, mirroring the dealing side: "remove
    /// up to 3 damage from each of your characters" lets every character
    /// lose up to 3 independently (CR 5.2.4 "each" wording). Removal is
    /// beneficial-only, so the deterministic amount is the maximum the
    /// object's damage allows; no Set 1 interaction rewards removing less.
    /// Dealing damage up to N stays a loud unsupported case because choosing
    /// less can be strategic.
    fn remove_damage(
        &mut self,
        objects: &[ObjectInstanceId],
        amount: &AmountSpec,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<u32, ResolutionError> {
        let expr = match amount {
            AmountSpec::Exactly(expr) | AmountSpec::UpTo(expr) => expr,
        };
        let evaluated = self.evaluate_value(expr, context, state)?;
        let limit = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
        let mut removed_total: u32 = 0;
        let mut damaged_objects = Vec::new();
        for object in objects {
            let Some(game_object) = state.objects.get_mut(object) else { continue };
            let removed = game_object.damage.min(limit);
            game_object.damage -= removed;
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

    /// Looks at cards from a source, privately known to the chooser, and
    /// returns them for binding.
    fn look_at_cards(
        from: &RevealSource,
        quantity: Quantity,
        resolution: &ResolutionContext,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<Vec<CardInstanceId>, ResolutionError> {
        // Both bounded quantities look at up to the counted cards.
        let wanted = match quantity {
            Quantity::Exactly(n) | Quantity::UpTo(n) => usize::try_from(n).unwrap_or(usize::MAX),
            _ => usize::MAX,
        };
        let mut cards: Vec<CardInstanceId> = match from {
            RevealSource::TopOfDeck { count, owner } => {
                let owner_player = Self::resolve_player(*owner, context, state)?;
                let deck = state.zones.cards_in_zone(Zone::Deck, owner_player)?;
                let count = usize::try_from(*count).unwrap_or(usize::MAX).min(deck.len());
                deck[deck.len() - count..].to_vec()
            }
            RevealSource::Group(name) => match resolution.binding(name) {
                Some(Binding::Cards(cards)) => cards.iter().copied().collect(),
                _ => return Err(ResolutionError::UnknownBinding(name.clone())),
            },
            RevealSource::Zone { zone, owner } => {
                let owner_player = Self::resolve_player(*owner, context, state)?;
                state
                    .zones
                    .cards_in_zone(*zone, owner_player)?
                    .iter()
                    .rev()
                    .copied()
                    .take(wanted)
                    .collect()
            }
        };
        cards.truncate(wanted);
        for card in &cards {
            state.set_visibility(*card, Visibility::PrivatelyKnown(context.controller))?;
        }
        Ok(cards)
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
        let viewer = match visibility {
            SelectionVisibility::Public => None,
            SelectionVisibility::PrivateToChooser => Some(context.controller),
        };
        for card in &cards {
            state.reveal(*card, viewer)?;
        }
        // Reveals are observable: the provenance event lists exactly the
        // cards that became known, while private looks record nothing.
        Self::record_card_event(state, EventKind::CardRevealed, context, None, &cards)?;
        Ok(cards)
    }

    /// Resolves a reference to card instances without requiring the cards
    /// to represent in-play objects. This is the post-zone-change path used
    /// by effects referring to "that card" after a banishment.
    fn resolve_reference_cards(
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
            ObjectRef::TriggeringChallengeBanisher => {
                let Some(event_id) = context.generation_event else {
                    return Err(ResolutionError::Unsupported(
                        "a challenge-banisher reference requires a triggering event",
                    ));
                };
                let Some(event) = state.event_log.iter().find(|event| event.id == event_id) else {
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

    /// Runs an inline single-target selection: the effect suspends for the
    /// choice and the answered cards receive the action. An empty legal
    /// selection (or an unsatisfiable mandatory one) completes with no
    /// effect, matching the bound-selection behaviour.
    fn inline_selection_step(
        &mut self,
        selection: &CardSelection,
        bind: Option<BindingId>,
        action: SelectionAction,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<ClauseFlow, ResolutionError> {
        match self.card_selection_step(selection, bind, Some(action), cursor, state)? {
            Some(step) => Ok(ClauseFlow::Yield(Box::new(step))),
            None => Ok(ClauseFlow::Continue),
        }
    }

    /// Resolves who must answer a choice. Random selection needs the seeded
    /// RNG wired into resolution, which does not exist yet, so it fails
    /// loudly rather than silently falling back to the controller.
    fn resolve_chooser(
        chooser: Chooser,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<PlayerId, ResolutionError> {
        match chooser {
            Chooser::Controller => Ok(context.controller),
            Chooser::TriggeringPlayer => {
                context.triggering_player.ok_or(ResolutionError::Unsupported(
                    "a triggering-player choice requires a triggering player",
                ))
            }
            Chooser::Specific(player) => Self::resolve_player(player, context, state),
            Chooser::Random => Err(ResolutionError::Unsupported(
                "random choices are not wired into the resolution machine yet",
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

    /// Resolves a shuffle's scope to the decks to shuffle, in ascending
    /// player order so the shuffles apply deterministically.
    fn resolve_shuffle_scope(
        &self,
        scope: &ShuffleScope,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<BTreeSet<PlayerId>, ResolutionError> {
        match scope {
            ShuffleScope::Player(player) => {
                Ok(BTreeSet::from([Self::resolve_player(*player, context, state)?]))
            }
            ShuffleScope::BoundCardOwners(binding) => {
                let Binding::Cards(cards) = self
                    .context
                    .binding(binding)
                    .ok_or_else(|| ResolutionError::UnknownBinding(binding.clone()))?
                else {
                    return Err(ResolutionError::Unsupported(
                        "card-owner shuffles require a bound card group",
                    ));
                };
                let mut owners = BTreeSet::new();
                for card in cards {
                    let Some(instance) = state.instances.get(card) else {
                        return Err(ResolutionError::State(
                            crate::state::GameStateError::UnknownCard(*card),
                        ));
                    };
                    owners.insert(instance.owner);
                }
                Ok(owners)
            }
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

    /// Plays referenced cards through the shared payment algebra and the
    /// normal entered-play event shape. Actions become nested work with a
    /// follow-up move to the discard after their effects finish. Every
    /// candidate is validated against the play's typed restrictions before
    /// any candidate pays or moves, so a refused candidate never leaves a
    /// partial play behind (CR 1.5.5.3).
    fn play_cards_for_effect(
        &mut self,
        reference: &ReferenceExpr,
        player: PlayerRef,
        play_cost: &EffectPlayCost,
        restrictions: &crate::expression::effects::EffectPlayRestrictions,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let player = Self::resolve_player(player, context, state)?;
        let cards = self.resolve_reference_cards(reference, context, state)?;
        let source_zone = restrictions.source_zone.unwrap_or(Zone::Hand);
        if source_zone != Zone::Hand {
            return Err(ResolutionError::Unsupported(
                "effect-initiated plays from zones other than the hand are not implemented",
            ));
        }
        let mut resolved = Vec::with_capacity(cards.len());
        for card in cards {
            let (definition_id, owner, location) = {
                let instance = state.instances.get(&card).ok_or(ResolutionError::State(
                    crate::state::GameStateError::UnknownCard(card),
                ))?;
                (
                    instance.definition_id.clone(),
                    instance.owner,
                    instance.location.ok_or(ResolutionError::State(
                        crate::state::GameStateError::NotInZone(card),
                    ))?,
                )
            };
            if location.zone != source_zone || location.owner != player {
                return Err(ResolutionError::Unsupported(
                    "effect-initiated plays currently require the referenced card in its player's hand",
                ));
            }
            let definition = state
                .definitions
                .get(&definition_id)
                .ok_or_else(|| {
                    ResolutionError::State(crate::state::GameStateError::UnknownDefinition(
                        definition_id.clone(),
                    ))
                })?
                .clone();
            Self::check_play_restrictions(card, &definition, restrictions)?;
            resolved.push((card, owner, location, definition));
        }
        for (card, owner, location, definition) in resolved {
            self.play_one_card_for_effect(
                card,
                owner,
                location,
                &definition,
                play_cost,
                player,
                context,
                state,
            )?;
        }
        Ok(())
    }

    /// Pays for, moves, and announces one already-validated candidate, and
    /// schedules an action's effect as nested work.
    #[allow(clippy::too_many_arguments)]
    fn play_one_card_for_effect(
        &mut self,
        card: CardInstanceId,
        owner: PlayerId,
        location: crate::state::ZoneLocation,
        definition: &crate::schema::CardDefinition,
        play_cost: &EffectPlayCost,
        player: PlayerId,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let (cost, purpose) = match play_cost {
            EffectPlayCost::Normal => (
                CostExpr::Ink(ValueExpr::Fixed(i32::from(definition.cost))),
                PaymentPurpose::PlayCard,
            ),
            EffectPlayCost::Free => (CostExpr::None, PaymentPurpose::AlternateCost),
            EffectPlayCost::AlternateCost(cost) => {
                ((**cost).clone(), PaymentPurpose::AlternateCost)
            }
        };
        let payment_context = PaymentContext::play(purpose, player, card, EventCause::Ability);
        pay_cost(state, &cost, &payment_context, &mut DeterministicChoices)?;
        state.move_card_in_place(card, Zone::Play, owner, Visibility::FaceUp, Some(player))?;
        let object = state.object_for_instance(card);
        if matches!(definition.kind, crate::schema::CardKind::Character { .. }) {
            if let Some(object_id) = object {
                if let Some(object) = state.objects.get_mut(&object_id) {
                    object.drying = true;
                }
            }
        }
        let generated_effect = match context.usage_key {
            Some(crate::state::UsageKey::Effect(effect)) => Some(effect),
            _ => None,
        };
        state.record_event(
            EventKind::PlayedCard,
            object,
            EventCause::Ability,
            player,
            vec![card],
            Vec::new(),
            Some(location),
            Some(crate::state::ZoneLocation { zone: Zone::Play, owner: player }),
            None,
            generated_effect,
            None,
        )?;

        if matches!(definition.kind, crate::schema::CardKind::Action { .. }) {
            let mut clauses = definition.effects.clone();
            clauses.push(EffectExpr::MoveReferencedCards {
                reference: ReferenceExpr::TriggeringCard,
                expected_zone: Some(Zone::Play),
                destination: Zone::Discard,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                reveal: false,
                enter_exerted: false,
                bind: None,
            });
            let nested_context = EffectContext {
                source: object,
                controller: player,
                triggering_card: Some(card),
                triggering_player: Some(player),
                generation_event: None,
                iterated_player: None,
                usage_key: None,
            };
            self.schedule_nested_action(EffectExpr::Sequence(clauses), nested_context);
        }
        Ok(())
    }

    /// Checks one candidate against the play's typed restrictions. The
    /// printed cost decides legality: payment modifiers and free plays
    /// adjust the amount paid only (CR 1.5.4, CR 4.3.5, CR 4.3.6).
    fn check_play_restrictions(
        card: CardInstanceId,
        definition: &crate::schema::CardDefinition,
        restrictions: &crate::expression::effects::EffectPlayRestrictions,
    ) -> Result<(), ResolutionError> {
        if let Some(kind) = restrictions.kind {
            let matches = match kind {
                crate::expression::values::KindFilter::Any => true,
                crate::expression::values::KindFilter::Character => {
                    matches!(definition.kind, crate::schema::CardKind::Character { .. })
                }
                crate::expression::values::KindFilter::Action => {
                    matches!(definition.kind, crate::schema::CardKind::Action { .. })
                }
                crate::expression::values::KindFilter::Song => {
                    matches!(definition.kind, crate::schema::CardKind::Action { song: true })
                }
                crate::expression::values::KindFilter::Item => {
                    matches!(definition.kind, crate::schema::CardKind::Item)
                }
            };
            if !matches {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "card kind filter",
                });
            }
        }
        if let Some(required) = &restrictions.classifications {
            let has_all = required
                .iter()
                .all(|wanted| definition.classifications.iter().any(|have| have == wanted));
            if !has_all {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "required classification",
                });
            }
        }
        if let Some(cost) = &restrictions.printed_cost {
            if !cost.op.holds(i64::from(definition.cost), i64::from(cost.value)) {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "printed-cost bound",
                });
            }
        }
        Ok(())
    }

    /// Records what a clause achieved in the per-step outcome ledger.
    fn record_outcome(&mut self, step_id: EffectStepId, fill: impl FnOnce(&mut EffectOutcome)) {
        let mut outcome = EffectOutcome::default();
        fill(&mut outcome);
        self.context.record_outcome(step_id, outcome);
    }

    /// Records one provenance-bearing event whose affected cards are known
    /// directly, such as a card move.
    fn record_card_event(
        state: &mut GameState,
        kind: EventKind,
        context: &EffectContext,
        source: Option<ObjectInstanceId>,
        cards: &[CardInstanceId],
    ) -> Result<(), ResolutionError> {
        let controller = context.iterated_player.unwrap_or(context.controller);
        state.record_event(
            kind,
            source,
            EventCause::Ability,
            controller,
            cards.to_vec(),
            Vec::new(),
            None,
            None,
            None,
            None,
            None,
        )?;
        Ok(())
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
        Self::record_event_parts(state, kind, context.source, context, affected_cards, players)
    }

    /// Records an event with explicit provenance, for paths whose source or
    /// affected cards do not come from in-play objects.
    fn record_event_parts(
        state: &mut GameState,
        kind: EventKind,
        source: Option<ObjectInstanceId>,
        context: &EffectContext,
        affected_cards: Vec<CardInstanceId>,
        players: &[PlayerId],
    ) -> Result<(), ResolutionError> {
        let controller = context.iterated_player.unwrap_or(context.controller);
        let generated_effect = match context.usage_key {
            Some(crate::state::UsageKey::Effect(effect)) => Some(effect),
            _ => None,
        };
        state.record_event(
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
        )?;
        Ok(())
    }

    /// The top card instances of `objects`, for outcome ledgers and
    /// bindings.
    fn top_cards_of(objects: &[ObjectInstanceId], state: &GameState) -> BTreeSet<CardInstanceId> {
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

fn challenge_declaration_role_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    participation: ChallengeDeclarationParticipation,
    source: Option<ObjectInstanceId>,
) -> bool {
    let defender = event.affected_cards.get(1).and_then(|card| state.object_for_instance(*card));
    match participation {
        ChallengeDeclarationParticipation::Challenger => source.is_some() && event.source == source,
        ChallengeDeclarationParticipation::Defender => source.is_some() && defender == source,
    }
}

/// Adapts a reference expression to an object reference for damage sources.
fn object_ref_from(reference: &ReferenceExpr) -> Result<ObjectRef, ResolutionError> {
    match reference {
        ReferenceExpr::Source => Ok(ObjectRef::Source),
        ReferenceExpr::ThisCard => Ok(ObjectRef::ThisCard),
        ReferenceExpr::TriggeringCard => Ok(ObjectRef::TriggeringCard),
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

/// Whether a triggering event actor satisfies a player scope relative to
/// the trigger controller.
fn trigger_player_matches(
    state: &GameState,
    actor: PlayerId,
    controller: PlayerId,
    player: PlayerRef,
) -> Result<bool, ResolutionError> {
    match player {
        PlayerRef::You => Ok(actor == controller),
        PlayerRef::Opponent => Ok(state
            .players
            .opponents_of(controller)
            .map_err(ResolutionError::from)?
            .contains(&actor)),
        PlayerRef::Any => Ok(true),
        PlayerRef::Iterated => Err(ResolutionError::Unsupported(
            "iterated player references are not valid in trigger scopes",
        )),
    }
}

/// Whether a quest event satisfies card and player filters.
fn quest_trigger_matches(
    event: &crate::state::events::EventRecord,
    card: Option<&ReferenceExpr>,
    player: Option<PlayerRef>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
    state: &GameState,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::CharacterQuested {
        return Ok(false);
    }
    if let Some(player) = player {
        if !trigger_player_matches(state, event.controller, controller, player)? {
            return Ok(false);
        }
    }
    match card {
        // "Source" and "ThisCard" both denote the ability's own object; a
        // quest trigger naming either must match the questing event's
        // source object.
        Some(reference) => Ok(matches!(reference, ReferenceExpr::ThisCard | ReferenceExpr::Source)
            && event.source == source
            && source.is_some()),
        None => Ok(true),
    }
}

/// Whether an event satisfies a trigger expression. `CharacterQuested` and
/// `ChallengeDeclared` match the events the turn actions record; turn
/// boundaries match the phase-start events the turn machine records.
/// `controller` is the watching ability's controller: player-relative
/// scopes such as "whenever you play" resolve against it.
fn event_matches_trigger(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    trigger: &crate::expression::values::TriggerExpr,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    use crate::expression::values::TriggerExpr;
    match trigger {
        TriggerExpr::ThisCardPlayed => {
            if event.kind != EventKind::PlayedCard {
                return Ok(false);
            }
            match source {
                // A source-less floating trigger watches any play.
                None => Ok(event.source.is_some()),
                Some(source) => Ok(event.source == Some(source)),
            }
        }
        TriggerExpr::CardPlayed { kind, player, filter } => {
            if event.kind != EventKind::PlayedCard {
                return Ok(false);
            }
            let actor_matches = match player {
                PlayerRef::You => event.controller == controller,
                PlayerRef::Opponent => state
                    .players
                    .opponents_of(controller)
                    .map_err(ResolutionError::from)?
                    .contains(&event.controller),
                PlayerRef::Any => true,
                PlayerRef::Iterated => {
                    return Err(ResolutionError::Unsupported(
                        "iterated player references are not valid in play trigger scopes",
                    ));
                }
            };
            if !actor_matches {
                return Ok(false);
            }
            // The filters read event provenance: instances keep their
            // definition after leaving play, so an action still matches
            // once it has moved to the discard.
            event.affected_cards.iter().try_fold(false, |matched, card| {
                if matched {
                    return Ok(true);
                }
                played_card_matches(state, *card, *kind, filter.as_ref())
            })
        }
        TriggerExpr::CharacterQuested { card, player } => {
            quest_trigger_matches(event, card.as_deref(), *player, source, controller, state)
        }
        TriggerExpr::ChallengeDeclared { participation } => Ok(event.kind
            == EventKind::ChallengeDeclared
            && challenge_declaration_role_matches(state, event, *participation, source)),
        TriggerExpr::CharacterBanishedInChallenge { participation, filter } => {
            use crate::expression::values::ChallengeParticipation;
            use crate::state::events::ChallengeRole;
            if event.kind != EventKind::CharacterBanishedInChallenge {
                return Ok(false);
            }
            let Some(provenance) = &event.challenge else {
                return Err(ResolutionError::Unsupported(
                    "a challenge banishment event without challenge provenance",
                ));
            };
            let watcher = source;
            let participation_matches = match participation {
                ChallengeParticipation::Banisher => watcher == Some(provenance.banisher),
                ChallengeParticipation::Victim => event.source == watcher && watcher.is_some(),
                ChallengeParticipation::ChallengerVictim => {
                    event.source == watcher
                        && watcher.is_some()
                        && provenance.victim_role == ChallengeRole::Challenger
                }
                ChallengeParticipation::DefenderVictim => {
                    event.source == watcher
                        && watcher.is_some()
                        && provenance.victim_role == ChallengeRole::Defender
                }
                ChallengeParticipation::AnotherControlledVictim => {
                    event.controller == controller && event.source != watcher
                }
            };
            if !participation_matches {
                return Ok(false);
            }
            banished_filter_matches(state, event, filter.as_ref(), source, controller)
        }
        TriggerExpr::CharacterBanished { filter } => {
            if !matches!(event.kind, EventKind::Banished | EventKind::CharacterBanishedInChallenge)
            {
                return Ok(false);
            }
            banished_filter_matches(state, event, Some(filter), source, controller)
        }
        TriggerExpr::StartOfTurn => Ok(event.kind == EventKind::StartOfTurnStarted),
        TriggerExpr::EndOfTurn => Ok(event.kind == EventKind::EndOfTurnStarted),
    }
}

/// Whether a banishment event satisfies victim relationship, controller,
/// classification, printed-name, and effective-keyword filters.
fn banished_filter_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    filter: Option<&crate::expression::values::BanishedCardFilter>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    use crate::expression::values::{BanishedCardSource, NameMatchMode};
    let Some(filter) = filter else { return Ok(true) };
    let source_matches = match filter.source {
        BanishedCardSource::Any => true,
        BanishedCardSource::Source => source.is_some() && event.source == source,
        BanishedCardSource::OtherThanSource => source.is_some() && event.source != source,
    };
    if !source_matches {
        return Ok(false);
    }
    if let Some(owner) = filter.owner {
        let owner_matches = match owner {
            PlayerRef::You => event.controller == controller,
            PlayerRef::Opponent => state
                .players
                .opponents_of(controller)
                .map_err(ResolutionError::from)?
                .contains(&event.controller),
            PlayerRef::Any => true,
            PlayerRef::Iterated => {
                return Err(ResolutionError::Unsupported(
                    "iterated player references are not valid in banishment trigger filters",
                ));
            }
        };
        if !owner_matches {
            return Ok(false);
        }
    }
    if let Some(keyword) = filter.keyword {
        if !event.subject_keywords.contains(&keyword) {
            return Ok(false);
        }
    }
    let Some(card) = event.affected_cards.first() else { return Ok(false) };
    let Some(instance) = state.instances.get(card) else { return Ok(false) };
    if !state
        .kind_matches(&instance.definition_id, crate::expression::values::KindFilter::Character)
    {
        return Ok(false);
    }
    let Some(definition) = state.definitions.get(&instance.definition_id) else {
        return Ok(false);
    };
    if let Some(required) = &filter.classifications {
        let has_all = required
            .iter()
            .all(|wanted| definition.classifications.iter().any(|have| have == wanted));
        if !has_all {
            return Ok(false);
        }
    }
    if let Some(name) = &filter.name {
        let matched = match &name.mode {
            NameMatchMode::PrintedName => definition.name.matches_printed_name(&name.name),
            NameMatchMode::AnyName => definition.name.matches_any_name(&name.name),
            NameMatchMode::AnyNameOf(_) => {
                return Err(ResolutionError::Unsupported(
                    "reference-derived names are not valid in banishment trigger filters",
                ));
            }
        };
        if !matched {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether one played card satisfies the kind and optional printed-definition
/// filters of a play trigger.
fn played_card_matches(
    state: &GameState,
    card: CardInstanceId,
    kind: crate::expression::values::KindFilter,
    filter: Option<&crate::expression::values::PlayedCardFilter>,
) -> Result<bool, ResolutionError> {
    let Some(instance) = state.instances.get(&card) else { return Ok(false) };
    if !state.kind_matches(&instance.definition_id, kind) {
        return Ok(false);
    }
    let Some(definition) = state.definitions.get(&instance.definition_id) else {
        return Ok(false);
    };
    let Some(filter) = filter else { return Ok(true) };
    if let Some(required) = &filter.classifications {
        let has_all = required
            .iter()
            .all(|wanted| definition.classifications.iter().any(|have| have == wanted));
        if !has_all {
            return Ok(false);
        }
    }
    if let Some(name) = &filter.name {
        use crate::expression::values::NameMatchMode;
        let matched = match &name.mode {
            NameMatchMode::PrintedName => definition.name.matches_printed_name(&name.name),
            NameMatchMode::AnyName => definition.name.matches_any_name(&name.name),
            NameMatchMode::AnyNameOf(_) => {
                return Err(ResolutionError::Unsupported(
                    "reference-derived names are not valid in played-card trigger filters",
                ));
            }
        };
        if !matched {
            return Ok(false);
        }
    }
    if let Some(cost) = filter.cost {
        return Ok(cost.op.holds(i64::from(definition.cost), i64::from(cost.value)));
    }
    Ok(true)
}

/// Issues an effect identifier for a queued bag entry.
fn next_bag_entry_id(
    state: &mut GameState,
) -> Result<crate::state::EffectInstanceId, ResolutionError> {
    state.next_effect_id().map_err(ResolutionError::from)
}

/// A payment-choices implementation that pays the branch a player chose.
struct FixedBranchChoice {
    branch: usize,
}

impl FixedBranchChoice {
    const fn new(branch: usize) -> Self {
        Self { branch }
    }
}

impl PaymentChoices for FixedBranchChoice {
    fn choose_branch(&mut self, _branches: usize) -> Option<usize> {
        Some(self.branch)
    }
}

/// The zone and owner a search source refers to.
struct ZoneSource {
    zone: Zone,
    owner: PlayerRef,
}

/// Extracts the searched zone from a reveal source; only zones are
/// searchable.
fn search_source(from: &RevealSource) -> Result<ZoneSource, ResolutionError> {
    match from {
        RevealSource::Zone { zone, owner } => Ok(ZoneSource { zone: *zone, owner: *owner }),
        RevealSource::TopOfDeck { owner, .. } => Ok(ZoneSource { zone: Zone::Deck, owner: *owner }),
        RevealSource::Group(_) => Err(ResolutionError::Unsupported(
            "searching a bound group is not supported; search a zone instead",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::effects::{ModifierCharacteristic, PerPlayerScope};
    use crate::expression::keyword::{Keyword, KeywordKind};
    use crate::expression::values::{
        CardQuery, Chooser, ComparisonOp, GroupRef, KindFilter, OutcomeMetric, Predicate,
        Projection, TriggerExpr,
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
    fn up_to_removal_takes_its_amount_from_each_target_independently() {
        let (mut state, first_card, first_object, second_card, second_object) =
            two_damaged_characters();
        let effect = EffectExpr::RemoveDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                BindingId::new("friends").expect("valid"),
            ))),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(3))),
            bind: Some(BindingId::new("removed").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(first_object));
        resolver
            .context
            .bind_cards(BindingId::new("friends").expect("valid"), [first_card, second_card]);
        resolver.run(&mut state).expect("resolves");

        // "Remove up to 3 damage from each of your characters": every
        // character heals up to the full amount, not a shared budget.
        assert_eq!(state.objects.get(&first_object).expect("object").damage, 0);
        assert_eq!(state.objects.get(&second_object).expect("object").damage, 2);
        match resolver.context().binding(&BindingId::new("removed").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 5, "2 + 3 across both targets"),
            other => panic!("expected the removed amount, got {other:?}"),
        }
    }

    /// Two damaged in-play characters (2 and 5 damage) with their cards
    /// returned for binding setup.
    fn two_damaged_characters(
    ) -> (GameState, CardInstanceId, ObjectInstanceId, CardInstanceId, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character("test-bear", 3, 3);
        let id = def.id.clone();
        state.add_definition(def);
        let mut cards = Vec::new();
        for _ in 0..2 {
            let card = state.create_instance(id.clone(), PlayerId::new(1)).expect("create");
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
            cards.push(card);
        }
        let first_object = state.object_for_instance(cards[0]).expect("object");
        let second_object = state.object_for_instance(cards[1]).expect("object");
        state.objects.get_mut(&first_object).expect("object").damage = 2;
        state.objects.get_mut(&second_object).expect("object").damage = 5;
        (state, cards[0], first_object, cards[1], second_object)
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
    fn create_replacement_effect_creates_a_working_replacement() {
        let (mut state, object) = play_state();
        // Regression: F-10. The effect creates a real runtime replacement;
        // it no longer errors or silently becomes a no-op.
        let effect = EffectExpr::CreateReplacement {
            applies_to: ConditionExpr::All(Vec::new()),
            effect: Box::new(gain(1)),
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("create replacement");

        assert_eq!(state.replacements.len(), 1);
        let replacement = state.replacements.values().next().expect("replacement");
        assert_eq!(replacement.source, Some(object));
        assert_eq!(replacement.controller, PlayerId::new(1));
        assert_eq!(replacement.duration, Duration::ThisTurn);

        let mut proposed = Resolver::for_effect(gain(5), context_for(object));
        proposed.run(&mut state).expect("resolve replaced effect");
        assert_eq!(lore(&state, PlayerId::new(1)), 1);
        assert!(state.replacements.is_empty(), "the node-scoped replacement was consumed");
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
        assert_eq!(state.modifiers.len(), 1);
        assert_eq!(
            state.modifiers.values().next().expect("the modifier").duration,
            Duration::ThisTurn,
            "the effect's duration reaches the modifier rather than hardcoding source-indefinite"
        );
    }

    #[test]
    fn granted_keywords_apply_with_their_configured_duration() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::GrantKeyword {
            target: ObjectRef::Source,
            keyword: Keyword::Evasive,
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert!(state.has_keyword(object, KeywordKind::Evasive).expect("query"));
        assert_eq!(
            state.active_keyword_grants(object).expect("grants").len(),
            1,
            "duplicate grants do not stack, so one instance is recorded per grant"
        );

        state.advance_turn().expect("advance");
        assert!(!state.has_keyword(object, KeywordKind::Evasive).expect("query"));
    }

    #[test]
    fn a_clause_without_legal_targets_does_not_stop_independent_clauses() {
        let (mut state, object) = play_state();
        // The binding holds a card that is not in play, so the exert clause
        // has no legal target and affects nothing.
        let gone = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(2))
            .expect("create vanished card");
        state
            .place_card(gone, Zone::Hand, PlayerId::new(2), Visibility::FaceDown, None)
            .expect("deal to hand");

        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Exert {
                target: ObjectRef::Binding(BindingId::new("gone").expect("valid")),
                bind: None,
            },
            gain(3),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.context.bind_cards(BindingId::new("gone").expect("valid"), [gone]);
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
    fn a_play_cards_clause_resolves_from_a_bag_ability_trigger() {
        let (mut state, object) = play_state();
        // A second character waits in player 1's hand as the play's target.
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        // The trigger optionally plays the hand card for free and then
        // gains lore: the accepted optional nests the selection choice one
        // frame deep, so the clause after it proves the parent frames
        // resume across the choice (CR 6.2, CR 1.5.5.3, CR 6.7.8).
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Optional {
                effect: Box::new(EffectExpr::Sequence(vec![
                    EffectExpr::Select {
                        selection: Box::new(CardSelection {
                            query: CardQuery {
                                keyword: None,
                                zone: Zone::Hand,
                                owner: PlayerRef::You,
                                card_type: KindFilter::Any,
                                classifications: None,
                                name: None,
                                inks: None,
                                cost: None,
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
                        bind: BindingId::new("chosenplay").expect("binding"),
                    },
                    EffectExpr::PlayCards {
                        cards: ReferenceExpr::Binding(
                            BindingId::new("chosenplay").expect("binding"),
                        ),
                        player: PlayerRef::You,
                        cost: EffectPlayCost::Free,
                        restrictions: crate::expression::effects::EffectPlayRestrictions::default(),
                    },
                ])),
                bind_outcome: Some(BindingId::new("outcome").expect("binding")),
            },
            gain(2),
        ]);
        let triggered = TriggeredAbility {
            id: Some(
                crate::expression::ability::AbilityId::new("free_play_trigger")
                    .expect("ability id"),
            ),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect,
            usage_policy: UsagePolicy::Unlimited,
        };
        let mut context = context_for(object);
        context.triggering_card = Some(hand_card);
        let entry = BagEntry::new(
            crate::state::EffectInstanceId::new(7),
            crate::state::QueuedPayload::Ability(Box::new(triggered)),
            context,
        );
        state.zones.add_to_bag(entry, PlayerId::new(1)).expect("queue the trigger");

        let watermark = state.event_log.len();
        let mut resolver = Resolver::for_turn_checkpoints(watermark);
        // The bag barrier surfaces the trigger; answering it runs the free
        // play, which waits for the optional acceptance and the card
        // selection.
        resolver.run(&mut state).expect("runs to the bag choice");
        resolver.submit_bag_ability(crate::state::EffectInstanceId::new(7)).expect("bag answer");
        resolver.run(&mut state).expect("runs to the optional");
        resolver.submit_optional(OptionalAnswer::Accepted).expect("accept");
        resolver.run(&mut state).expect("runs to the card choice");
        resolver.submit_cards(&[hand_card]).expect("choose the card");
        resolver.run(&mut state).expect("the free play completes");

        // The played card entered play for free and the clause after the
        // selection choice still resolved.
        let location =
            state.instances.get(&hand_card).and_then(|instance| instance.location).expect("played");
        assert_eq!(location.zone, Zone::Play, "the free play entered the play zone");
        assert_eq!(lore(&state, PlayerId::new(1)), 2, "the clause after the play resolved");
        assert!(
            state.event_log.iter().any(|event| {
                event.kind == EventKind::PlayedCard && event.affected_cards == vec![hand_card]
            }),
            "the free play recorded its play event"
        );
        assert!(
            state.payment_history.last().is_some_and(|payment| {
                payment.purpose == PaymentPurpose::AlternateCost
                    && payment.paid_ink_cards.is_empty()
            }),
            "the free play paid no ink"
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

    #[test]
    fn deal_damage_records_the_damage_source_as_provenance() {
        let (mut state, object) = play_state();
        let other = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                other,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let other_object = state.object_for_instance(other).expect("object");

        let effect = EffectExpr::DealDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
            source: Some(Box::new(ReferenceExpr::Binding(
                BindingId::new("damage_source").expect("valid"),
            ))),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.context.bind_cards(BindingId::new("damage_source").expect("valid"), [other]);
        resolver.run(&mut state).expect("resolves");

        let event = state
            .event_log
            .iter()
            .find(|event| event.kind == EventKind::DamageDealt)
            .expect("a damage event");
        assert_eq!(
            event.source,
            Some(other_object),
            "the explicit damage source is the event's provenance, not the effect's source"
        );
    }

    #[test]
    fn drawn_cards_are_recorded_on_the_draw_event() {
        let (mut state, object) = play_state();
        let deck_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(deck_card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deck");

        let effect = EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        let event = state
            .event_log
            .iter()
            .find(|event| event.kind == EventKind::CardDrawn)
            .expect("a draw event");
        assert_eq!(event.affected_cards, vec![deck_card], "the drawn card is provenance");
    }
}

#[cfg(test)]
mod choice_validation_tests {
    //! Self-contained coverage for the validated choice vocabulary. This
    //! module does not share helpers with `tests` so it can be read on its
    //! own.

    use super::*;
    use crate::expression::values::{
        CardQuery, CardSelection, Distinctness, KindFilter, SelectionVisibility,
    };
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::Player;

    fn character(id: &str, cost: u8) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.replace('-', " "), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 3,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn play_state() -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character("test-bear", 3);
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

    fn select_effect(query: CardQuery, quantity: Quantity, bind: &str) -> EffectExpr {
        EffectExpr::Select {
            selection: Box::new(CardSelection {
                query,
                quantity,
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            bind: BindingId::new(bind).expect("valid"),
        }
    }

    #[test]
    fn an_inline_selection_resolves_like_the_bound_form() {
        // The bound form selects into "chosen" and exerts the binding; the
        // inline form exerts the selection directly. Both must produce the
        // same choice, event, and final state.
        let bound = EffectExpr::Sequence(vec![
            select_effect(play_query(), Quantity::Exactly(1), "chosen"),
            EffectExpr::Exert {
                target: ObjectRef::Binding(BindingId::new("chosen").expect("valid")),
                bind: None,
            },
        ]);
        let inline = EffectExpr::Exert {
            target: ObjectRef::Select(Box::new(CardSelection {
                query: play_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            })),
            bind: None,
        };

        let mut exerted_events = Vec::new();
        for effect in [bound, inline] {
            let (mut state, _) = play_state();
            let other = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create");
            state
                .place_card(
                    other,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
            let other_object = state.object_for_instance(other).expect("object");

            let mut resolver = Resolver::for_effect(effect, context_for(other_object));
            let outcome = resolver.run(&mut state).expect("runs to the choice");
            assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
            resolver.submit_cards(&[other]).expect("choose the character");
            resolver.run(&mut state).expect("the exert completes");

            assert!(
                !state.objects.get(&other_object).expect("object").ready,
                "the chosen object is exerted"
            );
            exerted_events.push(
                state
                    .event_log
                    .iter()
                    .filter(|event| event.kind == EventKind::ObjectExerted)
                    .count(),
            );
        }
        assert_eq!(exerted_events[0], exerted_events[1], "both forms record one exert event");
    }

    fn play_query() -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: KindFilter::Character,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
        }
    }

    fn hand_query() -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Hand,
            owner: PlayerRef::You,
            card_type: KindFilter::Any,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
        }
    }

    #[test]
    fn card_selections_offer_only_legal_candidates() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let effect = select_effect(play_query(), Quantity::Exactly(1), "chosen");
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");

        let pending = resolver.pending_choice().expect("pending");
        let ChoiceRequest::Cards { candidates, quantity } = pending.request else {
            panic!("a card choice is pending");
        };
        assert_eq!(quantity, Quantity::Exactly(1));
        assert_eq!(candidates.len(), 1, "only the in-play character is offered");
        assert_ne!(candidates[0], hand_card, "the hand card is not a candidate");

        assert!(matches!(
            resolver.submit_cards(&[hand_card]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(matches!(resolver.submit_cards(&[]), Err(ResolutionError::IllegalChoice { .. })));
        assert!(matches!(resolver.submit_mode(0), Err(ResolutionError::ChoiceMismatch { .. })));

        let legal = candidates[0];
        resolver.submit_cards(&[legal]).expect("legal submission");
        resolver.run(&mut state).expect("completes");
        match resolver.context().binding(&BindingId::new("chosen").expect("valid")) {
            Some(Binding::Cards(cards)) => {
                assert_eq!(cards, &BTreeSet::from([legal]));
            }
            other => panic!("expected the selection binding, got {other:?}"),
        }
    }

    #[test]
    fn choices_are_attributed_to_their_resolved_chooser() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::Specific(PlayerRef::Opponent),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        assert_eq!(
            resolver.pending_choice().expect("pending").chooser,
            PlayerId::new(2),
            "the opponent is the choosing player"
        );
    }

    #[test]
    fn triggering_player_choices_use_the_triggering_player() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::TriggeringPlayer,
        };
        let mut context = context_for(object);
        context.triggering_player = Some(PlayerId::new(2));
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("suspends");
        assert_eq!(resolver.pending_choice().expect("pending").chooser, PlayerId::new(2));

        // Without a triggering player the same effect fails loudly.
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::TriggeringPlayer,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_)),));
    }

    #[test]
    fn random_choices_fail_loudly_until_the_rng_is_wired() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::Random,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn a_short_mandatory_selection_resolves_with_its_available_candidates() {
        let (mut state, object) = play_state();
        // Exactly one character is in play, so Exactly(2) cannot be fully
        // satisfied: the shortfall resolves with the available candidate
        // (CR 1.2.3) instead of fizzling or deadlocking.
        let effect = select_effect(play_query(), Quantity::Exactly(2), "chosen");
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let outcome = resolver.run(&mut state).expect("resolves");
        let ResolutionOutcome::AwaitingChoice(pending) = outcome else {
            panic!("expected a suspended choice, got {outcome:?}");
        };
        let ChoiceRequest::Cards { candidates, quantity } = pending.request else {
            panic!("expected a card choice, got {:?}", pending.request);
        };
        assert_eq!(candidates.len(), 1, "the one available candidate is offered");
        assert_eq!(quantity, Quantity::Exactly(1), "the minimum is clamped to what exists");
    }

    #[test]
    fn a_mandatory_selection_without_candidates_resolves_with_no_effect() {
        let (mut state, object) = play_state();
        let effect = select_effect(hand_query(), Quantity::Exactly(1), "chosen");
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves without suspending");

        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(
            resolver.failures()[0].kind,
            super::super::step::FailureKind::UnavailableMandatoryChoice
        );
        match resolver.context().binding(&BindingId::new("chosen").expect("valid")) {
            Some(Binding::Cards(cards)) => assert!(cards.is_empty()),
            other => panic!("expected an empty binding, got {other:?}"),
        }
    }

    #[test]
    fn move_cards_applies_the_answered_selection() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Discard,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: Some(BindingId::new("moved").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_cards(&[hand_card]).expect("submit");
        resolver.run(&mut state).expect("completes");

        assert_eq!(
            state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1)).expect("discard"),
            &[hand_card]
        );
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand"),
            [] as [CardInstanceId; 0]
        );
        assert!(state.event_log.iter().any(|event| event.affected_cards.contains(&hand_card)));
    }

    #[test]
    fn all_matching_moves_resolve_without_a_subset_choice() {
        let (mut state, object) = play_state();
        let first = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
        }

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::AllMatching,
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Discard,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: Some(BindingId::new("moved").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("all matches resolve automatically");

        assert!(resolver.pending_choice().is_none(), "all-matching is not a subset choice");
        assert_eq!(
            state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1)).expect("discard"),
            &[first, second]
        );
        match resolver.context().binding(&BindingId::new("moved").expect("valid")) {
            Some(Binding::Cards(cards)) => {
                assert_eq!(cards, &BTreeSet::from([first, second]));
            }
            other => panic!("expected the moved binding, got {other:?}"),
        }
    }

    #[test]
    fn all_matching_deck_moves_skip_subset_selection_but_keep_ordering() {
        let (mut state, object) = play_state();
        let first = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
        }

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::AllMatching,
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Deck,
            placement: Placement::Bottom,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("automatic selection reaches ordering");

        match resolver.pending_choice().expect("ordering pending").request {
            ChoiceRequest::Ordering { ref cards } => {
                assert_eq!(cards, &vec![first, second]);
            }
            other => panic!("expected only the ordering choice, got {other:?}"),
        }
        resolver.submit_ordering(&[second, first]).expect("order bottom to top");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck"),
            &[second, first]
        );
    }

    #[test]
    fn multi_card_deck_moves_wait_for_the_owner_ordering_choice() {
        let (mut state, object) = play_state();
        let first = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
        }

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::Exactly(2),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Deck,
            placement: Placement::Bottom,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: Some(BindingId::new("moved").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_cards(&[first, second]).expect("select both");
        resolver.run(&mut state).expect("requeues the ordering choice");

        match resolver.pending_choice().expect("ordering pending").request {
            ChoiceRequest::Ordering { ref cards } => assert_eq!(cards.len(), 2),
            other => panic!("expected an ordering choice, got {other:?}"),
        }
        assert!(matches!(
            resolver.submit_ordering(&[first]),
            Err(ResolutionError::IllegalChoice { .. })
        ));

        resolver.submit_ordering(&[second, first]).expect("order bottom to top");
        resolver.run(&mut state).expect("completes");
        let deck = state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck");
        assert_eq!(deck, &[second, first], "the submitted order is preserved");
    }

    #[test]
    fn damage_selections_apply_to_the_answered_objects() {
        let (mut state, object) = play_state();
        let other = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                other,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let other_object = state.object_for_instance(other).expect("object");

        let effect = EffectExpr::PutDamage {
            target: ObjectTarget::Select(Box::new(CardSelection {
                query: play_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            })),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
            bind: Some(BindingId::new("hit").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_cards(&[other]).expect("select");
        resolver.run(&mut state).expect("completes");

        assert_eq!(state.objects.get(&other_object).expect("object").damage, 2);
        assert_eq!(state.objects.get(&object).expect("object").damage, 0);
    }

    #[test]
    fn cost_branch_choices_drive_one_of_payments() {
        let (mut state, object) = play_state();
        let cost = CostExpr::OneOf(vec![
            CostExpr::Ink(ValueExpr::Fixed(1)),
            CostExpr::Ink(ValueExpr::Fixed(3)),
        ]);
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PayThen {
                cost: Box::new(cost),
                effect: Box::new(EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(4)),
                    bind: None,
                }),
                bind_payment: None,
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends for the branch");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingPayment(_)));

        assert!(matches!(
            resolver.submit_cost_branch(5),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        resolver.submit_cost_branch(0).expect("pay the cheap branch");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 5);
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 3);
    }

    #[test]
    fn name_choices_validate_against_the_loaded_namespace() {
        let (mut state, object) = play_state();
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        // A naming decision parked directly: the naming primitives land
        // with full card content, but validation is the choice layer's job.
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::Name,
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: Some(BindingId::new("named").expect("valid")),
            action: None,
            chooser: PlayerId::new(1),
        });

        assert!(matches!(
            resolver.submit_name("Not A Card", &state),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        resolver.submit_name("test bear", &state).expect("a loaded name");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            resolver.context().name_binding(&BindingId::new("named").expect("valid")),
            Some("test bear")
        );
    }

    #[test]
    fn player_choices_validate_candidates_count_and_type() {
        let (mut state, object) = play_state();
        // No production effect produces player choices yet; the validation
        // surface is exercised by parking the choice directly, the same way
        // the naming and mulligan coverage does.
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::Players {
                candidates: vec![PlayerId::new(1), PlayerId::new(2)],
                quantity: Quantity::Exactly(1),
            },
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: Some(BindingId::new("chosen_player").expect("valid")),
            action: None,
            chooser: PlayerId::new(1),
        });

        assert!(matches!(
            resolver.submit_players(&[PlayerId::new(7)]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(matches!(
            resolver.submit_players(&[PlayerId::new(1), PlayerId::new(2)]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(matches!(resolver.submit_mode(0), Err(ResolutionError::ChoiceMismatch { .. })));

        resolver.submit_players(&[PlayerId::new(2)]).expect("legal submission");
        resolver.run(&mut state).expect("completes");
        match resolver.context().binding(&BindingId::new("chosen_player").expect("valid")) {
            Some(Binding::Players(players)) => {
                assert_eq!(players, &BTreeSet::from([PlayerId::new(2)]));
            }
            other => panic!("expected the player binding, got {other:?}"),
        }
    }

    #[test]
    fn bag_ability_and_mulligan_choices_reject_foreign_options() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let foreign = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let _ = foreign;

        // Mulligan: only cards in the offered hand are legal.
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::Mulligan { hand: vec![hand_card] },
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: None,
            action: None,
            chooser: PlayerId::new(1),
        });
        let other = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        assert!(matches!(
            resolver.submit_mulligan(&[other]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(resolver.submit_mulligan(&[hand_card]).is_ok());

        // Bag ability: only the offered entries are legal.
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::BagAbility {
                entries: vec![crate::state::EffectInstanceId::new(1)],
            },
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: None,
            action: None,
            chooser: PlayerId::new(1),
        });
        assert!(matches!(
            resolver.submit_bag_ability(crate::state::EffectInstanceId::new(9)),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(resolver.submit_bag_ability(crate::state::EffectInstanceId::new(1)).is_ok());
    }
}

#[cfg(test)]
mod trigger_and_bag_tests {
    //! Self-contained coverage for game-state checks, the bag process, and
    //! the trigger lifecycle.

    use super::*;
    use crate::expression::ability::{AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility};
    use crate::expression::cost::Placement;
    use crate::expression::values::{
        CardQuery, KindFilter, NameFilter, NameMatchMode, Predicate, TriggerExpr, UsagePolicy,
    };
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::Player;

    fn definition_with_trigger(
        id: &str,
        guard: Option<ConditionExpr>,
        resolution_condition: Option<ConditionExpr>,
        usage_policy: UsagePolicy,
        effect: EffectExpr,
    ) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.replace('-', " "), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 2,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: Some(AbilityId::new("on_play").expect("valid")),
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard,
                resolution_condition,
                effect,
                usage_policy,
            }))],
            effects: vec![],
            play_options: vec![],
        }
    }

    fn cyclic_willpower_definition(id: &str) -> CardDefinition {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};

        let mut definition =
            definition_with_trigger(id, None, None, UsagePolicy::Unlimited, gain(0));
        definition.abilities.clear();
        definition.abilities.push(AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Willpower,
                operation: crate::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Willpower,
                    of: Box::new(ReferenceExpr::Source),
                }),
            },
        })));
        definition
    }

    fn gain(amount: i32) -> EffectExpr {
        EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }
    }

    /// A state with the given definition loaded and one instance of it in
    /// its owner's hand, plus a resolved in-play source object for effect
    /// context.
    fn hand_state(def: CardDefinition) -> (GameState, CardInstanceId, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let id = def.id.clone();
        state.add_definition(def);
        let held = state.create_instance(id, PlayerId::new(1)).expect("create");
        state
            .place_card(held, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut source_definition =
            definition_with_trigger("test-bear", None, None, UsagePolicy::Unlimited, gain(0));
        source_definition.abilities.clear();
        state.add_definition(source_definition);
        let source = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create source");
        state
            .place_card(
                source,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(source).expect("object");
        (state, held, object)
    }

    /// Plays the held card through a command so a `PlayedCard` event exists.
    fn play_held(state: &mut GameState, held: CardInstanceId) {
        state
            .apply_command(&crate::state::Command::MoveCard {
                instance_id: held,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play the held card");
    }

    fn context_for(object: ObjectInstanceId) -> EffectContext {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context
    }

    fn run_noop(state: &mut GameState, object: ObjectInstanceId) -> Resolver {
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver.run(state).expect("run");
        resolver
    }

    fn condition_always(value: bool) -> ConditionExpr {
        ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::Fixed(1)),
            op: crate::expression::values::ComparisonOp::Equal,
            right: Box::new(ValueExpr::Fixed(i32::from(value))),
        })
    }

    fn definition_with_condition(
        id: &str,
        condition: Option<ConditionExpr>,
        timing: ConditionTiming,
        usage_policy: UsagePolicy,
        effect: EffectExpr,
    ) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.replace('-', " "), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 2,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: Some(AbilityId::new("on_play").expect("valid")),
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition,
                condition_timing: timing,
                guard: None,
                resolution_condition: None,
                effect,
                usage_policy,
            }))],
            effects: vec![],
            play_options: vec![],
        }
    }

    #[test]
    fn an_intervening_condition_is_checked_again_at_resolution() {
        // The ability queues while its controller is active; the turn
        // passes, the intervening condition is false at resolution, and the
        // queued ability resolves with no effect (the CR intervening-if).
        let def = definition_with_condition(
            "test-intervening",
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
            ConditionTiming::Intervening,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the true queue-time check queues the ability"
        );
        state.advance_turn().expect("the opponent's turn begins");
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            0,
            "the intervening condition failed at resolution"
        );
    }

    #[test]
    fn a_trigger_time_condition_blocks_queueing_when_false() {
        let def = definition_with_condition(
            "test-at-trigger-false",
            Some(condition_always(false)),
            ConditionTiming::AtTrigger,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag"),
            &[],
            "the false trigger-time condition blocks queueing entirely"
        );
    }

    #[test]
    fn a_resolution_time_condition_queues_even_when_false_at_queue_time() {
        let def = definition_with_condition(
            "test-at-resolution-false",
            Some(condition_always(false)),
            ConditionTiming::AtResolution,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the resolution-time condition is not checked at queueing"
        );
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            0,
            "false at resolution: the ability resolves with no effect"
        );
    }

    #[test]
    fn guards_block_queueing_and_true_guards_queue_into_the_bag() {
        let def = definition_with_trigger(
            "test-guarded",
            Some(condition_always(false)),
            None,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        run_noop(&mut state, object);
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 0);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);

        let def = definition_with_trigger(
            "test-guarded",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        // The trigger queued and waits for the bag process.
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        resolver.submit_bag_ability(entry_id).expect("choose the ability");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 5);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[test]
    fn controller_is_active_guards_during_your_turn_triggers() {
        let guard = Some(ConditionExpr::Predicate(Predicate::ControllerIsActive));
        let def = definition_with_trigger(
            "test-active-turn",
            guard.clone(),
            None,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def.clone());
        play_held(&mut state, held);
        run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the controller is active on their own turn"
        );

        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        state.advance_turn().expect("the opponent's turn begins");
        run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag"),
            &[],
            "the trigger does not queue during an opponent's turn"
        );
    }

    #[test]
    fn resolution_conditions_evaluate_late_at_resolution_time() {
        // The guard passes at queue time, but the condition is false by the
        // time the ability resolves: it resolves with no effect.
        let def = definition_with_trigger(
            "test-late",
            Some(condition_always(true)),
            Some(condition_always(false)),
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 0);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[test]
    fn once_per_turn_receipts_are_consumed_by_resolution_not_queueing() {
        let def = definition_with_trigger(
            "test-once",
            Some(condition_always(true)),
            None,
            UsagePolicy::OncePerTurn,
            gain(1),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        // Two trigger instances join the bag from the same event (the
        // ability instance is scanned once per event, so simulate the
        // official scenario by queueing, resolving, then re-queueing).
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1);

        // A second trigger instance in the same turn resolves with no
        // effect: the receipt is spent.
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context.usage_key = Some(crate::state::UsageKey::Ability(
            state.ability_instances.keys().next().copied().expect("ability"),
        ));
        let ability = crate::expression::ability::TriggeredAbility {
            id: Some(AbilityId::new("on_play").expect("valid")),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::OncePerTurn,
        };
        let second = crate::state::BagEntry::new(
            state.next_effect_id().expect("id"),
            crate::state::QueuedPayload::Ability(Box::new(ability)),
            context,
        );
        state.zones.add_to_bag(second, PlayerId::new(1)).expect("queue");
        let mut resolver = run_noop(&mut state, object);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1, "the receipt was spent");
        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(resolver.failures()[0].kind, super::super::step::FailureKind::UsageExhausted);

        // The next turn the receipt is fresh again.
        state.advance_turn().expect("advance");
        let mut resolver = run_noop(&mut state, object);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 2);
    }

    #[test]
    fn once_per_resolution_is_spent_before_nested_work_and_later_bag_passes() {
        let def = definition_with_trigger(
            "test-once-resolution",
            Some(condition_always(true)),
            None,
            UsagePolicy::OncePerResolution,
            gain(1),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);

        // A second entry of the same ability waits in the bag, so the pass
        // after the first resolution could offer it again.
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context.usage_key = Some(crate::state::UsageKey::Ability(
            state.ability_instances.keys().next().copied().expect("ability"),
        ));
        let ability = crate::expression::ability::TriggeredAbility {
            id: Some(AbilityId::new("on_play").expect("valid")),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::OncePerResolution,
        };
        let second = crate::state::BagEntry::new(
            state.next_effect_id().expect("id"),
            crate::state::QueuedPayload::Ability(Box::new(ability)),
            context,
        );
        state.zones.add_to_bag(second, PlayerId::new(1)).expect("queue");
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 2);

        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        let first_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        resolver.submit_bag_ability(first_id).expect("choose the first");
        // A nested action announced inside the resolution interleaves
        // between the ability's effect and the rest of the bag process.
        resolver.schedule_nested_action(gain(0), context_for(object));
        resolver.run(&mut state).expect("the nested work and barrier suspend again");

        // The second entry resolves with no effect: the receipt was spent
        // when the first resolution's work completed, before the nested
        // action and this bag pass.
        let outcome = resolver.run(&mut state).expect("suspends at the next pass");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        let second_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        resolver.submit_bag_ability(second_id).expect("choose the second");
        resolver.run(&mut state).expect("completes");

        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            1,
            "the ability resolved exactly once in this resolution"
        );
        assert!(
            resolver
                .failures()
                .iter()
                .any(|failure| failure.kind == super::super::step::FailureKind::UsageExhausted),
            "the second attempt is an explicit no-effect outcome"
        );
    }

    #[test]
    fn floating_triggers_stay_active_outside_their_source_and_join_later() {
        let (mut state, _held, _object) = hand_state(definition_with_trigger(
            "test-floating",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        // The floating trigger's source card is played through a command:
        // the play event carries the created object as its provenance.
        let source_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(source_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        play_held(&mut state, source_card);
        let source_object = state.object_for_instance(source_card).expect("played object");

        // The floating trigger is created afterwards, matching that play.
        let trigger_effect = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::ThisCardPlayed,
            effect: Box::new(gain(2)),
            duration: Duration::ThisTurn,
        };
        let mut creator = Resolver::for_effect(trigger_effect, context_for(source_object));
        let outcome = creator.run(&mut state).expect("creates the floating trigger");
        // The play event is scanned at the creation effect's checkpoint; the
        // trigger queued and waits for the bag.
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));

        // The source card leaves play before the trigger resolves; the
        // payload travels with the queued work, so it still resolves.
        state
            .move_card(source_card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        creator.submit_bag_ability(entry_id).expect("choose the ability");
        creator.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 2);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[test]
    fn an_expired_floating_trigger_does_not_queue() {
        let (mut state, held, object) = hand_state(definition_with_trigger(
            "test-expiring",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        // A floating trigger that ends once any turn advances. The turn
        // boundary sweep runs before the TurnAdvanced event is recorded, so
        // the effect survives in state even though it has since expired.
        let trigger_effect = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::ThisCardPlayed,
            effect: Box::new(gain(2)),
            duration: Duration::UntilEvent(Box::new(
                crate::expression::values::EventQuery::CountEvents {
                    kind: EventKind::TurnAdvanced,
                    owner: PlayerRef::Any,
                    this_turn: false,
                },
            )),
        };
        // A source-less floating trigger watches any play.
        let mut creator =
            Resolver::for_effect(trigger_effect, EffectContext::for_controller(PlayerId::new(1)));
        creator.run(&mut state).expect("creates the floating trigger");
        assert_eq!(state.generated_effects.len(), 1);

        state.advance_turn().expect("advance");
        assert_eq!(
            state.generated_effects.len(),
            1,
            "the boundary sweep predates the expiry event, so the dead trigger is still present"
        );

        // A play after expiry must not queue the dead trigger. The played
        // card's own ability legitimately queues keyed by its ability
        // instance; the floating trigger would key by the generated effect.
        play_held(&mut state, held);
        run_noop(&mut state, object);
        let floating_entries = state
            .zones
            .bag(PlayerId::new(1))
            .expect("bag")
            .iter()
            .filter(|entry| {
                matches!(entry.context.usage_key, Some(crate::state::UsageKey::Effect(_)))
            })
            .count();
        assert_eq!(floating_entries, 0, "the expired floating trigger queued work");
    }

    #[test]
    fn transient_lethal_damage_does_not_banish_before_the_checkpoint() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-damage",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        // The effect deals lethal damage and then removes it again; the
        // checkpoint never sees lethal damage, so nothing banishes.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                bind: None,
            },
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(5))),
                bind: None,
            },
        ]);
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("resolves");
        assert!(state.objects.contains_key(&object), "transient lethal damage must not banish");
    }

    #[test]
    fn lethal_damage_banishes_at_the_checkpoint() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-damage",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let effect = EffectExpr::PutDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("resolves");
        assert!(
            !state.objects.contains_key(&object),
            "lethal damage banishes at the game-state check"
        );
        assert!(
            state.event_log.iter().any(|event| event.kind == EventKind::Banished),
            "the banish is recorded"
        );
    }

    #[test]
    fn f05_cyclic_willpower_lethal_check_errors_and_leaves_object_in_play() {
        let (mut state, held, _source) =
            hand_state(cyclic_willpower_definition("cyclic-willpower"));
        play_held(&mut state, held);
        let object = state.object_for_instance(held).expect("object");
        state.objects.get_mut(&object).expect("object").damage = 1;

        let evaluation = state.effective_characteristic(object, Characteristic::Willpower);
        assert!(matches!(
            evaluation,
            Err(crate::state::GameStateError::UnsupportedValue(
                "characteristic evaluation depth exceeded: cyclic modifier or static dependency"
            ))
        ));

        let mut resolver = Resolver::for_state_check(state.event_log.len());
        let result = resolver.run(&mut state);
        assert!(matches!(
            result,
            Err(ResolutionError::State(crate::state::GameStateError::UnsupportedValue(
                "characteristic evaluation depth exceeded: cyclic modifier or static dependency"
            )))
        ));
        assert_eq!(state.objects.get(&object).expect("object remains in play").damage, 1);
    }

    #[test]
    fn f05_lethal_move_failure_is_a_typed_error() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-damage",
            None,
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        state.objects.get_mut(&object).expect("object").damage = 2;
        state.zones.remove_from_play(object).expect("detach object from the play zone");

        let result = Resolver::apply_state_conditions(&mut state);
        assert!(
            matches!(
                result,
                Err(ResolutionError::State(crate::state::GameStateError::Zone(
                    crate::state::ZoneError::ObjectNotInPlay
                )))
            ),
            "unexpected result: {result:?}"
        );
        assert!(state.objects.contains_key(&object));
    }

    #[test]
    fn the_bag_passes_in_turn_order_and_resolves_fully_per_player() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-bag",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(1),
        ));
        // Both players hold one pending ability; player 1 is active.
        for player in [PlayerId::new(1), PlayerId::new(2)] {
            let ability = crate::expression::ability::TriggeredAbility {
                id: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: gain(1),
                usage_policy: UsagePolicy::Unlimited,
            };
            let context = EffectContext::for_controller(player);
            let entry = crate::state::BagEntry::new(
                state.next_effect_id().expect("id"),
                crate::state::QueuedPayload::Ability(Box::new(ability)),
                context,
            );
            state.zones.add_to_bag(entry, player).expect("queue");
        }
        let first_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let second_id = state.zones.bag(PlayerId::new(2)).expect("bag")[0].effect_id;

        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let mut resolver = Resolver::for_effect(gain(0), context);

        // Active player first.
        let outcome = resolver.run(&mut state).expect("suspends");
        let PendingChoice { chooser, .. } = match outcome {
            ResolutionOutcome::AwaitingChoice(choice) => choice,
            other => panic!("expected a bag choice, got {other:?}"),
        };
        assert_eq!(chooser, PlayerId::new(1), "the active player chooses first");
        resolver.submit_bag_ability(first_id).expect("resolve");
        resolver.run(&mut state).expect("passes to player 2");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1);

        let outcome = resolver.run(&mut state).expect("suspends for player 2");
        let PendingChoice { chooser, .. } = match outcome {
            ResolutionOutcome::AwaitingChoice(choice) => choice,
            other => panic!("expected a bag choice, got {other:?}"),
        };
        assert_eq!(chooser, PlayerId::new(2), "the bag passes in turn order");
        resolver.submit_bag_ability(second_id).expect("resolve");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1);
        assert_eq!(state.lore_of(PlayerId::new(2)).expect("lore"), 1);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
        assert_eq!(state.zones.bag(PlayerId::new(2)).expect("bag"), []);
    }

    #[test]
    fn a_player_resolves_their_own_bag_abilities_in_any_order() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-bag",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(1),
        ));
        // Two pending abilities for the same player, distinguishable by
        // their lore gain: the chooser may resolve either first.
        for amount in [1, 2] {
            let ability = crate::expression::ability::TriggeredAbility {
                id: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: gain(amount),
                usage_policy: UsagePolicy::Unlimited,
            };
            let entry = crate::state::BagEntry::new(
                state.next_effect_id().expect("id"),
                crate::state::QueuedPayload::Ability(Box::new(ability)),
                EffectContext::for_controller(PlayerId::new(1)),
            );
            state.zones.add_to_bag(entry, PlayerId::new(1)).expect("queue");
        }

        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let mut resolver = Resolver::for_effect(gain(0), context);

        let outcome = resolver.run(&mut state).expect("suspends");
        let ResolutionOutcome::AwaitingChoice(pending) = outcome else {
            panic!("expected a bag choice, got {outcome:?}");
        };
        let ChoiceRequest::BagAbility { entries } = pending.request else {
            panic!("expected a bag choice, got {:?}", pending.request);
        };
        assert_eq!(entries.len(), 2, "both abilities are offered");

        // The second-listed entry first: free ordering means the choice is
        // not positional, and both abilities still resolve exactly once.
        resolver.submit_bag_ability(entries[1]).expect("resolve the second first");
        resolver.run(&mut state).expect("first resolution runs");
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            2,
            "the chosen ability's effect resolved, not the first-listed one's",
        );

        let outcome = resolver.run(&mut state).expect("suspends for the remaining ability");
        let ResolutionOutcome::AwaitingChoice(pending) = outcome else {
            panic!("expected a bag choice, got {outcome:?}");
        };
        let ChoiceRequest::BagAbility { entries } = pending.request else {
            panic!("expected a bag choice, got {:?}", pending.request);
        };
        assert_eq!(entries.len(), 1, "only the unchosen ability remains");
        resolver.submit_bag_ability(entries[0]).expect("resolve the rest");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 3);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the scenario builds a full definition, a bag entry, and a multi-step flow"
    )]
    #[test]
    fn late_triggers_join_a_later_bag_pass() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-late",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(1),
        ));
        // A card waits in hand; the first bag ability will move it into
        // play, whose event queues the freshly created floating trigger for
        // a later bag pass.
        state.add_definition(CardDefinition {
            id: "test-bear".parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "test bear".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 1,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 1,
                willpower: 5,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        });
        let played = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(played, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let ability = crate::expression::ability::TriggeredAbility {
            id: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![
                EffectExpr::CreateTrigger {
                    trigger: TriggerExpr::ThisCardPlayed,
                    effect: Box::new(gain(10)),
                    duration: Duration::ThisTurn,
                },
                EffectExpr::MoveCards {
                    selection: Box::new(CardSelection {
                        query: CardQuery {
                            keyword: None,
                            zone: Zone::Hand,
                            owner: PlayerRef::You,
                            card_type: KindFilter::Any,
                            classifications: None,
                            name: Some(NameFilter {
                                name: "test bear".to_owned(),
                                mode: NameMatchMode::PrintedName,
                            }),
                            inks: None,
                            cost: None,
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
                    destination: Zone::Play,
                    placement: Placement::Top,
                    destination_owner: DestinationOwner::EffectController,
                    enter_exerted: false,
                    bind: None,
                },
            ]),
            usage_policy: UsagePolicy::Unlimited,
        };
        // The ability's context has no source, so the floating trigger it
        // creates watches any play.
        let entry = crate::state::BagEntry::new(
            state.next_effect_id().expect("id"),
            crate::state::QueuedPayload::Ability(Box::new(ability)),
            EffectContext::for_controller(PlayerId::new(1)),
        );
        state.zones.add_to_bag(entry, PlayerId::new(1)).expect("queue");
        let first_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;

        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends for the bag");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(first_id).expect("resolve the ability");

        // The ability creates the floating trigger and moves the card into
        // play; the selection then needs its own answer.
        resolver.run(&mut state).expect("suspends for the selection");
        let ChoiceRequest::Cards { candidates, .. } =
            resolver.pending_choice().expect("pending").request
        else {
            panic!("expected the card selection for the play");
        };
        assert_eq!(candidates, vec![played]);
        resolver.submit_cards(&[played]).expect("play the card");

        // The moved card's play event queues the floating trigger, which
        // resolves through a later bag pass without another submission
        // beyond its own bag choice.
        let mut choice_count = 0;
        loop {
            match resolver.run(&mut state).expect("run") {
                ResolutionOutcome::Completed => break,
                ResolutionOutcome::AwaitingChoice(pending) => {
                    let ChoiceRequest::BagAbility { entries } = pending.request else {
                        panic!("expected a bag choice, got {:?}", pending.request);
                    };
                    choice_count += 1;
                    assert!(choice_count <= 2, "the late trigger resolves once");
                    resolver.submit_bag_ability(entries[0]).expect("resolve");
                }
                other @ ResolutionOutcome::AwaitingPayment(_) => {
                    panic!("unexpected outcome {other:?}")
                }
            }
        }
        assert_eq!(choice_count, 1, "the late trigger joined a later pass");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 10);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }
}

#[cfg(test)]
mod duration_and_replacement_tests {
    //! Self-contained coverage for duration expiry and replacement
    //! application.

    use super::*;
    use crate::expression::values::{ComparisonOp, EventQuery, Predicate};
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::Player;

    fn gain(amount: i32) -> EffectExpr {
        EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }
    }

    fn play_state() -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = CardDefinition {
            id: "test-bear".parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "test bear".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 5,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
        };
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
        (state, object)
    }

    fn context_for(object: ObjectInstanceId) -> EffectContext {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context
    }

    fn condition_always(value: bool) -> ConditionExpr {
        ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::Fixed(1)),
            op: ComparisonOp::Equal,
            right: Box::new(ValueExpr::Fixed(i32::from(value))),
        })
    }

    fn lore(state: &GameState) -> u32 {
        state.lore_of(PlayerId::new(1)).expect("lore")
    }

    #[test]
    fn duration_checkpoints_expire_event_scoped_effects() {
        let (mut state, object) = play_state();
        // A modifier that ends when a song is played, plus a floating
        // trigger with the same duration.
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                crate::state::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::AmountTiming::Continuous,
                None,
                Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                    kind: crate::expression::values::KindFilter::Song,
                })),
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add modifier");
        state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                    kind: crate::expression::values::KindFilter::Song,
                })),
                None,
                None,
            )
            .expect("create effect");
        assert_eq!(state.modifiers.len(), 1);
        assert_eq!(state.generated_effects.len(), 1);

        // No song played yet: the checkpoint keeps both.
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(state.modifiers.len(), 1);
        assert_eq!(state.generated_effects.len(), 1);
    }

    #[test]
    fn duration_checkpoints_sweep_effects_once_their_event_occurs() {
        let (mut state, object) = play_state();
        let duration = || {
            Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                kind: crate::expression::values::KindFilter::Character,
            }))
        };
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                crate::state::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::AmountTiming::Continuous,
                None,
                duration(),
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add modifier");
        state
            .create_generated_effect(Some(object), PlayerId::new(1), duration(), None, None)
            .expect("create effect");

        // The event occurs: player 1 plays a character.
        let played = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(played, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .apply_command(&crate::state::Command::MoveCard {
                instance_id: played,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play");

        // The resolution's duration checkpoint sweeps both.
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(state.modifiers.len(), 0, "the expired modifier is swept");
        assert_eq!(state.generated_effects.len(), 0, "the expired generated effect is swept");
    }

    #[test]
    fn this_turn_effects_stay_active_through_the_end_of_turn_phase() {
        let (mut state, object) = play_state();
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                crate::state::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add modifier");

        state.begin_end_of_turn_phase().expect("end of turn");
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("strength"),
            4,
            "ThisTurn modifiers stay active through the whole End-of-Turn phase"
        );

        state.advance_turn().expect("the turn boundary");
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("strength"),
            2,
            "they end at the turn boundary"
        );
    }

    #[test]
    fn a_replacement_rewrites_exactly_one_node_in_place() {
        let (mut state, object) = play_state();
        state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create replacement");

        // The replacement rewrites the first proposed node in place; with
        // the current node-scoping an instance rewrites exactly one node,
        // and the sibling clause executes as originally defined — with no
        // post-event undo.
        let effect = EffectExpr::Sequence(vec![gain(5), gain(5)]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state), 6, "one node gained 1, the sibling kept its 5");
    }

    #[test]
    fn sibling_clauses_continue_when_a_replacement_rewrites_one_node() {
        let (mut state, object) = play_state();
        // The replacement rewrites the FIRST proposed node only: it expires
        // after its UntilEvent window closes... it stays applicable, so
        // scope it with a condition that holds for one node by binding the
        // receipt: duplicates do not stack within a node, and here the
        // second clause differs in shape. Instead verify the sibling
        // executed as originally defined by making the rewrite a no-effect
        // clause and checking the sibling's lore still landed.
        state
            .create_replacement(
                Some(object),
                PlayerId::new(1),
                condition_always(true),
                EffectExpr::Bind {
                    name: BindingId::new("rewritten").expect("valid"),
                    value: Box::new(ValueExpr::Fixed(1)),
                },
                Duration::ThisTurn,
            )
            .expect("create replacement");

        let effect = EffectExpr::Sequence(vec![
            gain(5),
            EffectExpr::Bind {
                name: BindingId::new("sibling").expect("valid"),
                value: Box::new(ValueExpr::Fixed(7)),
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        match resolver.context().binding(&BindingId::new("sibling").expect("valid")) {
            Some(Binding::Value(value)) => assert_eq!(*value, 7, "the sibling kept its clause"),
            other => panic!("expected the sibling binding, got {other:?}"),
        }
        assert_eq!(lore(&state), 0, "the first node was rewritten to a no-effect clause");
    }

    #[test]
    fn the_affected_player_chooses_among_applicable_replacements() {
        let (mut state, object) = play_state();
        let first = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create");
        let second = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(3),
                Duration::ThisTurn,
            )
            .expect("create");

        let mut resolver = Resolver::for_effect(gain(5), context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends for the choice");
        let PendingChoice { request, chooser } = match outcome {
            ResolutionOutcome::AwaitingChoice(choice) => choice,
            other => panic!("expected a replacement choice, got {other:?}"),
        };
        assert_eq!(chooser, PlayerId::new(1));
        let ChoiceRequest::Replacement { options } = request else {
            panic!("expected a replacement choice");
        };
        assert_eq!(options.len(), 2);

        // Only the chosen one rewrites the node.
        resolver.submit_replacement(second).expect("choose the second");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state), 3);
        let _ = first;
    }

    #[test]
    fn modified_events_produce_correct_history_without_undo() {
        let (mut state, object) = play_state();
        state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create replacement");

        let mut resolver = Resolver::for_effect(gain(5), context_for(object));
        resolver.run(&mut state).expect("resolves");

        // History reflects the modified event: one lore event with the
        // modified amount, not the original amount followed by a reversal.
        assert_eq!(lore(&state), 1);
        let gained_events =
            state.event_log.iter().filter(|event| event.kind == EventKind::LoreGained).count();
        assert_eq!(gained_events, 1, "the modified event occurred once, with no undo");
    }
}
