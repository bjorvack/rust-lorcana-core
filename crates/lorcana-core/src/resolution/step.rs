//! Scheduled resolution work: the typed step vocabulary.

use crate::expression::cost::CostExpr;
use crate::expression::effects::EffectExpr;
use crate::expression::values::{BindingId, Quantity};

use crate::state::queue::EffectContext;

/// One frame of effect work: the remaining clauses of one sequence level.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct EffectFrame {
    /// The clauses of this sequence level, in written order.
    pub(crate) clauses: Vec<EffectExpr>,
    /// The index of the next clause to resolve.
    pub(crate) next: usize,
    /// The outcome to bind when this frame completes, for optional clauses
    /// whose accepted effect resolved as a sub-frame.
    pub(crate) completed_binding: Option<FrameOutcomeBinding>,
}

/// What an optional clause binds when its accepted effect finishes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FrameOutcomeBinding {
    /// The binding name for the [`crate::expression::effects::OptionalOutcome`].
    pub(crate) bind: Option<BindingId>,
    /// The event-log length when the accepted effect started, so "resolved"
    /// versus "chosen but no effect" is read from whether any event was
    /// recorded since.
    pub(crate) events_before: usize,
}

/// A cursor over effect work: a stack of sequence frames plus the creation
/// context the work resolves against.
///
/// Clause steps are identified by the order they execute (depth-first,
/// written order), which is what [`crate::expression::values::EffectStepId`]
/// references from later clauses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffectCursor {
    pub(crate) frames: Vec<EffectFrame>,
    pub(crate) context: EffectContext,
    /// The number of clauses executed since the effect started.
    pub(crate) executed: u32,
    /// Whether completing this work schedules a game-state check.
    pub(crate) schedules_check: bool,
}

impl EffectCursor {
    /// Builds a cursor resolving `effect` with `context`.
    ///
    /// A root-level sequence is flattened into the frame so written clause
    /// positions match [`crate::expression::values::EffectStepId`] values.
    #[must_use]
    pub fn new(effect: EffectExpr, context: EffectContext) -> Self {
        let clauses = match effect {
            EffectExpr::Sequence(clauses) => clauses,
            other => vec![other],
        };
        Self {
            frames: vec![EffectFrame { clauses, next: 0, completed_binding: None }],
            context,
            executed: 0,
            schedules_check: false,
        }
    }

    /// Builds a cursor from prebuilt frames, inheriting the check
    /// scheduling of the work it continues.
    #[must_use]
    pub(crate) fn with_frames(
        frames: Vec<EffectFrame>,
        context: EffectContext,
        executed: u32,
        schedules_check: bool,
    ) -> Self {
        Self { frames, context, executed, schedules_check }
    }

    /// Whether every frame has been exhausted.
    #[must_use]
    pub(crate) fn is_finished(&self) -> bool {
        self.frames.is_empty()
    }

    /// The next clause to execute, if any.
    #[must_use]
    pub(crate) fn current_clause(&self) -> Option<&EffectExpr> {
        let frame = self.frames.last()?;
        frame.clauses.get(frame.next)
    }

    /// Advances past the current clause.
    pub(crate) fn advance(&mut self) {
        if let Some(frame) = self.frames.last_mut() {
            frame.next += 1;
        }
    }

    /// Pushes a nested sequence level.
    pub(crate) fn push_frame(&mut self, clauses: Vec<EffectExpr>) {
        self.frames.push(EffectFrame { clauses, next: 0, completed_binding: None });
    }

    /// Pops an exhausted frame and returns the outcome binding it owes, if
    /// any.
    pub(crate) fn pop_frame(&mut self) -> Option<FrameOutcomeBinding> {
        let frame = self.frames.pop()?;
        frame.completed_binding
    }

    /// Drops the top frame without settling its outcome binding; used when
    /// a declined option or unpayable cost skips its dependent clause.
    pub(crate) fn drop_top_frame(&mut self) {
        self.frames.pop();
    }
}

/// A player decision the machine waits for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChoiceRequest {
    /// Accept or decline an optional clause.
    Optional,
    /// Select exactly one mode by index.
    Mode {
        /// The number of modes offered.
        mode_count: usize,
    },
    /// Select modes within the quantity, by index.
    Modes {
        /// The number of modes offered.
        mode_count: usize,
        /// How many modes may be selected.
        quantity: Quantity,
    },
}

/// The answer to a pending choice.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChoiceAnswer {
    /// Accept or decline an optional clause.
    Optional(OptionalAnswer),
    /// The selected mode index.
    Mode(usize),
    /// The selected mode indices, in selection order.
    Modes(Vec<usize>),
}

/// Whether a player accepted an optional clause.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionalAnswer {
    /// The player declined; the clause does not run.
    Declined,
    /// The player accepted; the clause runs.
    Accepted,
}

/// A choice waiting for a player's answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingChoice {
    /// What is being decided.
    pub request: ChoiceRequest,
    /// Who decides; the effect controller unless the choice says otherwise.
    pub chooser: crate::state::PlayerId,
}

/// A payment the machine waits for before continuing its dependent clause.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingPayment {
    /// The cost to pay.
    pub cost: Box<CostExpr>,
    /// Who pays.
    pub payer: crate::state::PlayerId,
}

/// The kinds of typed failure outcomes a resolution can record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailureKind {
    /// The cost of a cost-gated clause could not be paid.
    UnpayableCost,
    /// A mandatory choice had no legal candidate or no answer.
    UnavailableMandatoryChoice,
    /// The player declined an optional effect.
    DeclinedOption,
    /// Resolution reached a capability the machine does not implement.
    UnsupportedCapability,
}

/// One recorded failure outcome.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordedFailure {
    /// What kind of failure occurred.
    pub kind: FailureKind,
    /// The controller of the effect that failed.
    pub controller: crate::state::PlayerId,
    /// Why the failure happened.
    pub reason: &'static str,
}

/// The result of one machine run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolutionOutcome {
    /// All scheduled work completed.
    Completed,
    /// A player decision is pending; submit an answer to continue.
    AwaitingChoice(PendingChoice),
    /// A payment is pending; submit the payment outcome to continue.
    AwaitingPayment(PendingPayment),
}

/// One unit of scheduled resolution work.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolutionStep {
    /// Effect work driven by a cursor over the effect tree.
    Effect {
        /// The remaining work.
        cursor: EffectCursor,
    },
    /// A nested action's effect: scheduled after its parent effect but
    /// before older bag triggers.
    NestedAction {
        /// The nested work.
        cursor: EffectCursor,
    },
    /// Pay a cost; the dependent effect continues only after success.
    Payment {
        /// The cost to pay.
        cost: Box<CostExpr>,
        /// Binds the payment's used resources when set.
        bind_payment: Option<BindingId>,
        /// The work that continues after the payment resolves.
        continuation: EffectCursor,
    },
    /// A player decision; the parked work continues after the answer.
    Choice {
        /// What is being decided.
        request: ChoiceRequest,
        /// The submitted answer, when one has arrived.
        answer: Option<ChoiceAnswer>,
        /// The work that continues after the choice resolves.
        continuation: EffectCursor,
        /// Binds an optional clause's outcome or a selected mode index.
        bind_outcome: Option<BindingId>,
    },
    /// The boundary where nested actions resolve before older bag triggers.
    BagBarrier,
    /// An official game-state-check checkpoint; the fixpoint lands with the
    /// bag work (change task 3.1).
    GameStateCheck,
    /// A duration-expiry checkpoint; typed expiry lands with the duration
    /// work (change task 4.1).
    DurationCheckpoint,
}
