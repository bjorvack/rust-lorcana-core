//! The action model an agent chooses from: one enumeration covering turn
//! commands, mulligan decisions, and resolution answers.

use serde::{Deserialize, Serialize};

use lorcana_core::resolution::OptionalAnswer;
use lorcana_core::state::{CardInstanceId, EffectInstanceId, PlayerId};
use lorcana_core::turn::TurnCommand;

/// One action an agent may take at a decision point.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub enum LegalAction {
    /// The setup-stage mulligan decision: the cards to send to the deck
    /// bottom; an empty list keeps the hand (CR 2.2.2.1).
    Mulligan {
        /// The player deciding.
        player: PlayerId,
        /// The cards to mulligan.
        cards: Vec<CardInstanceId>,
    },
    /// A turn command (ink, play, quest, challenge, ability, end turn).
    Command(TurnCommand),
    /// An answer to the pending resolution decision.
    Choice(Answer),
}

/// One answer to a pending resolution decision, mirroring the machine's
/// submission surface.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub enum Answer {
    /// Accept or decline an optional clause.
    Optional(OptionalAnswer),
    /// Select one mode by index.
    Mode(usize),
    /// Select modes within the quantity, by index.
    Modes(Vec<usize>),
    /// Select cards from the offered candidates.
    Cards(Vec<CardInstanceId>),
    /// Select players from the offered candidates.
    Players(Vec<PlayerId>),
    /// Name a card.
    Name(String),
    /// Select one cost branch by index.
    CostBranch(usize),
    /// Resolve one of the chooser's own pending bag abilities.
    BagAbility(EffectInstanceId),
    /// Submit an ordering, listed from the bottom of the group to the top.
    Ordering(Vec<CardInstanceId>),
    /// Apply the chosen replacement to the proposed node.
    Replacement(EffectInstanceId),
}
