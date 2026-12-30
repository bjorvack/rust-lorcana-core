//! The resolution loop: consuming scheduled steps against game state.
//!
//! The machine never recurses through the effect tree. Effect work advances
//! one clause at a time through an [`EffectCursor`]; nested sequences push
//! frames, and completion pops them. When a clause hands control to a
//! payment or a choice, it yields a step that owns the remaining work, so
//! the parent cursor is never parked mid-tree: the yielded step carries the
//! parent's remaining clauses below the payment or choice that must resolve
//! first.

use self::matching::object_ref_from;
use super::error::ResolutionError;
use super::step::{
    ChoiceAnswer, ChoiceRequest, DamageDelivery, EffectCursor, EffectFrame, FrameOutcomeBinding,
    PendingChoice, PendingPayment, ResolutionOutcome, ResolutionStep, SelectionAction,
};
use crate::expression::ability::{ConditionTiming, TriggeredAbility};
use crate::expression::cost::CostExpr;
use crate::expression::effects::{
    AmountSpec, EffectExpr, ObjectRef, ObjectTarget, OptionalOutcome, RevealSource,
};
use crate::expression::keyword::KeywordKind;
use crate::expression::values::{
    CardSelection, Chooser, Distinctness, EffectStepId, EventKind, PlayerRef, SelectionVisibility,
    UsagePolicy, Zone,
};
use crate::state::events::EventCause;
use crate::state::planner::PaymentRecord;
use crate::state::queue::EffectContext;
use crate::state::{Binding, CardInstanceId, GameState, ResolutionContext, Visibility};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod choices;
mod effects;
mod matching;
mod references;
mod replacements;
mod triggers;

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
    /// The facts of the event node currently being proposed, derived from
    /// the clause about to execute; the chosen replacement's rewrite reads
    /// them from its frame context (CR 6.5).
    proposed_event: Option<crate::state::ProposedEventFacts>,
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
        let mut resolver = Self {
            pending: VecDeque::from([ResolutionStep::Effect { cursor }]),
            nested: VecDeque::new(),
            scanned_events: 0,
            applied_replacements: BTreeSet::new(),
            proposed_event: None,
            context: ResolutionContext::new(),
            limits: ResolutionLimits::default(),
            steps_consumed: 0,
            failures: Vec::new(),
        };
        // A context carrying a binding snapshot seeds the typed context, so
        // created-trigger work and other snapshot carriers resolve with the
        // bindings they were created with.
        let seeded: Vec<(crate::expression::values::BindingId, Binding)> = resolver
            .pending
            .front()
            .and_then(|step| match step {
                ResolutionStep::Effect { cursor } => {
                    Some(cursor.context.bindings.clone().into_iter().collect::<Vec<_>>())
                }
                _ => None,
            })
            .unwrap_or_default();
        for (name, binding) in seeded {
            resolver.context.seed_binding(name, binding);
        }
        resolver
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
            proposed_event: None,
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
            proposed_event: None,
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
                        // Named payment bindings the cost's leaves declared —
                        // a `DiscardBound` discard, a `BanishBound` banish —
                        // seed the dependent effect's context, so its clauses
                        // read the paid cards through `PaidWith` (CR 1.5.4's
                        // named payments).
                        for (name, paid) in record.payment_bindings {
                            self.context.bind_paid_cards(name, paid.cards, paid.last_known);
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
                // CR 6.5.8: when the player chooses one instance of a
                // replacement effect, the other offered instances of that
                // same effect cease to exist — removed without applying,
                // consuming receipts, or recording history.
                if let (ChoiceRequest::Replacement { options }, ChoiceAnswer::Replacement(chosen)) =
                    (&request, &answer)
                {
                    Self::cease_unchosen_duplicates(state, options, *chosen);
                }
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
                        let outcome = if state.events.log.len() > binding.events_before {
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
            // self-replacements apply first, the affected player chooses
            // among multiple applicants, one application per node, duplicates
            // do not stack, and the remaining applicants re-evaluate against
            // the rewritten event (CR 6.5.7.3). A rewritten node executes the
            // replacement's clause instead of the proposed one; sibling
            // clauses continue as originally defined. A rewrite re-proposes
            // only while its clause proposes facts — a rewrite that proposes
            // nothing is terminal for its node, and the pipeline never
            // re-proposes an output it cannot describe.
            let from_replacement = cursor.top_frame_from_replacement();
            if !from_replacement {
                self.applied_replacements.clear();
            }
            // Derive the proposed event's facts from the clause about to
            // run so replacement predicates can match the node and the
            // rewrite can read its amount (CR 6.5).
            let clause = match cursor.frames.last() {
                Some(EffectFrame::Sequence { clauses, next, .. }) => clauses.get(*next),
                _ => None,
            };
            let context = cursor.top_context();
            let derived = self.proposed_event_facts(clause, &context, state)?;
            if !from_replacement || derived.is_some() {
                self.proposed_event = derived;
                let (selfs, others) = self.applicable_replacements(&context, state)?;
                // CR 6.5.7.1: a self-replacement applies first — a single one
                // applies without a choice, and several self-applicants are
                // chosen among. The remaining applicants face the event as it
                // now exists: on a re-proposal pass that is the rewritten
                // event (CR 6.5.7.3).
                if selfs.len() == 1 {
                    let chosen = selfs[0];
                    let _ = cursor.take_current_clause();
                    self.apply_node_replacement(chosen, cursor, state)?;
                    continue;
                }
                let offered = if selfs.is_empty() { others } else { selfs };
                match offered.len() {
                    0 => {}
                    1 => {
                        let chosen = offered[0];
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
                            request: ChoiceRequest::Replacement { options: offered },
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
            match self.execute_clause(clause, step_id, cursor, &context, state)? {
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
            let recorded = state.events.log.len().saturating_sub(before);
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
        *events_before = Some(state.events.log.len());
        let child_context = context.clone().for_iterated(player);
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
        context: &EffectContext,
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
                if self.evaluate_condition(&condition, context, state)? {
                    cursor.push_frame(vec![*then_effect]);
                } else if let Some(otherwise) = else_effect {
                    cursor.push_frame(vec![*otherwise]);
                }
                Ok(ClauseFlow::Pushed)
            }
            EffectExpr::Bind { name, value } => {
                let evaluated = self.evaluate_value(&value, context, state)?;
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
                        events_before: state.events.log.len(),
                    });
                }
                // Inside per-player iteration the iterated player chooses:
                // "each player may draw" gives every player their own
                // decision (CR 1.1 "you" reads the deciding player).
                let chooser = context.iterated_player.unwrap_or(context.controller);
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
                let chooser = self.resolve_chooser(chooser, context, state)?;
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
                let chooser = self.resolve_chooser(chooser, context, state)?;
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
                let scope = self.resolve_scope(players, context, state)?;
                cursor.push_per_player_frame(scope, vec![vec![*effect]], per_player_bind);
                Ok(ClauseFlow::Pushed)
            }
            EffectExpr::PhasedForEachPlayer { players, phases, per_player_bind } => {
                let scope = self.resolve_scope(players, context, state)?;
                let phased = phases.into_iter().map(|clause| vec![clause]).collect();
                cursor.push_per_player_frame(scope, phased, per_player_bind);
                Ok(ClauseFlow::Pushed)
            }
            EffectExpr::ApplyModifier {
                target,
                characteristic,
                amount,
                operation,
                duration,
                unless,
            } => {
                if let ObjectRef::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        None,
                        SelectionAction::ApplyModifier {
                            characteristic,
                            amount,
                            operation,
                            duration,
                            unless,
                        },
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_objects(&target, context, state)?;
                self.apply_modifier_to_objects(
                    objects,
                    characteristic,
                    &amount,
                    operation,
                    &duration,
                    unless.as_ref(),
                    context,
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
                let objects = self.resolve_objects(&target, context, state)?;
                Self::grant_ability_to_objects(objects, &ability, &duration, context, state)?;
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
                let objects = self.resolve_objects(&target, context, state)?;
                Self::grant_keyword_to_objects(objects, &keyword, &duration, context, state)?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::GrantPermission { target, grant, duration } => {
                if let ObjectRef::Select(selection) = target {
                    return self.inline_selection_step(
                        &selection,
                        None,
                        SelectionAction::GrantPermission { grant, duration },
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_objects(&target, context, state)?;
                for object in objects {
                    if !state.objects.contains_key(&object) {
                        continue;
                    }
                    state.add_permission_modifier(
                        object,
                        grant,
                        None,
                        duration.clone(),
                        context.generation_event,
                        context.controller,
                    )?;
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::DrawCardOwners { of, count, bind } => {
                let cards = self.resolve_reference_cards(&of, context, state)?;
                let evaluated = self.evaluate_value(&count, context, state)?;
                let wanted = usize::try_from(evaluated.max(0)).unwrap_or(usize::MAX);
                // Ascending card-instance order keeps the per-card draws
                // deterministic: each referenced card's owner draws the
                // count, so "its player" applies per referenced card.
                let mut drawn_total: u32 = 0;
                for card in &cards {
                    let Some(instance) = state.instances.get(card) else { continue };
                    let target_player = instance.owner;
                    let mut drawn: u32 = 0;
                    for _ in 0..wanted {
                        match state.draw_from_deck(target_player)? {
                            Some(drawn_card) => {
                                Self::record_event_parts(
                                    state,
                                    EventKind::CardDrawn,
                                    context.source,
                                    context,
                                    vec![drawn_card],
                                    &[],
                                )?;
                                drawn = drawn.saturating_add(1);
                            }
                            None => break,
                        }
                    }
                    drawn_total = drawn_total.saturating_add(drawn);
                }
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_gained = i64::from(drawn_total);
                });
                self.bind_value(bind, i64::from(drawn_total));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::CreateTrigger { trigger, effect, duration, carry_bindings } => {
                // Snapshot the named bindings now: the delayed wording's
                // "them" must survive past this resolution, and queue-time
                // guards evaluate without bindings, so resolution reads the
                // snapshot (design D10).
                let mut bindings = BTreeMap::new();
                for name in &carry_bindings {
                    let binding = self
                        .context
                        .binding(name)
                        .cloned()
                        .ok_or_else(|| ResolutionError::UnknownBinding(name.clone()))?;
                    bindings.insert(name.clone(), binding);
                }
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
                state.create_generated_effect_with_bindings(
                    context.source,
                    context.controller,
                    duration,
                    Some(ability),
                    context.generation_event,
                    bindings,
                )?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::PlayCards { cards, player, cost, restrictions, enter_exerted } => {
                self.play_cards_for_effect(
                    &cards,
                    player,
                    &cost,
                    &restrictions,
                    enter_exerted,
                    context,
                    state,
                )?;
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::CreatePaymentReduction { amount, kind, duration, condition } => {
                let amount = self.evaluate_value(&amount, context, state)?;
                if amount < 0 || amount > i64::from(i32::MAX) {
                    return Err(ResolutionError::Unsupported(
                        "payment reductions require a nonnegative representable amount",
                    ));
                }
                let adjustment = -i32::try_from(amount).map_err(|_| {
                    ResolutionError::State(crate::state::GameStateError::IntegerOverflow)
                })?;
                // The condition re-evaluates while the reduction is pending,
                // so it is stored on the modifier; its source-scoped reads
                // resolve against the object that created the reduction.
                state.add_payment_modifier(
                    adjustment,
                    crate::state::PaymentModifierScope::NextCardPlayed { filter: kind },
                    context.controller,
                    None,
                    duration.clone(),
                    condition.clone(),
                    context.source,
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
            EffectExpr::SelectPlayers { selection, bind } => {
                if let Some(step) =
                    self.player_selection_step(&selection, bind, None, cursor, state)?
                {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::RecordChosen { cards } => {
                // Publish the choice as a CardChosen event so watchers of
                // "is chosen" abilities see it (CR 8.13.1). The binding is
                // read from the resolution context; a missing or empty
                // binding means no card was chosen, which records nothing.
                let affected: Vec<CardInstanceId> = match self.context.binding(&cards) {
                    Some(Binding::Cards(chosen)) => chosen.iter().copied().collect(),
                    _ => Vec::new(),
                };
                if !affected.is_empty() {
                    let context = cursor.top_context();
                    Self::record_event_parts(
                        state,
                        EventKind::CardChosen,
                        context.source,
                        &context,
                        affected,
                        &[],
                    )?;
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
            EffectExpr::MoveToLocation { characters, destination, free_move, bind } => {
                let destination_object =
                    self.resolve_move_destination(&destination, context, state)?;
                if let ObjectRef::Select(selection) = characters.as_ref() {
                    return self.inline_selection_step(
                        selection,
                        bind,
                        SelectionAction::MoveToLocation {
                            destination: destination_object,
                            free_move,
                        },
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_objects(&characters, context, state)?;
                let outcome = Self::move_characters_to_location(
                    &objects,
                    destination_object,
                    free_move,
                    context,
                    state,
                )?;
                self.record_move_outcome(&outcome, context);
                self.bind_affected(bind, &outcome.moved, cursor, state);
                let affected_cards = Self::top_cards_of(&outcome.moved, state);
                self.record_outcome(step_id, |outcome| {
                    outcome.affected = affected_cards;
                });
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
                let objects = self.resolve_objects(&target, context, state)?;
                let mut affected = Vec::new();
                for object in objects {
                    if state.objects.contains_key(&object) && state.exert_object(object).is_ok() {
                        Self::record_event(
                            state,
                            EventKind::ObjectExerted,
                            context,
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
                let objects = self.resolve_objects(&target, context, state)?;
                for object in objects {
                    // Readying an already-ready object is no readying, so
                    // no event is recorded (CR 3.2.1.1 parity with the
                    // Ready step).
                    let exerted = state.objects.get(&object).is_some_and(|object| !object.ready);
                    if exerted && state.ready_object(object).is_ok() {
                        Self::record_event(
                            state,
                            EventKind::ObjectReadied,
                            context,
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
                        self.resolve_objects(&object_ref, context, state)?.into_iter().next()
                    }
                    None => None,
                };
                if let Some(step) = self.damage_step(
                    &target,
                    &amount,
                    source_object,
                    DamageDelivery::Dealt,
                    bind,
                    step_id,
                    cursor,
                    context,
                    state,
                )? {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::PutDamage { target, amount, bind } => {
                if let Some(step) = self.damage_step(
                    &target,
                    &amount,
                    None,
                    DamageDelivery::Put,
                    bind,
                    step_id,
                    cursor,
                    context,
                    state,
                )? {
                    return Ok(ClauseFlow::Yield(Box::new(step)));
                }
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::RemoveDamage { target, amount, bind } => {
                if let ObjectTarget::Select(selection) = target {
                    let expr = match amount {
                        AmountSpec::Exactly(expr) | AmountSpec::UpTo(expr) => expr,
                    };
                    let evaluated = self.evaluate_value(&expr, context, state)?;
                    let limit = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
                    return self.inline_selection_step(
                        &selection,
                        bind,
                        SelectionAction::RemoveDamage { amount: limit },
                        cursor,
                        state,
                    );
                }
                let objects = self.resolve_object_target(&target, context, state)?;
                let removed = self.remove_damage(&objects, &amount, context, state)?;
                let affected_cards = Self::top_cards_of(&objects, state);
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_removed = i64::from(removed);
                    outcome.affected = affected_cards;
                });
                self.bind_value(bind, i64::from(removed));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::MoveDamage { from, to, amount, bind } => {
                let from_objects = self.resolve_object_target(&from, context, state)?;
                let removed = self.remove_damage(&from_objects, &amount, context, state)?;
                let mut moved = 0;
                if removed > 0 {
                    let to_objects = self.resolve_object_target(&to, context, state)?;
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
                let target_player = self.resolve_player(player, context, state)?;
                let evaluated = self.evaluate_value(&amount, context, state)?;
                let gained = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
                if gained > 0 {
                    state.gain_lore(target_player, gained)?;
                    Self::record_event(
                        state,
                        EventKind::LoreGained,
                        context,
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
                let target_player = self.resolve_player(player, context, state)?;
                let evaluated = self.evaluate_value(&amount, context, state)?;
                let proposed = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
                // The actual loss respects the zero floor (CR 1.11.1).
                let lost = state.remove_lore_in_place(target_player, proposed)?;
                if lost > 0 {
                    Self::record_event(state, EventKind::LoreLost, context, &[], &[target_player])?;
                }
                self.record_outcome(step_id, |outcome| {
                    outcome.amount_removed = i64::from(lost);
                });
                self.bind_value(bind, i64::from(lost));
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Draw { player, count, bind } => {
                let target_player = self.resolve_player(player, context, state)?;
                let evaluated = self.evaluate_value(&count, context, state)?;
                let wanted = usize::try_from(evaluated.max(0)).unwrap_or(usize::MAX);
                let mut drawn: u32 = 0;
                for _ in 0..wanted {
                    match state.draw_from_deck(target_player)? {
                        Some(card) => {
                            Self::record_event_parts(
                                state,
                                EventKind::CardDrawn,
                                context.source,
                                context,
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
                let objects = self.resolve_object_target(&target, context, state)?;
                let mut affected = Vec::new();
                let mut banished_cards = Vec::new();
                for object in objects {
                    let Some(game_object) = state.objects.get(&object) else { continue };
                    let victim_controller = game_object.controller;
                    let Some(top) = game_object.top_instance() else { continue };
                    // Read before the move dissolves the object (CR 5.6.6).
                    let subject_at_location = game_object.at_location;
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
                                subject_at_location,
                            )
                            .map_err(ResolutionError::from)?;
                        affected.push(object);
                        banished_cards.push(top);
                    }
                }
                // The banished cards left play, so the binding holds their
                // last-known instances (CR 7.1.6): effects referring to
                // "that card" after a banishment still resolve.
                self.bind_cards(bind, banished_cards.iter().copied());
                let affected_cards = Self::top_cards_of(&affected, state);
                self.record_outcome(step_id, |outcome| {
                    outcome.affected = affected_cards;
                });
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::Reveal { from, visibility, bind, per_player_bind } => {
                let _ = per_player_bind;
                let revealed = self.reveal_cards(&from, visibility, context, state)?;
                self.bind_cards(bind, revealed.iter().copied());
                Ok(ClauseFlow::Continue)
            }
            EffectExpr::LookAt { from, quantity, chooser: _, bind } => {
                let looked = self.look_at_cards(&from, quantity, context, state)?;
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
                for player in self.resolve_shuffle_scope(&owner, context, state)? {
                    state.shuffle_deck(player)?;
                    Self::record_event_parts(
                        state,
                        EventKind::DeckShuffled,
                        context.source,
                        context,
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
                    context: context.clone(),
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
            cursor.context.clone(),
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
}

/// The number of options a parked continuation frame holds.
fn continuation_mode_count(continuation: &EffectCursor) -> usize {
    match continuation.frames.last() {
        Some(EffectFrame::Sequence { clauses, .. }) => clauses.len(),
        _ => 0,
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

/// The zone and owner a search source refers to.
struct ZoneSource {
    zone: Zone,
    owner: PlayerRef,
}

/// Extracts the searched zone from a reveal source; only zones are
/// searchable.
fn search_source(from: &RevealSource) -> Result<ZoneSource, ResolutionError> {
    match from {
        RevealSource::Zone { zone, owner } => Ok(ZoneSource { zone: *zone, owner: owner.clone() }),
        RevealSource::TopOfDeck { owner, .. } => {
            Ok(ZoneSource { zone: Zone::Deck, owner: owner.clone() })
        }
        RevealSource::Group(_) => Err(ResolutionError::Unsupported(
            "searching a bound group is not supported; search a zone instead",
        )),
    }
}

#[cfg(test)]
mod tests;
