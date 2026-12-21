//! The on-policy rollout buffer: transitions from live workers, terminal
//! reward redistribution per seat, and generalized advantage estimation.
//!
//! Design D5 (as amended): PPO consumes this hand-rolled buffer, drained
//! every iteration; telemetry shards stay archival. The buffer is
//! variable-shape — each transition carries its own enumeration — and
//! minibatching pads with validity masks so no transition is dropped.

use std::collections::BTreeMap;

use lorcana_arena::DecisionRecord;
use lorcana_core::state::game::GameEndReason;
use lorcana_core::state::id::PlayerId;

/// One transition from a live worker.
#[derive(Clone, Debug)]
pub struct TransitionRecord {
    /// The recorded decision point (view, enumeration, chosen index).
    pub decision: DecisionRecord,
    /// The behavior policy's log-probability of the chosen action.
    pub log_prob: f32,
    /// The behavior policy's value estimate.
    pub value: f32,
    /// The seat that acted; terminal rewards are judged from here.
    pub actor: PlayerId,
    /// The immediate reward (zero until the terminal redistribution).
    pub reward: f32,
    /// Whether this transition ended the episode for its seat.
    pub done: bool,
    /// The auxiliary targets, filled when the episode completes.
    pub aux: Option<AuxTarget>,
}

/// The auxiliary-head targets, supervised from the same trajectories
/// (design D6: shaping stays out of the reward).
#[derive(Clone, Copy, Debug)]
pub struct AuxTarget {
    /// The acting seat's final lore total.
    pub final_lore: f32,
    /// The game-end class: 0 lore-20, 1 deck-out, 2 not-ended.
    pub end_reason: f32,
}

/// The end-reason class of a game result.
#[must_use]
pub const fn end_reason_class(reason: GameEndReason) -> f32 {
    match reason {
        GameEndReason::LoreReached20 => 0.0,
        GameEndReason::DeckOut => 1.0,
    }
}

/// One on-policy iteration's transitions, in collection order.
#[derive(Clone, Debug, Default)]
pub struct RolloutBuffer {
    transitions: Vec<TransitionRecord>,
}

