//! Seeded episode execution: driving the turn machine with agents to a
//! recorded result.

use std::collections::BTreeMap;

use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::game::GameResult;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnError;
use lorcana_core::turn::TurnMachine;

use crate::agent::{Agent, Knowledge};
use crate::enumerate::{apply, enumerate};

/// How long an episode may run before the arena gives up loudly. A Lorcana
/// game is tens of turns with a handful of decisions each; the budget
/// exists so a machine gap surfaces as an error, never a hang.
#[derive(Clone, Copy, Debug)]
pub struct EpisodeConfig {
    /// The maximum number of applied actions.
    pub step_budget: usize,
}

impl Default for EpisodeConfig {
    fn default() -> Self {
        Self { step_budget: 20_000 }
    }
}

/// Why an episode failed. Every variant is a loud abort: the arena never
/// guesses an action or silently drops a decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EpisodeError {
    /// Setup failed.
    Setup(TurnError),
    /// The engine accepted no action at a decision point.
    Stuck {
        /// The step at which the machine had no accepted action.
        step: usize,
    },
    /// The machine waits for a pending decision the arena cannot answer
    /// (no submission surface exists on the machine).
    UnsupportedChoice {
        /// The step at which the decision appeared.
        step: usize,
        /// The pending request the arena cannot answer.
        request: &'static str,
    },
    /// The agent returned an index outside the enumeration.
    AgentOutOfRange {
        /// The offending agent.
        agent: String,
        /// The step at which the choice was made.
        step: usize,
        /// The returned index.
        chosen: usize,
        /// The enumeration size.
        legal: usize,
    },
    /// The step budget was exhausted without a result.
    StepBudgetExceeded {
        /// The budget that was exceeded.
        budget: usize,
    },
    /// A view could not be built for the acting seat.
    View(lorcana_core::state::GameStateError),
    /// Applying the chosen action failed.
    Apply(TurnError),
}

impl std::fmt::Display for EpisodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Setup(error) => write!(f, "setup failed: {error}"),
            Self::Stuck { step } => write!(f, "no accepted action at step {step}"),
            Self::UnsupportedChoice { step, request } => {
                write!(f, "unsupported pending choice {request:?} at step {step}")
            }
            Self::AgentOutOfRange { agent, step, chosen, legal } => {
                write!(f, "agent {agent} chose index {chosen} of {legal} at step {step}")
            }
            Self::StepBudgetExceeded { budget } => write!(f, "step budget {budget} exceeded"),
            Self::View(error) => write!(f, "view failed: {error}"),
            Self::Apply(error) => write!(f, "apply failed: {error}"),
        }
    }
}

impl std::error::Error for EpisodeError {}

/// The recorded outcome of one episode.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EpisodeRecord {
    /// The seed the episode ran under.
    pub seed: u64,
    /// The final game result.
    pub result: GameResult,
    /// How many actions were applied.
    pub steps: usize,
}

/// The provenance a recorded episode carries beyond the seed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordingMeta {
    /// The format the game was played under.
    pub format: String,
    /// The legality snapshot hash the game was played under.
    pub legality_snapshot_sha256: String,
    /// The policy weights hash; `"none"` until trained agents exist.
    pub agent_weights_sha256: String,
}

impl Default for RecordingMeta {
    fn default() -> Self {
        Self {
            format: "unset".to_owned(),
            legality_snapshot_sha256: "unset".to_owned(),
            agent_weights_sha256: "none".to_owned(),
        }
    }
}

/// Runs one episode without recording it.
///
/// Walks exactly the decision points [`run_recorded`] does (same machine,
/// same agents, same result), but never builds the transcript: no
/// per-decision view or legal-action clones and no event-log copy. Use it
/// wherever only the result matters (fitness, rating).
///
/// # Errors
///
/// See [`run_recorded`].
pub fn run(
    seed: u64,
    players: &[Player],
    definitions: impl IntoIterator<Item = CardDefinition> + Clone,
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    agents: &mut [&mut dyn Agent],
    config: &EpisodeConfig,
) -> Result<EpisodeRecord, EpisodeError> {
    drive(seed, players, definitions, decks, agents, *config, None).map(|(record, _)| record)
}

