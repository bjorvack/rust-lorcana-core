//! Typed failures of the resolution machine.

use std::fmt;

use crate::expression::values::BindingId;

use super::step::ChoiceRequest;

/// Something went wrong while resolving scheduled work.
///
/// Unsupported capabilities and broken limits fail loudly; legitimate
/// empty results (no legal target, unpayable cost, declined option) are
/// recorded outcomes, not errors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResolutionError {
    /// A state operation failed.
    State(crate::state::GameStateError),
    /// The configured effect uses a capability the machine does not
    /// implement yet. Never treated as a no-op.
    Unsupported(&'static str),
    /// The machine consumed more steps than the configured limit; this
    /// indicates a resolution loop, such as a self-retriggering effect.
    StepLimitExceeded {
        /// The configured step limit.
        limit: usize,
    },
    /// The effect cursor grew deeper than the configured frame limit.
    FrameDepthExceeded {
        /// The configured frame depth limit.
        limit: usize,
    },
    /// The effect refers to a binding that was never bound.
    UnknownBinding(BindingId),
    /// A submitted answer does not answer the pending choice.
    ChoiceMismatch {
        /// The choice that was pending.
        pending: Box<ChoiceRequest>,
    },
    /// A submitted choice value is not among the pending options.
    IllegalChoice {
        /// Why the submission is not a legal option.
        reason: &'static str,
    },
    /// An answer was submitted while no choice was pending.
    NoPendingChoice,
    /// A payment was requested for a cost the player cannot pay.
    UnpayableCost {
        /// Why the payment cannot be made.
        reason: &'static str,
    },
    /// A candidate for an effect-initiated play violates the play's typed
    /// restrictions; the play is refused before any payment or zone change.
    PlayRestrictionViolation {
        /// The refused candidate.
        card: crate::state::CardInstanceId,
        /// Which restriction the candidate violated.
        reason: &'static str,
    },
}

impl fmt::Display for ResolutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(error) => error.fmt(f),
            Self::Unsupported(reason) => write!(f, "unsupported resolution behavior: {reason}"),
            Self::StepLimitExceeded { limit } => {
                write!(f, "resolution exceeded the step limit of {limit}")
            }
            Self::FrameDepthExceeded { limit } => {
                write!(f, "resolution exceeded the frame depth limit of {limit}")
            }
            Self::UnknownBinding(name) => write!(f, "unknown binding {name}"),
            Self::ChoiceMismatch { pending } => {
                write!(f, "submitted answer does not match the pending choice {pending:?}")
            }
            Self::IllegalChoice { reason } => write!(f, "illegal choice: {reason}"),
            Self::NoPendingChoice => f.write_str("no choice is pending"),
            Self::UnpayableCost { reason } => write!(f, "cost cannot be paid: {reason}"),
            Self::PlayRestrictionViolation { card, reason } => {
                write!(f, "card {card} cannot be played by this effect: {reason}")
            }
        }
    }
}

impl std::error::Error for ResolutionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::State(error) => Some(error),
            _ => None,
        }
    }
}

impl From<crate::state::GameStateError> for ResolutionError {
    fn from(error: crate::state::GameStateError) -> Self {
        Self::State(error)
    }
}

impl From<crate::state::ZoneError> for ResolutionError {
    fn from(error: crate::state::ZoneError) -> Self {
        Self::State(crate::state::GameStateError::Zone(error))
    }
}

impl From<crate::state::PlayerOrderError> for ResolutionError {
    fn from(error: crate::state::PlayerOrderError) -> Self {
        Self::State(crate::state::GameStateError::Player(error))
    }
}
