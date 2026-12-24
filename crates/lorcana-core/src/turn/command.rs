//! Player-facing command vocabulary, outcomes, and rejections for the turn
//! machine.
//!
//! A rejected command changes nothing: validation completes before the
//! machine commits any part of an action (CR 1.7.6, CR 4.1.4).

use serde::{Deserialize, Serialize};

use crate::expression::ability::AbilityId;
use crate::resolution::{PendingChoice, PendingPayment};
use crate::state::{CardInstanceId, GameResult, ObjectInstanceId, PlayerId};

/// A player command to the turn machine.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub enum TurnCommand {
    /// Offer the player's mulligan: the selected cards go to the bottom of
    /// the deck unrevealed and the player redraws to seven (CR 2.2.2.1).
    Mulligan {
        /// The player making the decision.
        player: PlayerId,
        /// The hand cards to send back, in submission order.
        cards: Vec<CardInstanceId>,
    },
    /// Put a card from the hand into the inkwell (CR 4.2).
    Ink {
        /// The hand card to ink.
        card: CardInstanceId,
    },
    /// Play a card (CR 4.3). `option` selects a declared play option by
    /// index; `None` uses the deterministic default. A Shift play carries
    /// its target. A Bodyguard character may choose to enter play exerted.
    PlayCard {
        /// The card to play.
        card: CardInstanceId,
        /// The declared play option, when the player chose one.
        option: Option<usize>,
        /// The shift target for a Shift play.
        shift_target: Option<ObjectInstanceId>,
        /// Whether a Bodyguard character uses its optional exerted entry.
        enter_exerted: bool,
    },
    /// Use an activated ability (CR 4.4).
    ActivateAbility {
        /// The in-play object carrying the ability.
        object: ObjectInstanceId,
        /// The ability to activate.
        ability: AbilityId,
    },
    /// Quest with a character (CR 4.5).
    Quest {
        /// The questing character.
        object: ObjectInstanceId,
    },
    /// Challenge with a character (CR 4.6).
    Challenge {
        /// The challenging character.
        challenger: ObjectInstanceId,
        /// The character being challenged.
        defender: ObjectInstanceId,
    },
    /// Declare the end of the turn (CR 3.3.2). Only the active player may
    /// declare it.
    EndTurn {
        /// The player declaring the end of the turn.
        player: PlayerId,
    },
    /// Move a character to a location (CR 4.7). Choosing the character's
    /// current location does nothing; otherwise the location's move cost is
    /// paid and the character moves.
    MoveCharacterToLocation {
        /// The character to move.
        character: ObjectInstanceId,
        /// The location to move to.
        location: ObjectInstanceId,
    },
}

/// What the machine is waiting for after processing a command or answer.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub enum TurnOutcome {
    /// The machine is idle in the Main Phase; the active player may act.
    AwaitingAction,
    /// The setup stage waits for `player`'s mulligan decision.
    AwaitingMulligan {
        /// The player whose mulligan decision is next.
        player: PlayerId,
    },
    /// A resolution decision is pending; submit the matching answer.
    AwaitingChoice(PendingChoice),
    /// A payment branch decision is pending.
    AwaitingPayment(PendingPayment),
    /// The game has ended; no further commands are accepted (CR 2.3.3).
    GameEnded {
        /// The recorded end of the game.
        result: GameResult,
    },
}

/// An action whose runtime is not implemented in this milestone.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnsupportedAction {
    /// Playing a card kind with no implemented play process.
    CardPlay {
        /// The stable name of the unsupported kind.
        kind: &'static str,
    },
}

impl UnsupportedAction {
    /// The stable diagnostic string for this unsupported action.
    #[must_use]
    pub fn diagnostic(self) -> &'static str {
        match self {
            Self::CardPlay { .. } => "playing this card kind is not implemented",
        }
    }
}

/// Why a command was rejected. A rejected command leaves game state, event
/// history, payment resources, and pending triggers unchanged (CR 1.7.6).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionRejection {
    /// The rejection reason.
    pub kind: RejectionKind,
}

impl ActionRejection {
    pub(crate) fn new(kind: RejectionKind) -> Self {
        Self { kind }
    }
}

