//! Scheduled resolution work: the typed step vocabulary.

use serde::{Deserialize, Serialize};

use crate::expression::cost::CostExpr;
use crate::expression::effects::EffectExpr;
use std::collections::BTreeMap;

use crate::expression::values::{BindingId, Quantity, UsagePolicy};

use crate::expression::values::Zone;
use crate::state::queue::EffectContext;

/// One frame of effect work. Sequence frames advance through their clauses;
/// per-player frames drive phased iteration over players.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum EffectFrame {
    /// The remaining clauses of one sequence level.
    Sequence {
        /// The clauses of this sequence level, in written order.
        clauses: Vec<EffectExpr>,
        /// The index of the next clause to resolve.
        next: usize,
        /// The outcome to bind when this frame completes, for optional
        /// clauses whose accepted effect resolved as a sub-frame.
        completed_binding: Option<FrameOutcomeBinding>,
        /// The creation context this frame's clauses resolve against; a
        /// per-player child frame carries the iterated player.
        context: EffectContext,
        /// Whether this frame is a replacement's rewrite: the replacement
        /// pipeline does not re-propose its own output, and the applied set
        /// resets when the frame completes.
        from_replacement: bool,
    },
    /// Phased per-player iteration: each phase completes for every player in
    /// turn order before any player begins the next phase.
    PerPlayer {
        /// The creation context the iteration runs in.
        context: EffectContext,
        /// The participating players, in turn order.
        players: Vec<crate::state::PlayerId>,
        /// The phases, resolved in written order.
        phases: Vec<Vec<EffectExpr>>,
        /// The phase currently running.
        phase: usize,
        /// The index of the player currently running the phase.
        player_index: usize,
        /// Binds the collected per-player group when the iteration ends.
        bind: Option<BindingId>,
        /// The parts collected so far, keyed by player.
        parts: BTreeMap<crate::state::PlayerId, crate::state::PerPlayerPart>,
        /// The event-log length before the current player's phase clauses
        /// started, so the part value reads what their clauses recorded;
        /// `None` when no player's clauses are running.
        events_before: Option<usize>,
    },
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
    /// The usage receipt successful completion of this work consumes, for
    /// abilities resolving from the bag. Consumption happens when the work
    /// finishes — before any nested actions or bag passes it schedules —
    /// so the ability cannot resolve again within its own resolution.
    pub(crate) usage_completion: Option<(crate::state::UsageKey, UsagePolicy)>,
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
            frames: vec![EffectFrame::Sequence {
                clauses,
                next: 0,
                completed_binding: None,
                context: context.clone(),
                from_replacement: false,
            }],
            context,
            executed: 0,
            schedules_check: false,
            usage_completion: None,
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
        usage_completion: Option<(crate::state::UsageKey, UsagePolicy)>,
    ) -> Self {
        Self { frames, context, executed, schedules_check, usage_completion }
    }

    /// The context the top frame's clauses resolve against.
    #[must_use]
    pub(crate) fn top_context(&self) -> EffectContext {
        match self.frames.last() {
            Some(
                EffectFrame::Sequence { context, .. } | EffectFrame::PerPlayer { context, .. },
            ) => context.clone(),
            None => self.context.clone(),
        }
    }

    /// The next clause of the top sequence frame, if any.
    #[must_use]
    pub(crate) fn top_clause(&self, next: usize) -> Option<EffectExpr> {
        match self.frames.last() {
            Some(EffectFrame::Sequence { clauses, .. }) => clauses.get(next).cloned(),
            Some(EffectFrame::PerPlayer { .. }) | None => None,
        }
    }

    /// Whether the top frame is a replacement's rewrite.
    #[must_use]
    pub(crate) fn top_frame_from_replacement(&self) -> bool {
        match self.frames.last() {
            Some(EffectFrame::Sequence { from_replacement, .. }) => *from_replacement,
            Some(EffectFrame::PerPlayer { .. }) | None => false,
        }
    }

    /// Takes the next clause of the top sequence frame.
    #[must_use]
    pub(crate) fn take_current_clause(&mut self) -> Option<EffectExpr> {
        match self.frames.last_mut() {
            Some(EffectFrame::Sequence { clauses, next, .. }) => {
                let clause = clauses.get(*next).cloned();
                *next += 1;
                clause
            }
            Some(EffectFrame::PerPlayer { .. }) | None => None,
        }
    }

    /// Pushes a nested sequence level, inheriting the top frame's context.
    pub(crate) fn push_frame(&mut self, clauses: Vec<EffectExpr>) {
        let context = self.top_context();
        self.frames.push(EffectFrame::Sequence {
            clauses,
            next: 0,
            completed_binding: None,
            context,
            from_replacement: false,
        });
    }

    /// Pushes a phased per-player iteration frame.
    pub(crate) fn push_per_player_frame(
        &mut self,
        players: Vec<crate::state::PlayerId>,
        phases: Vec<Vec<EffectExpr>>,
        bind: Option<BindingId>,
    ) {
        let context = self.top_context();
        self.frames.push(EffectFrame::PerPlayer {
            context,
            players,
            phases,
            phase: 0,
            player_index: 0,
            bind,
            parts: BTreeMap::new(),
            events_before: None,
        });
    }

    /// Pops an exhausted frame and returns the outcome binding it owes, if
    /// any.
    pub(crate) fn pop_frame(&mut self) -> Option<FrameOutcomeBinding> {
        match self.frames.pop()? {
            EffectFrame::Sequence { completed_binding, .. } => completed_binding,
            EffectFrame::PerPlayer { .. } => None,
        }
    }

    /// Drops the top frame without settling its outcome binding; used when
    /// a declined option or unpayable cost skips its dependent clause.
    pub(crate) fn drop_top_frame(&mut self) {
        self.frames.pop();
    }
}

