//! Ordered players and turn order.
//!
//! The engine starts with two players but the model must not bake that in.
//! [`PlayerOrder`] stores an ordered list and an active-player cursor.

use serde::{Deserialize, Serialize};

use std::collections::BTreeSet;
use std::fmt;

use super::id::PlayerId;

/// A player in the game.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Player {
    id: PlayerId,
    lore: u32,
}

impl Player {
    /// Creates a player with zero lore.
    #[must_use]
    pub const fn new(id: PlayerId) -> Self {
        Self { id, lore: 0 }
    }

    /// The player's stable identifier.
    #[must_use]
    pub const fn id(&self) -> PlayerId {
        self.id
    }

    /// The player's current lore total.
    #[must_use]
    pub const fn lore(&self) -> u32 {
        self.lore
    }

    /// Adds lore, capping at `u32::MAX`.
    pub fn add_lore(&mut self, amount: u32) {
        self.lore = self.lore.saturating_add(amount);
    }

    /// Removes lore, floored at zero.
    pub fn remove_lore(&mut self, amount: u32) {
        self.lore = self.lore.saturating_sub(amount);
    }
}

/// An error describing an invalid player order.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerOrderError {
    /// At least one player is required for a game.
    Empty,
    /// The referenced player is not part of this order.
    UnknownPlayer,
    /// The same player appears more than once in the order.
    DuplicatePlayer,
}

impl fmt::Display for PlayerOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("player order requires at least one player"),
            Self::UnknownPlayer => f.write_str("player is not in the turn order"),
            Self::DuplicatePlayer => f.write_str("player appears more than once in the turn order"),
        }
    }
}

impl std::error::Error for PlayerOrderError {}

/// Ordered list of players with an active-player cursor.
#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
pub struct PlayerOrder {
    players: Vec<PlayerId>,
    active: usize,
}

impl PlayerOrder {
    /// Creates a player order from a non-empty list.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerOrderError::Empty`] when `players` is empty, or
    /// [`PlayerOrderError::DuplicatePlayer`] when a player appears twice.
    pub fn new(players: Vec<PlayerId>) -> Result<Self, PlayerOrderError> {
        if players.is_empty() {
            return Err(PlayerOrderError::Empty);
        }
        let unique: BTreeSet<PlayerId> = players.iter().copied().collect();
        if unique.len() != players.len() {
            return Err(PlayerOrderError::DuplicatePlayer);
        }
        Ok(Self { players, active: 0 })
    }

    /// The number of players.
    #[must_use]
    pub fn len(&self) -> usize {
        self.players.len()
    }

    /// Whether the player list is empty. Always false for a valid order.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    /// The currently active player.
    #[must_use]
    pub fn active(&self) -> PlayerId {
        // `active` is always in bounds because the constructor rejects empty
        // lists and `advance` wraps using modulo.
        self.players[self.active]
    }

    /// Advances the active player cursor in turn order.
    pub fn advance(&mut self) {
        self.active = (self.active + 1) % self.players.len();
    }

    /// All players in turn order.
    #[must_use]
    pub fn all(&self) -> &[PlayerId] {
        &self.players
    }

    /// Every player except `player`, in turn order.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerOrderError::UnknownPlayer`] when `player` is not in the
    /// order.
    pub fn opponents_of(&self, player: PlayerId) -> Result<Vec<PlayerId>, PlayerOrderError> {
        if !self.players.contains(&player) {
            return Err(PlayerOrderError::UnknownPlayer);
        }
        Ok(self.players.iter().copied().filter(|&p| p != player).collect())
    }

    /// Returns whether `maybe` is in the turn order.
    #[must_use]
    pub fn contains(&self, maybe: PlayerId) -> bool {
        self.players.contains(&maybe)
    }

    /// Returns the set of all players. Useful for deterministic iteration.
    #[must_use]
    pub fn as_set(&self) -> BTreeSet<PlayerId> {
        self.players.iter().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_player_rotates_through_order() {
        let a = PlayerId::new(1);
        let b = PlayerId::new(2);
        let c = PlayerId::new(3);

        let mut order = PlayerOrder::new(vec![a, b, c]).expect("valid order");
        assert_eq!(order.active(), a);
        order.advance();
        assert_eq!(order.active(), b);
        order.advance();
        assert_eq!(order.active(), c);
        order.advance();
        assert_eq!(order.active(), a);
    }

    #[test]
    fn opponents_do_not_assume_two_players() {
        let a = PlayerId::new(1);
        let b = PlayerId::new(2);
        let c = PlayerId::new(3);

        let order = PlayerOrder::new(vec![a, b, c]).expect("valid order");
        let opponents = order.opponents_of(a).expect("a is known");
        assert_eq!(opponents, vec![b, c]);
    }

    #[test]
    fn empty_order_is_rejected() {
        assert_eq!(PlayerOrder::new(vec![]).expect_err("empty"), PlayerOrderError::Empty);
    }

    #[test]
    fn duplicate_players_are_rejected() {
        let a = PlayerId::new(1);
        let b = PlayerId::new(2);
        assert_eq!(
            PlayerOrder::new(vec![a, b, a]).expect_err("duplicate"),
            PlayerOrderError::DuplicatePlayer
        );
    }

    #[test]
    fn unknown_player_returns_error() {
        let order = PlayerOrder::new(vec![PlayerId::new(1)]).expect("valid order");
        assert_eq!(
            order.opponents_of(PlayerId::new(99)).expect_err("unknown"),
            PlayerOrderError::UnknownPlayer
        );
    }
}
