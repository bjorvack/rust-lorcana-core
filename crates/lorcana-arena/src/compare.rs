//! The sequential comparison harness: applies games from a seed stream
//! to an SPRT until it decides or the budget caps, and reports the
//! decision with the series-level Elo estimate.
//!
//! The harness is the arena's single strength-measurement path: view-only
//! and search seats both run through [`run_series_game`], so every
//! reported rate comes from the same driver. Mirrored seeds (each seed
//! played once per seat) cancel first-player advantage for equal-strength
//! checks.
//!
//! Usage rules (design D3): SPRT answers pass/fail questions; Elo
//! orders agents under a fixed corpus; rates from different corpora are
//! never compared.

use std::collections::BTreeMap;

use serde::Serialize;

use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

use crate::episode::EpisodeConfig;
use crate::rating::{series_elo, Decision, Outcome, SeriesElo, Sprt, SprtConfig};
use crate::search::{run_series_game, SeatAgent, SeriesError};
/// The comparison configuration: the seed stream, the SPRT pair, and
/// the game budget.
#[derive(Clone, Debug, PartialEq)]
pub struct CompareConfig {
    /// The seed stream, applied in order. A mirrored comparison plays
    /// each seed twice (once per seat) before moving to the next seed.
    pub seeds: Vec<u64>,
    /// Whether each seed is played twice with the agents' seats swapped.
    pub mirrored: bool,
    /// The SPRT hypothesis pair and error rates.
    pub sprt: SprtConfig,
    /// The maximum number of games to play before giving up undecided.
    pub max_games: usize,
}

impl Default for CompareConfig {
    fn default() -> Self {
        Self { seeds: Vec::new(), mirrored: true, sprt: SprtConfig::default(), max_games: 200 }
    }
}

/// The agent factories for one comparison. Factories build fresh agents
/// per game from the game seed and the seat index, so a game's outcome
/// never depends on scheduling or on earlier games.
pub struct CompareAgents<'a> {
    /// Builds agent A's seat for `(seed, seat_index)`.
    pub a: &'a dyn Fn(u64, usize) -> SeatAgent,
    /// Builds agent B's seat for `(seed, seat_index)`.
    pub b: &'a dyn Fn(u64, usize) -> SeatAgent,
}

/// The outcome of one sequential comparison.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CompareReport {
    /// Agent A's name, taken from its first game.
    pub agent_a: String,
    /// Agent B's name, taken from its first game.
    pub agent_b: String,
    /// The SPRT decision at the configured error rates.
    pub decision: Decision,
    /// How many games were played (both mirrored halves count).
    pub games_played: usize,
    /// Games won by agent A (either seat).
    pub wins_a: usize,
    /// Games lost by agent A.
    pub losses_a: usize,
    /// The result sequence in play order, so a report can be audited
    /// and its decision replayed through a fresh [`Sprt`].
    pub outcomes: Vec<Outcome>,
    /// The final log-likelihood ratio.
    pub llr_final: f64,
    /// The decision bounds the LLR was compared against.
    pub bounds: (f64, f64),
    /// The series-level Elo estimate with its confidence interval.
    pub elo: Option<SeriesElo>,
}

impl CompareReport {
    /// Agent A's measured win rate over the played games (0.0 when no
    /// game was played).
    #[must_use]
    pub fn win_rate_a(&self) -> f64 {
        if self.games_played == 0 {
            return 0.0;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "win counts convert to a float rate at the reporting boundary"
        )]
        {
            self.wins_a as f64 / self.games_played as f64
        }
    }

    /// The report as JSON, the stable artifact runners write.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// Runs the sequential comparison: games from the seed stream are
/// applied to the SPRT in order until it decides H1/H0 or the budget
/// caps, then the report carries the decision, the games played, and
/// the final rates.
///
/// Mirrored comparisons play each seed twice — A in seat 0, then B in
/// seat 0 — so first-player advantage cancels for equal-strength
/// checks. The decision is a pure function of the result sequence: the
/// same seeds and agents replay identically.
///
/// # Errors
///
/// Returns [`SeriesError`] when an episode or a search agent fails; a
/// failed game is never silently dropped from the sequence.
pub fn run_compare(
    players: &[Player],
    definitions: impl IntoIterator<Item = CardDefinition> + Clone,
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    agents: &CompareAgents<'_>,
    config: &CompareConfig,
) -> Result<CompareReport, SeriesError> {
    let mut sprt = Sprt::new(&config.sprt);
    if players.len() != 2 {
        return Err(SeriesError::Configuration {
            detail: format!("compare runs exactly two seats, got {}", players.len()),
        });
    }
    let mut games = 0usize;
    let mut wins = 0usize;
    let mut losses = 0usize;
    let mut outcomes: Vec<Outcome> = Vec::new();
    let mut names: Option<(String, String)> = None;
    let definitions: Vec<CardDefinition> = definitions.into_iter().collect();
    let episode_config = EpisodeConfig::default();

    'stream: for &seed in &config.seeds {
        for a_first in [true, false] {
            if !config.mirrored && !a_first {
                break;
            }
            if games >= config.max_games {
                break 'stream;
            }
            let mut seats = if a_first {
                vec![(agents.a)(seed, 0), (agents.b)(seed, 1)]
            } else {
                vec![(agents.b)(seed, 0), (agents.a)(seed, 1)]
            };
            let record = run_series_game(
                seed,
                players,
                definitions.iter().cloned(),
                decks,
                &mut seats,
                &episode_config,
            )?;
            if names.is_none() {
                names = Some((seat_name(&seats[0]), seat_name(&seats[1])));
            }
            let a_seat = usize::from(!a_first);
            let a_won = record.result.winner == players[a_seat].id();
            let outcome = if a_won { Outcome::Win } else { Outcome::Loss };
            sprt.observe(outcome);
            outcomes.push(outcome);
            if a_won {
                wins += 1;
            } else {
                losses += 1;
            }
            games += 1;
            if sprt.decision() != Decision::Undecided {
                break 'stream;
            }
        }
    }

    let (agent_a, agent_b) = names.unwrap_or_else(|| (String::new(), String::new()));
    Ok(CompareReport {
        agent_a,
        agent_b,
        decision: sprt.decision(),
        games_played: games,
        wins_a: wins,
        losses_a: losses,
        outcomes,
        llr_final: sprt.llr(),
        bounds: sprt.bounds(),
        elo: series_elo(wins, games),
    })
}

fn seat_name(seat: &SeatAgent) -> String {
    match seat {
        SeatAgent::View(agent) => agent.name().to_owned(),
        SeatAgent::Search(agent) => agent.name().to_owned(),
    }
}