/// A player decision the machine waits for.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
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
    /// Select cards from the offered candidates.
    Cards {
        /// The legal candidates, computed from the selection's query.
        candidates: Vec<crate::state::CardInstanceId>,
        /// How many to select.
        quantity: Quantity,
    },
    /// Select players from the offered candidates.
    Players {
        /// The legal candidates.
        candidates: Vec<crate::state::PlayerId>,
        /// How many to select.
        quantity: Quantity,
    },
    /// Name a card from the loaded definitions' namespaces.
    Name,
    /// Select one [`CostExpr::OneOf`] branch by index.
    CostBranch {
        /// The number of declared branches.
        branch_count: usize,
    },
    /// Select one of the chooser's own pending bag abilities.
    BagAbility {
        /// The pending bag entries offered, by effect instance.
        entries: Vec<crate::state::EffectInstanceId>,
    },
    /// Submit an ordering of the given cards, listed from the bottom of the
    /// group to the top.
    Ordering {
        /// The cards to order.
        cards: Vec<crate::state::CardInstanceId>,
    },
    /// Decide which cards to mulligan from the offered hand.
    Mulligan {
        /// The hand to decide over.
        hand: Vec<crate::state::CardInstanceId>,
    },
    /// Choose which applicable replacement rewrites the proposed node.
    Replacement {
        /// The applicable replacements, self-replacements first.
        options: Vec<crate::state::EffectInstanceId>,
    },
}

/// The answer to a pending choice.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub enum ChoiceAnswer {
    /// Accept or decline an optional clause.
    Optional(OptionalAnswer),
    /// The selected mode index.
    Mode(usize),
    /// The selected mode indices, in selection order.
    Modes(Vec<usize>),
    /// The selected cards.
    Cards(Vec<crate::state::CardInstanceId>),
    /// The selected players.
    Players(Vec<crate::state::PlayerId>),
    /// The named card name.
    Name(String),
    /// The selected branch index.
    CostBranch(usize),
    /// The selected bag entry, by effect instance.
    BagAbility(crate::state::EffectInstanceId),
    /// The submitted order, a permutation of the offered cards listed from
    /// the bottom of the group to the top.
    Ordering(Vec<crate::state::CardInstanceId>),
    /// The cards to mulligan, a subset of the offered hand.
    Mulligan(Vec<crate::state::CardInstanceId>),
    /// The chosen replacement, one of the offered options.
    Replacement(crate::state::EffectInstanceId),
}

/// Whether a damage application deals or puts the damage (CR 1.9.2.1).
///
/// Resist reduces damage dealt to an object (CR 8.8.1); damage put on or
/// moved onto the object is unaffected (CR 8.8.3).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DamageDelivery {
    /// The damage is dealt to the object; Resist reduces it (CR 8.8.1).
    Dealt,
    /// The damage is put on the object; Resist does not apply (CR 8.8.3).
    Put,
}

