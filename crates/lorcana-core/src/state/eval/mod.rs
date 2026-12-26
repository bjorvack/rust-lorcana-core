//! Expression and modifier evaluation over [`GameState`](crate::state::GameState).
//!
//! The evaluation cluster lives in its own module so `game.rs` stays focused
//! on state ownership and mutation. Inherent `impl` blocks for the same type
//! may span modules within a crate; nothing here is a separate public type.

mod characteristics;
mod liveness;
mod query;

use super::context::ResolutionContext;
use super::game::GameStateError;
use super::id::{EventId, ModifierId, ObjectInstanceId, PlayerId};
use crate::expression::values::EventKind;

/// The challenge whose damage step proposed the event (CR 4.6.6). Only
/// the challenge-damage seam fills this in: effect-initiated damage
/// proposals carry none, so a challenge-gated condition never rewrites
/// effect damage that merely happens during a challenge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProposedEventChallenge {
    /// The challenging character.
    pub challenger: ObjectInstanceId,
    /// The challenged character.
    pub defender: ObjectInstanceId,
}

/// The facts of the event node a replacement is about to rewrite, derived
/// from the clause itself at the proposal checkpoint (CR 6.5). Only
/// damage-shaped clauses carry facts today; other clauses propose no facts
/// and proposed-event expressions do not apply to them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposedEventFacts {
    /// The kind of event the clause would record.
    pub kind: EventKind,
    /// The objects the event would affect, in clause order.
    pub victims: Vec<ObjectInstanceId>,
    /// The amount the clause would apply, when it is a determined number.
    /// Up-to amounts are chosen interactively and propose none.
    pub amount: Option<i64>,
    /// The challenge whose damage step proposed the event, when the
    /// proposal comes from the challenge-damage seam (CR 4.6.6).
    pub challenge: Option<ProposedEventChallenge>,
}

/// The scope a value or condition is evaluated in: the referenced objects,
/// the controller, the modifiers excluded from the calculation, and the
/// resolver's typed context.
///
/// Modifiers evaluate state-only; the resolver threads a
/// [`ResolutionContext`] so bindings and actual outcomes can be read.
pub struct EvalScope<'a> {
    /// The object that produced the expression, if any.
    pub source: Option<ObjectInstanceId>,
    /// The object the expression is evaluated for, if any.
    pub target: Option<ObjectInstanceId>,
    /// The controller of the resolving effect.
    pub controller: PlayerId,
    /// Modifiers excluded from characteristic calculations to break
    /// evaluation cycles.
    pub excluded: &'a [ModifierId],
    /// Characteristic-evaluation re-entry depth. Static abilities and
    /// modifier amounts can read other characteristics, which re-enters the
    /// calculation; the depth caps transitive evaluation so a cyclic
    /// dependency fails loudly instead of overflowing the stack.
    pub depth: usize,
    /// The resolution context carrying bindings and outcomes, when the
    /// evaluation happens inside effect resolution.
    pub resolution: Option<&'a ResolutionContext>,
    /// The player a per-player clause is currently resolving for, when the
    /// evaluation runs inside per-player iteration.
    pub iterated: Option<PlayerId>,
    /// The event node a replacement is about to rewrite, when the
    /// evaluation runs in the replacement pipeline or a rewrite clause.
    pub proposed_event: Option<&'a ProposedEventFacts>,
    /// The event whose resolution created the work being evaluated, when
    /// the evaluation runs inside the resolution machine. Expressions that
    /// read the triggering event (such as a copied damage amount) resolve
    /// through it.
    pub triggering_event: Option<EventId>,
}

impl<'a> EvalScope<'a> {
    /// A scope without a resolution context, for state-driven evaluation.
    pub(crate) fn state_only(
        source: Option<ObjectInstanceId>,
        target: Option<ObjectInstanceId>,
        controller: PlayerId,
    ) -> Self {
        Self {
            source,
            target,
            controller,
            excluded: &[],
            depth: 0,
            resolution: None,
            iterated: None,
            proposed_event: None,
            triggering_event: None,
        }
    }

    /// The same scope reading the triggering event's record, for
    /// expressions that mirror what the event did.
    pub(crate) fn with_triggering_event(mut self, event: Option<EventId>) -> Self {
        self.triggering_event = event;
        self
    }

    /// The same scope resolving player references for the iterated player.
    pub(crate) fn with_iterated(mut self, iterated: Option<PlayerId>) -> Self {
        self.iterated = iterated;
        self
    }

    /// The same scope with a resolution context attached.
    pub(crate) fn with_resolution(mut self, resolution: &'a ResolutionContext) -> Self {
        self.resolution = Some(resolution);
        self
    }

    /// The same scope excluding additional modifiers.
    pub(crate) fn with_excluded(mut self, excluded: &'a [ModifierId]) -> Self {
        self.excluded = excluded;
        self
    }

    /// The same scope at a deeper characteristic-evaluation depth.
    pub(crate) fn with_depth(mut self, depth: usize) -> Self {
        self.depth = depth;
        self
    }

    /// The same scope with the facts of the proposed event attached.
    pub(crate) fn with_proposed_event(
        mut self,
        proposed_event: Option<&'a ProposedEventFacts>,
    ) -> Self {
        self.proposed_event = proposed_event;
        self
    }

    /// The scope's resolution context, or an evaluation error when none was
    /// threaded.
    fn resolution_ctx(&self) -> Result<&'a ResolutionContext, GameStateError> {
        self.resolution.ok_or(GameStateError::UnsupportedValue(
            "expression requires a resolution context; only effect resolution provides one",
        ))
    }
}

#[cfg(test)]
mod tests;