/// Runs one episode: the agents drive a seeded game to its result, and
/// every decision point is recorded.
///
/// # Errors
///
/// Returns [`EpisodeError`] when setup fails, the machine offers no
/// accepted action, the agent returns an out-of-range index, or the step
/// budget is exhausted.
pub fn run_recorded(
    seed: u64,
    players: &[Player],
    definitions: impl IntoIterator<Item = CardDefinition> + Clone,
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    agents: &mut [&mut dyn Agent],
    config: &EpisodeConfig,
    meta: &RecordingMeta,
) -> Result<(EpisodeRecord, crate::telemetry::GameTranscript), EpisodeError> {
    let mut decisions = Vec::new();
    let (record, machine) =
        drive(seed, players, definitions, decks, agents, *config, Some(&mut decisions))?;
    let header = crate::telemetry::ShardHeader {
        schema_version: crate::telemetry::SHARD_SCHEMA_VERSION,
        engine_version: lorcana_core::ENGINE_VERSION.to_owned(),
        format: meta.format.clone(),
        legality_snapshot_sha256: meta.legality_snapshot_sha256.clone(),
        agent_weights_sha256: meta.agent_weights_sha256.clone(),
        seed,
        decks: decks.clone(),
        agents: agents.iter().map(|agent| agent.name().to_owned()).collect(),
    };
    let footer = crate::telemetry::GameFooter {
        result: record.result,
        steps: record.steps,
        events: machine.state().events.clone(),
    };
    Ok((record, crate::telemetry::GameTranscript { header, decisions, footer }))
}

/// The shared episode loop. With a recorder it pushes one decision record
/// per applied action; without one it records nothing. Returns the result
/// and the finished machine (the recorded path reads its event log).
fn drive(
    seed: u64,
    players: &[Player],
    definitions: impl IntoIterator<Item = CardDefinition> + Clone,
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    agents: &mut [&mut dyn Agent],
    config: EpisodeConfig,
    mut recorder: Option<&mut Vec<crate::telemetry::DecisionRecord>>,
) -> Result<(EpisodeRecord, TurnMachine), EpisodeError> {
    if agents.len() != players.len() {
        return Err(EpisodeError::Stuck { step: 0 });
    }
    let mut machine =
        TurnMachine::setup(seed, players, definitions, decks).map_err(EpisodeError::Setup)?;

    let knowledge = Knowledge::from_definitions(machine.state().definitions.values());
    let mut steps = 0usize;
    loop {
        if let Some(result) = machine.state().result {
            return Ok((EpisodeRecord { seed, result, steps }, machine));
        }
        if steps >= config.step_budget {
            return Err(EpisodeError::StepBudgetExceeded { budget: config.step_budget });
        }

        let actor = decision_actor(&machine, steps)?;
        let legal = enumerate(&machine);
        if legal.is_empty() {
            return Err(EpisodeError::Stuck { step: steps });
        }
        let view = machine.state().view_for(actor).map_err(EpisodeError::View)?;
        let own_deck: &[CardDefinitionId] = decks.get(&actor).map_or(&[], Vec::as_slice);
        let seat =
            machine.state().players.all().iter().position(|id| *id == actor).unwrap_or_default();
        let chosen = agents
            .get_mut(seat)
            .ok_or(EpisodeError::Stuck { step: steps })?
            .decide(&view, own_deck, &knowledge, &legal);
        if chosen >= legal.len() {
            return Err(EpisodeError::AgentOutOfRange {
                agent: agents.get(seat).map_or(String::new(), |agent| agent.name().to_owned()),
                step: steps,
                chosen,
                legal: legal.len(),
            });
        }
        if let Some(decisions) = recorder.as_deref_mut() {
            let agent_name = agents.get(seat).map_or("", |agent| agent.name());
            decisions.push(crate::telemetry::decision_record(
                machine.state().turn.number,
                actor,
                &view,
                &legal,
                chosen,
                agent_name,
            ));
        }
        apply(&mut machine, &legal[chosen]).map_err(EpisodeError::Apply)?;
        steps += 1;
    }
}

/// The seat the machine currently waits on: the next mulligan decider, the
/// pending choice's chooser, or the active player.
///
/// Shared by [`run_recorded`] and the training environment adapter so both
/// walk identical decision points by construction.
///
/// # Errors
///
/// Returns [`EpisodeError::UnsupportedChoice`] when the machine waits on a
/// pending decision the arena cannot answer.
pub fn decision_actor(machine: &TurnMachine, step: usize) -> Result<PlayerId, EpisodeError> {
    if let Some(player) = machine.awaiting_mulligan() {
        return Ok(player);
    }
    if let Some(pending) = machine.pending_choice() {
        if matches!(pending.request, lorcana_core::resolution::ChoiceRequest::Mulligan { .. }) {
            return Err(EpisodeError::UnsupportedChoice { step, request: "Mulligan" });
        }
        return Ok(pending.chooser);
    }
    Ok(machine.state().players.active())
}
