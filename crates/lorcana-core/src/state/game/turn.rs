//! Turn progression: turn advance, phase entry, duration sequencing, and
//! per-turn usage tracking.

use crate::expression::values::EventKind;

use crate::state::events::EventCause;
use crate::state::id::{EventId, PlayerId};

use super::{GameState, GameStateError, TurnPhase};

impl GameState {
    /// Advances the active player and turn counter.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when event identifiers are exhausted, or
    /// when a modifier duration cannot be evaluated during expiry. A failed
    /// advance leaves the state unchanged.
    pub fn advance_turn(&mut self) -> Result<EventId, GameStateError> {
        let mut candidate = self.clone();
        let event_id = candidate.advance_turn_in_place()?;
        *self = candidate;
        Ok(event_id)
    }

    fn advance_turn_in_place(&mut self) -> Result<EventId, GameStateError> {
        let previous = self.players.active();
        self.players.advance();
        let new_active = self.players.active();
        self.turn.active_player = new_active;
        self.turn.number += 1;
        self.turn.phase = TurnPhase::StartOfTurn;
        self.challenged_this_turn.clear();
        self.expire_modifiers()?;
        self.expire_rule_modifiers()?;
        self.expire_permission_modifiers()?;
        self.expire_keyword_grants()?;
        self.expire_payment_modifiers()?;
        self.expire_generated_effects()?;
        self.expire_replacements()?;
        self.events.sequence = 0;
        self.record_event(
            EventKind::TurnAdvanced,
            None,
            EventCause::Rule,
            previous,
            Vec::new(),
            vec![previous, new_active],
            None,
            None,
            None,
            None,
            None,
        )
    }

    /// The player whose turn `turn_number` is, derived from turn order and
    /// the 1-based turn counter.
    ///
    /// # Panics
    ///
    /// Panics when `turn_number` is 0; turns are 1-based.
    #[must_use]
    pub fn turn_active_player(&self, turn_number: u32) -> PlayerId {
        assert!(turn_number > 0, "turn numbers are 1-based");
        let players = self.players.all();
        let offset = u64::from(turn_number - 1);
        let index =
            usize::try_from(offset % u64::try_from(players.len()).unwrap_or(u64::MAX)).unwrap_or(0);
        players[index]
    }

    /// The first turn after `after_turn` whose active player is `player`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownPlayer`] when `player` is not in the
    /// turn order.
    pub fn next_turn_of(&self, player: PlayerId, after_turn: u32) -> Result<u32, GameStateError> {
        if !self.players.contains(player) {
            return Err(GameStateError::UnknownPlayer(player));
        }
        let total =
            u32::try_from(self.players.len()).map_err(|_| GameStateError::IntegerOverflow)?;
        let mut candidate = after_turn.checked_add(1).ok_or(GameStateError::IntegerOverflow)?;
        for _ in 0..total {
            if self.turn_active_player(candidate) == player {
                return Ok(candidate);
            }
            candidate = candidate.checked_add(1).ok_or(GameStateError::IntegerOverflow)?;
        }
        Err(GameStateError::UnknownPlayer(player))
    }

    /// Resolves the player a turn-relative duration refers to.
    ///
    /// `You` is the duration's controller; `Opponent` is the first opponent
    /// in turn order. Player sets and iteration have no meaning for a
    /// single-turn deadline.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] for player references
    /// that cannot name exactly one player for a duration.
    pub(crate) fn resolve_duration_player(
        &self,
        player_ref: &crate::expression::values::PlayerRef,
        controller: PlayerId,
    ) -> Result<PlayerId, GameStateError> {
        use crate::expression::values::PlayerRef;
        match player_ref {
            PlayerRef::You => Ok(controller),
            PlayerRef::Opponent => {
                let opponents = self.players.opponents_of(controller)?;
                opponents
                    .first()
                    .copied()
                    .ok_or(GameStateError::UnsupportedValue("duration opponent has no player"))
            }
            PlayerRef::Any | PlayerRef::Iterated | PlayerRef::OwnerOf(_) => {
                Err(GameStateError::UnsupportedValue(
                    "player reference not supported in turn-relative durations",
                ))
            }
        }
    }

    /// Whether any event matching `query` was recorded strictly after the
    /// `(turn, sequence)` watermark.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the query cannot be evaluated.
    pub(crate) fn event_occurs_after(
        &self,
        query: &crate::expression::values::EventQuery,
        controller: PlayerId,
        watermark: (u32, u32),
    ) -> Result<bool, GameStateError> {
        // Exclusion references resolve through an evaluation scope, which
        // duration bookkeeping does not carry; a query that needs one here
        // fails loudly instead of silently counting excluded events.
        if matches!(
            query,
            crate::expression::values::EventQuery::CountEvents { except: Some(_), .. }
        ) {
            return Err(GameStateError::UnsupportedValue(
                "event query exclusions are not supported in duration positions",
            ));
        }
        for event in &self.events.log {
            if (event.turn_number, event.sequence) <= watermark {
                continue;
            }
            if self.event_satisfies(event, query, controller)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Enters the Main Phase from the Start-of-Turn Phase (CR 3.2 → 3.3).
    ///
    /// The turn machine drives this after the ready, set, and draw steps.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::InvalidMove`] when the current phase is not
    /// the Start-of-Turn Phase.
    pub fn begin_main_phase(&mut self) -> Result<(), GameStateError> {
        if self.turn.phase != TurnPhase::StartOfTurn {
            return Err(GameStateError::InvalidMove(
                "the Main Phase begins only from the Start-of-Turn Phase",
            ));
        }
        self.turn.phase = TurnPhase::Main;
        Ok(())
    }

    /// Enters the End-of-Turn Phase from the Main Phase (CR 3.3 → 3.4).
    ///
    /// The turn machine drives this when the active player ends their turn;
    /// `ThisTurn` modifiers stay active through the whole phase and are
    /// removed at the turn boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::InvalidMove`] when the current phase is not
    /// the Main Phase.
    pub fn begin_end_of_turn_phase(&mut self) -> Result<(), GameStateError> {
        if self.turn.phase != TurnPhase::Main {
            return Err(GameStateError::InvalidMove(
                "the End-of-Turn Phase begins only from the Main Phase",
            ));
        }
        self.turn.phase = TurnPhase::EndOfTurn;
        Ok(())
    }

    /// Marks a usage receipt as used, recording the current turn.
    ///
    /// Called by the resolver after a successful full resolution consumed
    /// the receipt; queueing does not consume usage receipts.
    pub fn mark_usage_used(&mut self, key: crate::state::context::UsageKey) {
        self.usage_receipts.insert(key, self.turn.number);
    }

    /// Whether a once-per-turn usage receipt is spent this turn.
    #[must_use]
    pub fn usage_used_this_turn(&self, key: crate::state::context::UsageKey) -> bool {
        self.usage_receipts.get(&key).is_some_and(|&turn| turn == self.turn.number)
    }

    /// The turn a usage receipt was last consumed, if it ever was.
    #[must_use]
    pub fn usage_turn(&self, key: crate::state::context::UsageKey) -> Option<u32> {
        self.usage_receipts.get(&key).copied()
    }
}