impl RolloutBuffer {
    /// An empty buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self { transitions: Vec::new() }
    }

    /// Appends one transition.
    pub fn push(&mut self, transition: TransitionRecord) {
        self.transitions.push(transition);
    }

    /// The buffered transitions in collection order.
    #[must_use]
    pub fn transitions(&self) -> &[TransitionRecord] {
        &self.transitions
    }

    /// How many transitions are buffered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.transitions.len()
    }

    /// Whether nothing is buffered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.transitions.is_empty()
    }

    /// Drains the buffer, returning the transitions.
    pub fn drain(&mut self) -> Vec<TransitionRecord> {
        std::mem::take(&mut self.transitions)
    }

    /// Redistributes terminal rewards per seat: every seat's last
    /// transition in the episode receives its own win/loss ±1 (exactly
    /// once per seat), all earlier transitions stay at zero, and the
    /// episode's final lore and end reason fill the auxiliary targets.
    ///
    /// `episode` spans the buffer range `[start, end)`; `final_lore` is
    /// read from the machine at episode end (the last recorded view may
    /// precede the final actions).
    pub fn finalize_episode(
        &mut self,
        start: usize,
        end: usize,
        result: lorcana_core::state::game::GameResult,
        final_lore: &BTreeMap<PlayerId, u32>,
    ) {
        let end_reason = end_reason_class(result.reason);
        let final_lore: BTreeMap<PlayerId, f32> = final_lore
            .iter()
            .map(|(player, lore)| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "lore totals are small bounded integers; f32 width loss is intended"
                )]
                let value = *lore as f32;
                (*player, value)
            })
            .collect();

        let mut last_of_seat: BTreeMap<PlayerId, usize> = BTreeMap::new();
        for (offset, transition) in self.transitions[start..end].iter().enumerate() {
            last_of_seat.insert(transition.actor, start + offset);
        }
        for (seat, index) in last_of_seat {
            let reward = if result.winner == seat { 1.0 } else { -1.0 };
            let transition = &mut self.transitions[index];
            transition.reward = reward;
            transition.done = true;
            transition.aux = Some(AuxTarget {
                final_lore: final_lore.get(&seat).copied().unwrap_or(0.0),
                end_reason,
            });
        }
    }

    /// Computes generalized advantage estimation over the buffer,
    /// returning `(advantage, return)` per transition. Episodes are
    /// delimited by `episode_bounds`; seats are threaded separately so
    /// one seat's horizon never crosses the other's decisions.
    ///
    /// `gamma` discounts and `lambda` trades bias against variance.
    #[must_use]
    pub fn compute_gae(
        &self,
        gamma: f32,
        lambda: f32,
        episode_bounds: &[(usize, usize)],
    ) -> Vec<(f32, f32)> {
        let mut advantages = vec![0.0f32; self.transitions.len()];
        for (start, end) in episode_bounds {
            let mut last_of_seat: BTreeMap<PlayerId, Vec<usize>> = BTreeMap::new();
            for (offset, transition) in self.transitions[*start..*end].iter().enumerate() {
                last_of_seat.entry(transition.actor).or_default().push(start + offset);
            }
            for indices in last_of_seat.values() {
                // Reverse pass: delta_t = r_t + gamma * V_{t+1} - V_t, with
                // V after the seat's last transition treated as zero
                // (episodes terminate; no bootstrapping across seats).
                let mut next_value = 0.0f32;
                let mut next_advantage = 0.0f32;
                for &index in indices.iter().rev() {
                    let transition = &self.transitions[index];
                    let value = transition.value;
                    let reward = transition.reward;
                    let delta = reward + gamma * next_value - value;
                    next_advantage = delta + gamma * lambda * next_advantage;
                    advantages[index] = next_advantage;
                    next_value = value;
                }
            }
        }
        advantages
            .iter()
            .zip(self.transitions.iter())
            .map(|(advantage, transition)| (*advantage, *advantage + transition.value))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorcana_arena::LegalAction;
    use lorcana_core::schema::CardDefinitionId;
    use lorcana_core::state::events::GameView;
    use lorcana_core::turn::TurnCommand;
    use std::collections::BTreeMap;

    fn view(lore_one: u32, lore_two: u32) -> GameView {
        let mut players =
            lorcana_core::state::PlayerOrder::new(vec![PlayerId::new(1), PlayerId::new(2)])
                .expect("players");
        let _ = &mut players;
        GameView {
            players,
            turn: lorcana_core::state::game::TurnState::new(PlayerId::new(1)),
            lore: BTreeMap::from([(PlayerId::new(1), lore_one), (PlayerId::new(2), lore_two)]),
            instances: BTreeMap::new(),
            objects: BTreeMap::new(),
            modifiers: Vec::new(),
        }
    }

    fn transition(actor: PlayerId, value: f32) -> TransitionRecord {
        TransitionRecord {
            decision: DecisionRecord {
                turn: 1,
                player: actor,
                view: view(0, 0),
                legal: vec![LegalAction::Command(TurnCommand::EndTurn { player: actor })],
                chosen: 0,
                agent: "policy".to_owned(),
            },
            log_prob: -0.7,
            value,
            actor,
            reward: 0.0,
            done: false,
            aux: None,
        }
    }

    #[test]
    fn terminal_rewards_land_once_per_seat() {
        let mut buffer = RolloutBuffer::new();
        buffer.push(transition(PlayerId::new(1), 0.1));
        buffer.push(transition(PlayerId::new(2), 0.2));
        buffer.push(transition(PlayerId::new(1), 0.3));
        let final_lore = BTreeMap::from([(PlayerId::new(1), 12), (PlayerId::new(2), 20)]);
        buffer.finalize_episode(
            0,
            3,
            lorcana_core::state::game::GameResult {
                winner: PlayerId::new(2),
                reason: GameEndReason::LoreReached20,
            },
            &final_lore,
        );
        let rewards: Vec<(PlayerId, f32)> = buffer
            .transitions()
            .iter()
            .map(|transition| (transition.actor, transition.reward))
            .collect();
        assert_eq!(
            rewards,
            vec![(PlayerId::new(1), 0.0), (PlayerId::new(2), 1.0), (PlayerId::new(1), -1.0)]
        );
        // Seat 1 lost: its last transition carries -1 and the aux targets.
        let last = &buffer.transitions()[2];
        assert_eq!(last.reward.to_bits(), (-1.0_f32).to_bits());
        let aux = last.aux.expect("aux filled");
        assert_eq!(aux.end_reason.to_bits(), 0.0_f32.to_bits());
        assert_eq!(aux.final_lore.to_bits(), 12.0_f32.to_bits());
    }

    #[test]
    fn gae_threads_seats_separately_and_bootstraps_zero_after_terminal() {
        let mut buffer = RolloutBuffer::new();
        buffer.push(transition(PlayerId::new(1), 1.0));
        buffer.push(transition(PlayerId::new(2), 2.0));
        buffer.push(transition(PlayerId::new(1), 3.0));
        let final_lore = BTreeMap::from([(PlayerId::new(1), 20), (PlayerId::new(2), 7)]);
        buffer.finalize_episode(
            0,
            3,
            lorcana_core::state::game::GameResult {
                winner: PlayerId::new(1),
                reason: GameEndReason::LoreReached20,
            },
            &final_lore,
        );
        let targets = buffer.compute_gae(0.9, 1.0, &[(0, 3)]);
        // Seat 1 threads [0, 2]: terminal advantage = reward - value =
        // 1 - 3 = -2; the earlier step sees it with gamma=1:
        // delta_0 = 0 + 0.9*3 - 1 = 1.7, advantage_0 = 1.7 - 2 = -0.1.
        let (a0, _) = targets[0];
        let (a2, _) = targets[2];
        assert!((a2 - (1.0 - 3.0)).abs() < 1.0e-5, "{a2}");
        assert!((a0 - (0.9 * 3.0 - 1.0 + 0.9 * (1.0 - 3.0))).abs() < 1.0e-5, "{a0}");
        // Seat 2's stream is independent; its only transition is terminal
        // with reward -1: advantage = -1 - 2.
        let (a1, _) = targets[1];
        assert!((a1 - (-1.0 - 2.0)).abs() < 1.0e-5, "{a1}");
    }

    #[test]
    fn a_seat_absent_from_the_buffer_leaves_the_surviving_seat_intact() {
        // Pool-opponent mode filters the non-learner seat out before the
        // buffer: the learner's terminal reward must still land exactly
        // once, and GAE must thread the surviving seat alone.
        let mut buffer = RolloutBuffer::new();
        buffer.push(transition(PlayerId::new(1), 0.5));
        buffer.push(transition(PlayerId::new(1), 1.0));
        let final_lore = BTreeMap::from([(PlayerId::new(1), 20), (PlayerId::new(2), 3)]);
        buffer.finalize_episode(
            0,
            2,
            lorcana_core::state::game::GameResult {
                winner: PlayerId::new(1),
                reason: GameEndReason::LoreReached20,
            },
            &final_lore,
        );
        let targets = buffer.compute_gae(0.9, 0.95, &[(0, 2)]);
        let last = &buffer.transitions()[1];
        assert_eq!(
            last.reward.to_bits(),
            1.0_f32.to_bits(),
            "the learner's terminal reward lands once"
        );
        assert!(last.done);
        assert_eq!(last.aux.expect("aux filled").final_lore.to_bits(), 20.0_f32.to_bits());
        // Last step: advantage = reward − value = 1 − 1 = 0; first step:
        // delta = 0 + 0.9·1 − 0.5 = 0.4 with no later advantage to carry.
        assert!((targets[1].0 - (1.0 - 1.0)).abs() < 1.0e-5, "{:?}", targets[1]);
        assert!((targets[0].0 - 0.4).abs() < 1.0e-5, "{:?}", targets[0]);
    }

    #[test]
    fn variable_enumerations_are_kept_per_transition() {
        let mut buffer = RolloutBuffer::new();
        let mut first = transition(PlayerId::new(1), 0.5);
        first.decision.legal = (0..3)
            .map(|_| LegalAction::Command(TurnCommand::EndTurn { player: PlayerId::new(1) }))
            .collect();
        let mut second = transition(PlayerId::new(2), 0.5);
        second.decision.legal = (0..11)
            .map(|_| LegalAction::Command(TurnCommand::EndTurn { player: PlayerId::new(2) }))
            .collect();
        buffer.push(first);
        buffer.push(second);
        assert_eq!(buffer.transitions()[0].decision.legal.len(), 3);
        assert_eq!(buffer.transitions()[1].decision.legal.len(), 11);
        let _ = CardDefinitionId::from_full_name;
    }
}
