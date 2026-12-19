//! The series runner and the search-agent plug point (design D5).
//!
//! A *series game* drives one episode where each seat is either an
//! ordinary view-only [`Agent`] or a [`SearchAgent`]. The view-only
//! boundary is unchanged: those agents receive exactly what
//! [`crate::episode`] hands them. A search agent additionally receives
//! the machine itself at the decision point — it may clone and
//! re-simulate the game, which is impossible from a redacted view alone
//! — and is bound by redaction discipline: hidden identities may be
//! read only inside its own determinizations.
//!
//! The runner is deterministic per seed: agents are constructed by the
//! caller per game, and no shared state crosses games.

use std::collections::BTreeMap;

use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::game::GameStateError;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::{TurnError, TurnMachine};

use crate::action::LegalAction;
use crate::agent::{Agent, Knowledge};
use crate::enumerate::{apply, enumerate};
use crate::episode::{decision_actor, EpisodeConfig, EpisodeError, EpisodeRecord};

/// Why a search agent failed to decide. Every variant is a loud abort;
/// the runner never guesses an action for a search agent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SearchError {
    /// The search exceeded its budget without a decision. The budget is
    /// named (`"simulations"` or `"wall-clock"`) together with the
    /// decision point.
    BudgetExhausted {
        /// Which budget ran out.
        budget: &'static str,
        /// The decision point the search was working on.
        decision_index: usize,
    },
    /// A view could not be built inside the search.
    View(GameStateError),
    /// An enumerated action was rejected inside the search's own
    /// simulation — an engine-contract break, not a legality gap
    /// (enumeration is probe-verified).
    Apply(TurnError),
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BudgetExhausted { budget, decision_index } => {
                write!(f, "search budget '{budget}' exhausted at decision {decision_index}")
            }
            Self::View(error) => write!(f, "search view failed: {error}"),
            Self::Apply(error) => write!(f, "search simulation failed: {error}"),
        }
    }
}

impl std::error::Error for SearchError {}

/// Why a series game failed: an episode failure, a search failure, or
/// a configuration the series runner cannot execute.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SeriesError {
    /// The episode machinery failed the same way it would for
    /// view-only agents.
    Episode(EpisodeError),
    /// A search agent failed to decide.
    Search(SearchError),
    /// The series configuration is unusable: the detail names the
    /// violated constraint.
    Configuration {
        /// The violated constraint.
        detail: String,
    },
}

impl std::fmt::Display for SeriesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Episode(error) => write!(f, "{error}"),
            Self::Search(error) => write!(f, "{error}"),
            Self::Configuration { detail } => write!(f, "series configuration: {detail}"),
        }
    }
}

impl std::error::Error for SeriesError {}

impl From<EpisodeError> for SeriesError {
    fn from(error: EpisodeError) -> Self {
        Self::Episode(error)
    }
}

impl From<SearchError> for SeriesError {
    fn from(error: SearchError) -> Self {
        Self::Search(error)
    }
}

/// The context a search agent decides from (design D5).
///
/// The machine is the live machine at the decision point; the agent may
/// clone it and simulate forward. Hidden identities outside the agent's
/// own determinizations stay unread: the redacted view is available
/// through the machine (`state.view_for(seat)`), and that is the only
/// honest window on hidden zones until the agent samples them.
pub struct SearchContext<'a> {
    /// The machine at the decision point (clone to simulate).
    pub machine: &'a TurnMachine,
    /// The seat making the decision.
    pub seat: PlayerId,
    /// Both decklists, keyed by player. Decklists are public knowledge.
    pub decks: &'a BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    /// The public card knowledge surface.
    pub knowledge: &'a Knowledge,
    /// The root decision point's redacted enumeration; the returned
    /// index must fall inside it.
    pub legal: &'a [LegalAction],
    /// How many decisions this seat has already made in the game,
    /// counting from zero. Diagnostics and per-decision seeding.
    pub decision_index: usize,
}

/// An agent that decides with machine access at the decision point.
///
/// The view-only [`Agent`] trait is unchanged for ordinary agents; this
/// is the separate plug point eval and benchmark runners gain (design
/// D5).
pub trait SearchAgent: Send {
    /// The agent's stable name, recorded in reports.
    fn name(&self) -> &str;

    /// Chooses one of `context.legal` by index.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError`] when the agent cannot decide within its
    /// budget or its simulation breaks an engine contract.
    fn decide_search(&mut self, context: &SearchContext<'_>) -> Result<usize, SearchError>;
}

/// One seat's agent for a series game.
pub enum SeatAgent {
    /// An ordinary view-only agent.
    View(Box<dyn Agent>),
    /// A search agent with machine access.
    Search(Box<dyn SearchAgent>),
}

/// Runs one series game to its recorded result.
///
/// View seats decide exactly as [`crate::episode::run_recorded`]
/// decides; search seats receive the [`SearchContext`]. The returned
/// record carries the seed, result, and step count; transcripts are a
/// telemetry concern and are not recorded here.
///
/// # Errors
///
/// Returns [`SeriesError`] when the episode fails (same conditions as
/// [`crate::episode::run`]) or a search agent fails to decide.
pub fn run_series_game(
    seed: u64,
    players: &[Player],
    definitions: impl IntoIterator<Item = CardDefinition> + Clone,
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    seats: &mut [SeatAgent],
    config: &EpisodeConfig,
) -> Result<EpisodeRecord, SeriesError> {
    if seats.len() != players.len() {
        return Err(SeriesError::Configuration {
            detail: format!("{} seats supplied for {} players", seats.len(), players.len()),
        });
    }
    let mut machine =
        TurnMachine::setup(seed, players, definitions, decks).map_err(EpisodeError::Setup)?;
    let knowledge = Knowledge::from_definitions(machine.state().definitions.values());
    let deck_by_player: BTreeMap<PlayerId, Vec<CardDefinitionId>> = decks.clone();
    let mut steps = 0usize;
    loop {
        if let Some(result) = machine.state().result {
            return Ok(EpisodeRecord { seed, result, steps });
        }
        if steps >= config.step_budget {
            return Err(EpisodeError::StepBudgetExceeded { budget: config.step_budget }.into());
        }

        let actor = decision_actor(&machine, steps)?;
        let legal = enumerate(&machine);
        if legal.is_empty() {
            return Err(EpisodeError::Stuck { step: steps }.into());
        }
        let seat =
            machine.state().players.all().iter().position(|id| *id == actor).unwrap_or_default();
        let chosen = match &mut seats[seat] {
            SeatAgent::View(agent) => {
                let view = machine.state().view_for(actor).map_err(EpisodeError::View)?;
                let own_deck = deck_by_player.get(&actor).cloned().unwrap_or_default();
                agent.decide(&view, &own_deck, &knowledge, &legal)
            }
            SeatAgent::Search(agent) => {
                let context = SearchContext {
                    machine: &machine,
                    seat: actor,
                    decks: &deck_by_player,
                    knowledge: &knowledge,
                    legal: &legal,
                    decision_index: steps,
                };
                agent.decide_search(&context)?
            }
        };
        if chosen >= legal.len() {
            let name = match &seats[seat] {
                SeatAgent::View(agent) => agent.name().to_owned(),
                SeatAgent::Search(agent) => agent.name().to_owned(),
            };
            return Err(EpisodeError::AgentOutOfRange {
                agent: name,
                step: steps,
                chosen,
                legal: legal.len(),
            }
            .into());
        }
        let action = legal[chosen].clone();
        apply(&mut machine, &action).map_err(EpisodeError::Apply)?;
        steps += 1;
    }
}