impl std::fmt::Display for ActionRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.kind {
            RejectionKind::Unsupported { action } => {
                write!(f, "unsupported action: {}", action.diagnostic())
            }
            RejectionKind::NotMainPhase => f.write_str("actions are legal only in the Main Phase"),
            RejectionKind::NotActivePlayer { player } => {
                write!(f, "player {player} is not the active player")
            }
            RejectionKind::TurnStructurePending => {
                f.write_str("turn-structure processing is not complete")
            }
            RejectionKind::ResolutionPending => {
                f.write_str("a pending decision must be answered first")
            }
            RejectionKind::BagNotEmpty => {
                f.write_str("the bag must be empty before the turn can end")
            }
            RejectionKind::AlreadyInkedThisTurn => {
                f.write_str("the turn's ink action was already used")
            }
            RejectionKind::NotInkable => f.write_str("the card is not inkable"),
            RejectionKind::ExertedEntryRequiresBodyguard { card } => {
                write!(f, "card {card} cannot enter play exerted without Bodyguard")
            }
            RejectionKind::CardNotInHand { card } => write!(f, "card {card} is not in the hand"),
            RejectionKind::UnknownCard { card } => write!(f, "unknown card instance {card}"),
            RejectionKind::InvalidObject { object, reason } => {
                write!(f, "object {object} is not legal for this action: {reason}")
            }
            RejectionKind::IllegalTarget { reason } => write!(f, "illegal target: {reason}"),
            RejectionKind::PlayPrevented => {
                f.write_str("a prevention effect keeps this card from being played")
            }
            RejectionKind::UnpayableCost { reason } => write!(f, "cost cannot be paid: {reason}"),
            RejectionKind::CharacterNotAvailable { reason } => {
                write!(f, "character cannot act: {reason}")
            }
            RejectionKind::AbilityUnknown { ability } => {
                write!(f, "unknown activated ability {ability:?}")
            }
            RejectionKind::AbilityAlreadyUsed => {
                f.write_str("the ability has already been used this turn")
            }
            RejectionKind::MulliganUnavailable { player } => {
                write!(f, "player {player} has no mulligan decision pending")
            }
            RejectionKind::IllegalMulligan => {
                f.write_str("the mulligan answer contains cards not in the hand")
            }
            RejectionKind::AnswerMismatch { reason } => {
                write!(f, "the answer does not match the pending request: {reason}")
            }
            RejectionKind::NoPendingAnswer => f.write_str("no answer is pending"),
            RejectionKind::RecklessChallengeRequired { object } => {
                write!(
                    f,
                    "object {object} is ready with Reckless and a legal challenge target exists"
                )
            }
            RejectionKind::GameEnded { result } => {
                write!(f, "the game has ended: {result:?}")
            }
        }
    }
}

impl std::error::Error for ActionRejection {}

/// The specific reason a command was rejected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RejectionKind {
    /// The action's runtime is not implemented; the diagnostic is stable.
    Unsupported {
        /// Which action is unsupported.
        action: UnsupportedAction,
    },
    /// Actions are legal only during the Main Phase (CR 3.3.1).
    NotMainPhase,
    /// Only the active player may act (CR 4.1.2).
    NotActivePlayer {
        /// The player who tried to act.
        player: PlayerId,
    },
    /// Turn-structure work (setup, start of turn, end of turn) is in
    /// progress; commands wait until it completes.
    TurnStructurePending,
    /// A pending resolution decision must be answered first.
    ResolutionPending,
    /// The bag still holds pending abilities (CR 3.3.2.1).
    BagNotEmpty,
    /// The game has ended; no commands are accepted afterwards
    /// (CR 2.3.3).
    GameEnded {
        /// The recorded end of the game.
        result: GameResult,
    },
    /// The once-per-turn ink action was already used (CR 4.2.3).
    AlreadyInkedThisTurn,
    /// The card has no inkwell symbol (CR 4.2.1.1).
    NotInkable,
    /// Only a character with Bodyguard may choose to enter play exerted
    /// (CR 8.3.2).
    ExertedEntryRequiresBodyguard {
        /// The card that cannot use the exerted entry.
        card: CardInstanceId,
    },
    /// The card is not in the acting player's hand.
    CardNotInHand {
        /// The card that was expected in hand.
        card: CardInstanceId,
    },
    /// The card instance does not exist.
    UnknownCard {
        /// The unknown instance.
        card: CardInstanceId,
    },
    /// The referenced object is not legal for this action.
    InvalidObject {
        /// The object that was rejected.
        object: ObjectInstanceId,
        /// Why it was rejected.
        reason: &'static str,
    },
    /// The action's target does not satisfy its requirements.
    IllegalTarget {
        /// Why the target is illegal.
        reason: &'static str,
    },
    /// A prevention effect keeps this card from being played (CR 1.2.2);
    /// the denial supersedes any permission and nothing was paid.
    PlayPrevented,
    /// The cost cannot be paid; nothing was applied (CR 4.1.4).
    UnpayableCost {
        /// Why the cost cannot be paid.
        reason: &'static str,
    },
    /// The character cannot take this action yet (CR 1.7.5).
    CharacterNotAvailable {
        /// Why the character cannot act.
        reason: &'static str,
    },
    /// No activated ability with this ID exists on the object.
    AbilityUnknown {
        /// The unknown ability.
        ability: AbilityId,
    },
    /// A once-per-turn ability was already used this turn.
    AbilityAlreadyUsed,
    /// The player has no mulligan decision pending.
    MulliganUnavailable {
        /// The player who tried to mulligan.
        player: PlayerId,
    },
    /// The mulligan answer names cards outside the player's hand.
    IllegalMulligan,
    /// The submitted answer does not match the pending request.
    AnswerMismatch {
        /// Why the answer does not match.
        reason: &'static str,
    },
    /// No answer is pending at all.
    NoPendingAnswer,
    /// A ready Reckless character with a legal challenge target blocks the
    /// end of the turn (CR 8.7.3).
    RecklessChallengeRequired {
        /// The Reckless character that must challenge first.
        object: ObjectInstanceId,
    },
}

#[cfg(test)]
mod tests {
    use super::UnsupportedAction;

    #[test]
    fn the_card_play_diagnostic_is_stable() {
        assert_eq!(
            UnsupportedAction::CardPlay { kind: "battlefield" }.diagnostic(),
            "playing this card kind is not implemented",
        );
    }
}
