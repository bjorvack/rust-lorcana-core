//! The burn-rl `Environment` adapter over the arena: one step applies one
//! enumerated action, the observation is the redacted decision surface,
//! the action mask is the enumeration, and the reward is the terminal
//! win/loss (design D5/D6).
//!
//! The concrete [`EpisodeEnvironment`] is the training seam: it keeps the
//! live machine, records telemetry decisions exactly like
//! [`lorcana_arena::run_recorded`], and reports fatal episode errors
//! through [`EpisodeEnvironment::take_error`] because the burn-rl trait's
//! `step` cannot carry a `Result`. The runner (the PPO worker) checks it
//! after every step and aborts loudly, never hanging.

use burn::rl::{Environment, StepResult};

use lorcana_arena::{
    apply, decision_actor, enumerate, DecisionRecord, EpisodeConfig, EpisodeError, LegalAction,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::events::GameView;
use lorcana_core::state::game::GameResult;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnMachine;
use std::collections::BTreeMap;

/// One decision point's redacted surface: the view the acting seat sees,
/// the legal-action enumeration, and the acting seat.
#[derive(Clone, Debug)]
pub struct EpisodeObservation {
    /// The redacted view for the acting seat.
    pub view: GameView,
    /// The legal-action enumeration; the action an environment step
    /// receives addresses this list by index. Empty once the episode has
    /// ended or failed.
    pub legal: Vec<LegalAction>,
    /// The seat whose decision this is; terminal rewards are judged from
    /// each transition's own actor.
    pub actor: PlayerId,
    /// The turn the decision happened on.
    pub turn: u32,
}

/// The burn-rl environment over one seeded arena episode.
///
/// `State` is the raw [`EpisodeObservation`]; the policy wrapper converts
/// it to encoded tensors. Actions are enumeration indices. Self-play uses
/// one environment for both seats: every transition records its acting
/// seat, and the terminal reward is judged per transition from that
/// seat's perspective (win +1, loss −1, exactly once per seat).
pub struct EpisodeEnvironment {
    machine: TurnMachine,
    decks: BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    config: EpisodeConfig,
    seed: u64,
    steps: usize,
    /// The latest decision surface; always valid between steps. An empty
    /// enumeration marks a finished or failed episode.
    current: EpisodeObservation,
    error: Option<EpisodeError>,
    decisions: Vec<DecisionRecord>,
    result: Option<GameResult>,
}

impl EpisodeEnvironment {
    /// The step budget the default configuration enforces; the trait
    /// constant mirrors [`EpisodeConfig`]'s default. A custom budget
    /// rides in the config.
    pub const MAX_STEPS: usize = 20_000;

    /// Sets up one episode: shuffles and deals both decks (CR 2.2.1) and
    /// resolves the first decision point.
    ///
    /// # Errors
    ///
    /// Returns [`EpisodeError::Setup`] when the machine rejects the setup,
    /// or the first [`EpisodeError`] when the first decision point cannot
    /// be built (a stuck machine, an unsupported choice, an exhausted
    /// budget).
    pub fn new(
        seed: u64,
        players: &[Player],
        definitions: impl IntoIterator<Item = CardDefinition> + Clone,
        decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
        config: &EpisodeConfig,
    ) -> Result<Self, EpisodeError> {
        let machine =
            TurnMachine::setup(seed, players, definitions, decks).map_err(EpisodeError::Setup)?;
        let mut environment = Self {
            machine,
            decks: decks.clone(),
            config: *config,
            seed,
            steps: 0,
            current: EpisodeObservation {
                view: GameView {
                    players: lorcana_core::state::PlayerOrder::new(
                        players.iter().map(Player::id).collect(),
                    )
                    .map_err(|_| EpisodeError::Stuck { step: 0 })?,
                    turn: lorcana_core::state::game::TurnState::new(
                        players.first().map_or(PlayerId::new(1), Player::id),
                    ),
                    lore: BTreeMap::new(),
                    instances: BTreeMap::new(),
                    objects: BTreeMap::new(),
                    modifiers: Vec::new(),
                },
                legal: Vec::new(),
                actor: PlayerId::new(1),
                turn: 0,
            },
            error: None,
            decisions: Vec::new(),
            result: None,
        };
        if environment.refresh()? {
            return Err(environment.error.take().unwrap_or(EpisodeError::Stuck { step: 0 }));
        }
        Ok(environment)
    }

    /// The seed the episode runs under.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// The final result, when the episode has ended.
    #[must_use]
    pub const fn result(&self) -> Option<GameResult> {
        self.result
    }

    /// How many actions have been applied.
    #[must_use]
    pub const fn steps(&self) -> usize {
        self.steps
    }

    /// Takes a fatal episode error, if one occurred; the caller must
    /// abort loudly. Returns `None` when the episode is healthy.
    pub fn take_error(&mut self) -> Option<EpisodeError> {
        self.error.take()
    }

    /// Takes the recorded decisions, for telemetry shards; the runner
    /// writes them once the episode completes (shards stay archival,
    /// design D5).
    pub fn take_decisions(&mut self) -> Vec<DecisionRecord> {
        std::mem::take(&mut self.decisions)
    }

    /// Steps one enumerated action with full error reporting.
    ///
    /// # Errors
    ///
    /// Returns [`EpisodeError`] when no decision is pending, the index is
    /// out of range, the machine rejects or fails the action, the next
    /// decision point cannot be built, or the step budget is exhausted.
    pub fn step_checked(
        &mut self,
        action: usize,
    ) -> Result<StepResult<EpisodeObservation>, EpisodeError> {
        if self.current.legal.is_empty() {
            return Err(EpisodeError::Stuck { step: self.steps });
        }
        if action >= self.current.legal.len() {
            return Err(EpisodeError::AgentOutOfRange {
                agent: "policy".to_owned(),
                step: self.steps,
                chosen: action,
                legal: self.current.legal.len(),
            });
        }
        self.decisions.push(DecisionRecord {
            turn: self.current.turn,
            player: self.current.actor,
            view: self.current.view.clone(),
            legal: self.current.legal.clone(),
            chosen: action,
            agent: "policy".to_owned(),
        });
        let chosen = self.current.legal[action].clone();
        apply(&mut self.machine, &chosen).map_err(EpisodeError::Apply)?;
        self.steps += 1;
        if self.refresh()? {
            return Err(self.error.take().unwrap_or(EpisodeError::Stuck { step: self.steps }));
        }
        Ok(self.step_result())
    }

    /// Rebuilds `current` after a state change: terminal, budget
    /// exhaustion, or the next decision point. Returns whether a fatal
    /// error was recorded.
    fn refresh(&mut self) -> Result<bool, EpisodeError> {
        if let Some(result) = self.machine.state().result {
            self.result = Some(result);
            let actor = self.decisions.last().map_or(PlayerId::new(1), |record| record.player);
            let view = self.machine.state().view_for(actor).map_err(EpisodeError::View)?;
            self.current = EpisodeObservation {
                view,
                legal: Vec::new(),
                actor,
                turn: self.machine.state().turn.number,
            };
            return Ok(false);
        }
        if self.steps >= self.config.step_budget {
            self.error = Some(EpisodeError::StepBudgetExceeded { budget: self.config.step_budget });
            return Ok(true);
        }
        let actor = match decision_actor(&self.machine, self.steps) {
            Ok(actor) => actor,
            Err(error) => {
                self.error = Some(error);
                return Ok(true);
            }
        };
        let legal = enumerate(&self.machine);
        if legal.is_empty() {
            self.error = Some(EpisodeError::Stuck { step: self.steps });
            return Ok(true);
        }
        let view = self.machine.state().view_for(actor).map_err(EpisodeError::View)?;
        self.current =
            EpisodeObservation { view, legal, actor, turn: self.machine.state().turn.number };
        Ok(false)
    }

    /// The step result for the observation built by the last refresh:
    /// terminal ±1 from the actor's perspective, zero otherwise.
    fn step_result(&self) -> StepResult<EpisodeObservation> {
        let done = self.current.legal.is_empty();
        let reward = match (done, self.result) {
            (true, Some(result)) => {
                if result.winner == self.current.actor {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => 0.0,
        };
        StepResult { next_state: self.current.clone(), reward, done, truncated: false }
    }
}

impl Environment for EpisodeEnvironment {
    type State = EpisodeObservation;
    type Action = usize;

    const MAX_STEPS: usize = EpisodeEnvironment::MAX_STEPS;

    fn state(&self) -> Self::State {
        // burn-rl's state() cannot fail; `current` always holds the
        // latest decision surface between steps.
        self.current.clone()
    }

    fn step(&mut self, action: Self::Action) -> StepResult<Self::State> {
        match self.step_checked(action) {
            Ok(step) => step,
            Err(error) => {
                // The trait cannot carry errors; the runner polls
                // take_error() and aborts loudly, naming the seed.
                self.error = Some(error);
                self.current.legal.clear();
                StepResult {
                    next_state: self.current.clone(),
                    reward: 0.0,
                    done: true,
                    truncated: true,
                }
            }
        }
    }

    fn reset(&mut self) {
        // Deterministic replay: the same seed rebuilds the same deal.
        // Setup failures surface through take_error on the next poll.
        let players: Vec<Player> =
            self.machine.state().players.all().iter().copied().map(Player::new).collect();
        let definitions: Vec<CardDefinition> =
            self.machine.state().definitions.values().cloned().collect();
        let outcome = TurnMachine::setup(self.seed, &players, definitions, &self.decks)
            .map_err(EpisodeError::Setup)
            .and_then(|machine| {
                self.machine = machine;
                self.steps = 0;
                self.decisions.clear();
                self.result = None;
                self.error = None;
                self.refresh()?;
                match self.error.take() {
                    Some(error) => Err(error),
                    None => Ok(()),
                }
            });
        if let Err(error) = outcome {
            self.error = Some(error);
            self.current.legal.clear();
        }
    }
}