/// What a resolved card selection does with the answered cards.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SelectionAction {
    /// Move the answered cards to a destination zone.
    Move {
        /// Where they go.
        destination: Zone,
        /// Where in the destination they land.
        placement: crate::expression::cost::Placement,
        /// Whose destination zone cards land in.
        destination_owner: crate::expression::effects::DestinationOwner,
        /// Whether the move is publicly revealed.
        reveal: bool,
        /// Whether cards entering the inkwell land exerted (CR 7.5.6).
        enter_exerted: bool,
    },
    /// Move the answered characters to the destination location
    /// (CR 4.7): each arrival is announced through the move flow so
    /// arrival triggers resolve.
    MoveToLocation {
        /// The location to move to.
        destination: crate::state::ObjectInstanceId,
        /// Whether the destination's move cost is ignored.
        free_move: bool,
    },
    /// Discard the answered cards from their current zone.
    Discard,
    /// Put damage on the answered objects.
    Damage {
        /// How much damage each selected object takes.
        amount: u32,
        /// The damage source, when one exists.
        source: Option<crate::state::ObjectInstanceId>,
        /// Whether the damage is dealt (Resist applies) or put (CR 8.8.3).
        delivery: DamageDelivery,
    },
    /// Remove damage from the answered objects.
    RemoveDamage {
        /// The most damage each selected object loses.
        amount: u32,
    },
    /// Banish the answered objects.
    Banish,
    /// Exert the answered objects.
    Exert,
    /// Ready the answered objects.
    Ready,
    /// Apply a modifier to the answered objects.
    ApplyModifier {
        /// Which characteristic or rule the modifier changes.
        characteristic: crate::expression::effects::ModifierCharacteristic,
        /// The modifier amount and its timing.
        amount: crate::expression::effects::ValueTiming,
        /// How the modifier combines with the current value.
        operation: crate::expression::effects::ModifierOperation,
        /// How long the modifier lasts.
        duration: crate::expression::values::Duration,
        /// The escape condition that lifts a rule prevention, when the
        /// modifier is a rule prevention.
        unless: Option<crate::expression::values::ConditionExpr>,
    },
    /// Grant a keyword to the answered objects.
    GrantKeyword {
        /// The keyword to grant.
        keyword: crate::expression::Keyword,
        /// How long the grant lasts.
        duration: crate::expression::values::Duration,
    },
    /// Grant a named ability to the answered objects.
    GrantAbility {
        /// The ability to grant.
        ability: crate::expression::ability::AbilityId,
        /// How long the grant lasts.
        duration: crate::expression::values::Duration,
    },
    /// Permit the answered objects to take a normally-illegal action.
    GrantPermission {
        /// The permitted action.
        grant: crate::expression::ability::PermissionGrant,
        /// How long the grant lasts.
        duration: crate::expression::values::Duration,
    },
}

/// Whether a player accepted an optional clause.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionalAnswer {
    /// The player declined; the clause does not run.
    Declined,
    /// The player accepted; the clause runs.
    Accepted,
}

/// A choice waiting for a player's answer.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct PendingChoice {
    /// What is being decided.
    pub request: ChoiceRequest,
    /// Who decides; the effect controller unless the choice says otherwise.
    pub chooser: crate::state::PlayerId,
}

/// The decision context a client renders above its choice panel: what is
/// being decided, who decides, and the source object the deciding effect
/// came from, when one exists. The bag is public (CR 7.1.2.1); this is its
/// decision counterpart.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct PendingDecision {
    /// What is being decided.
    pub request: ChoiceRequest,
    /// Who decides.
    pub chooser: crate::state::PlayerId,
    /// The object whose ability or effect asked for the decision, when the
    /// decision came from one.
    pub source: Option<crate::state::ObjectInstanceId>,
}

/// A payment the machine waits for before continuing its dependent clause.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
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
    /// The ability's usage receipt was already spent; it resolves with an
    /// explicit no-effect outcome distinct from not triggering.
    UsageExhausted,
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
        /// The chosen [`CostExpr::OneOf`] branch, when one was submitted.
        branch: Option<usize>,
    },
    /// A player decision; the parked work continues after the answer.
    Choice {
        /// What is being decided.
        request: ChoiceRequest,
        /// The submitted answer, when one has arrived.
        answer: Option<ChoiceAnswer>,
        /// The work that continues after the choice resolves.
        continuation: EffectCursor,
        /// Binds an optional clause's outcome, a selected mode index, or a
        /// card selection.
        bind_outcome: Option<BindingId>,
        /// What a resolved card selection does with the answered cards.
        action: Option<SelectionAction>,
        /// The player who must answer.
        chooser: crate::state::PlayerId,
    },
    /// The boundary where nested actions resolve before older bag triggers,
    /// and where the bag process starts.
    BagBarrier,
    /// One bag ability resolving: the chosen entry is taken from the bag,
    /// its lifecycle checks run, and its effect is scheduled before the
    /// finish step consumes the receipt and continues the bag process.
    BagResolution {
        /// The player whose ability resolves.
        player: crate::state::PlayerId,
        /// The bag entry the work came from.
        effect_id: crate::state::EffectInstanceId,
    },
    /// The post-resolution work of one bag ability: run the game-state
    /// check and continue the bag process. The usage receipt was consumed
    /// when the ability's work completed.
    BagFinish {
        /// The player whose ability resolved.
        player: crate::state::PlayerId,
    },
    /// An official game-state-check checkpoint; the fixpoint lands with the
    /// bag work (change task 3.1).
    GameStateCheck,
    /// A duration-expiry checkpoint, scheduled at root-effect completion
    /// ahead of the game-state check so expiry consequences are caught.
    DurationCheckpoint,
}
