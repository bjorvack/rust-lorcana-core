//! Player resources: lore and ink drop counters.

use crate::state::id::PlayerId;

use super::{GameState, GameStateError};

impl GameState {
    /// The number of ink drop counters in `player`'s inkwell.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub fn ink_drop_counter_count(&self, player: PlayerId) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        Ok(self.resources.ink_drop_counters.get(&player).copied().unwrap_or(0))
    }

    /// The player's current lore total.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub fn lore_of(&self, player: PlayerId) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        Ok(self.resources.lore.get(&player).copied().unwrap_or(0))
    }

    /// Adds lore to `player`, capped at `u32::MAX`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub fn gain_lore(&mut self, player: PlayerId, amount: u32) -> Result<(), GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        let current = self.resources.lore.get(&player).copied().unwrap_or(0);
        self.resources.lore.insert(player, current.saturating_add(amount));
        Ok(())
    }

    /// In-place version of lore loss used inside payment transactions;
    /// returns the amount actually lost, floored at zero. Callers must
    /// guarantee atomicity.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game.
    pub(crate) fn remove_lore_in_place(
        &mut self,
        player: PlayerId,
        amount: u32,
    ) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        let current = self.resources.lore.get(&player).copied().unwrap_or(0);
        let lost = current.min(amount);
        self.resources.lore.insert(player, current - lost);
        Ok(lost)
    }

    /// The ink `player` can currently pay with: ready ink cards plus
    /// removable ink drop counters (CR 4.3.2.4).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game, or [`GameStateError::IntegerOverflow`] when the combined count
    /// does not fit in `u32`.
    pub fn available_ink(&self, player: PlayerId) -> Result<u32, GameStateError> {
        let ready = u32::try_from(self.ready_ink_cards(player)?.count())
            .map_err(|_| GameStateError::IntegerOverflow)?;
        let counters = self.ink_drop_counter_count(player)?;
        ready.checked_add(counters).ok_or(GameStateError::IntegerOverflow)
    }

    /// Adds `count` ink drop counters to `player`'s inkwell.
    ///
    /// Ink drop counters are a payment resource distinct from ink cards
    /// (CR 1.13.1.2).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game, or [`GameStateError::IntegerOverflow`] when the total would not
    /// fit in `u32`. A failed call leaves the state unchanged.
    pub fn add_ink_drop_counters(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.add_ink_drop_counters_in_place(player, count)?;
        *self = candidate;
        Ok(())
    }

    fn add_ink_drop_counters_in_place(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let current = self.ink_drop_counter_count(player)?;
        let total = current.checked_add(count).ok_or(GameStateError::IntegerOverflow)?;
        self.resources.ink_drop_counters.insert(player, total);
        Ok(())
    }

    /// Removes `count` ink drop counters from `player`'s inkwell as a payment.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// game, or [`GameStateError::InsufficientInkDropCounters`] when `player`
    /// holds fewer than `count` counters. A failed call leaves the state
    /// unchanged.
    pub fn remove_ink_drop_counters(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let mut candidate = self.clone();
        candidate.remove_ink_drop_counters_in_place(player, count)?;
        *self = candidate;
        Ok(())
    }

    /// In-place version of [`GameState::remove_ink_drop_counters`] used inside
    /// payment transactions; callers must guarantee atomicity.
    pub(crate) fn remove_ink_drop_counters_in_place(
        &mut self,
        player: PlayerId,
        count: u32,
    ) -> Result<(), GameStateError> {
        let current = self.ink_drop_counter_count(player)?;
        if current < count {
            return Err(GameStateError::InsufficientInkDropCounters {
                available: current,
                requested: count,
            });
        }
        self.resources.ink_drop_counters.insert(player, current - count);
        Ok(())
    }
}
