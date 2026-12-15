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
use super::id::{ModifierId, ObjectInstanceId, PlayerId};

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
        }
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
