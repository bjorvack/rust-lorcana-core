//! Fitness: a genome's win rate over a fixed-budget game set against the
//! configured fitness-opponent suite (design D6 — deliberately named a
//! *suite*, never an opponent *pool*, to avoid colliding with the
//! training lever's snapshot pool).
//!
//! The genome's seat is piloted by the reference heuristic; each suite
//! opponent pilots the fixed reference deck. Every game's seed derives
//! from (run seed, genome hash, opponent index, game index), so fitness
//! is a pure function of those and independent of evaluation order or
//! thread count. Mirrored games (each game index played once per seat)
//! cancel first-player advantage exactly.

use std::collections::BTreeMap;

use lorcana_arena::{run, Agent, EpisodeConfig, HeuristicAgent, TunableAgent};
use lorcana_arena::{StrategyProfile, StrategyWeights};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::rng::DeterministicRng;
use lorcana_core::state::Player;

use crate::genome::Genome;

/// One fitness-opponent suite member.
#[derive(Clone, Debug, PartialEq)]
pub enum FitnessOpponent {
    /// The reference heuristic pilot.
    Heuristic,
    /// A named tunable strategy profile.
    Tunable {
        /// The profile's name (recorded in reports).
        name: String,
        /// The profile's weight vector.
        weights: StrategyWeights,
    },
}

impl FitnessOpponent {
    /// The opponent's stable name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Heuristic => "heuristic",
            Self::Tunable { name, .. } => name,
        }
    }

    /// A fresh agent for one game.
    fn agent(&self) -> Box<dyn Agent> {
        match self {
            Self::Heuristic => Box::new(HeuristicAgent::new()),
            Self::Tunable { name, weights } => {
                Box::new(TunableAgent::named(name.clone(), weights.clone()))
            }
        }
    }
}

/// The fitness-opponent suite: the reference heuristic first, then every
/// named profile in name order.
#[derive(Clone, Debug, PartialEq)]
pub struct OpponentSuite {
    opponents: Vec<FitnessOpponent>,
}

impl OpponentSuite {
    /// The heuristic-only suite (the tests' fast path and the minimal
    /// configuration).
    #[must_use]
    pub fn heuristic_only() -> Self {
        Self { opponents: vec![FitnessOpponent::Heuristic] }
    }

    /// The heuristic plus every profile, in the loader's (name) order.
    #[must_use]
    pub fn with_profiles(profiles: &[StrategyProfile]) -> Self {
        let mut opponents = vec![FitnessOpponent::Heuristic];
        opponents.extend(profiles.iter().map(|profile| FitnessOpponent::Tunable {
            name: profile.name.clone(),
            weights: profile.weights.clone(),
        }));
        Self { opponents }
    }

    /// The suite members, in evaluation order.
    #[must_use]
    pub fn opponents(&self) -> &[FitnessOpponent] {
        &self.opponents
    }
}

/// The fitness configuration: the fixed game budget per opponent and the
/// worker thread count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitnessConfig {
    /// Mirrored games per suite opponent (each index plays twice, seats
    /// swapped, so an opponent's games are twice this count).
    pub games_per_opponent: usize,
    /// The worker thread count for the game set (results are
    /// thread-count independent).
    pub threads: usize,
}

impl Default for FitnessConfig {
    fn default() -> Self {
        Self { games_per_opponent: 2, threads: 1 }
    }
}

/// A genome's fitness score over the fixed-budget game set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitnessScore {
    /// Wins over the genome seat.
    pub wins: usize,
    /// Games played (all opponents, both seat halves).
    pub games: usize,
}

impl FitnessScore {
    /// The win rate in `[0, 1]`; 0.0 when no game was played.
    #[expect(
        clippy::cast_precision_loss,
        reason = "win counts convert to a float rate at the reporting boundary"
    )]
    #[must_use]
    pub fn win_rate(&self) -> f64 {
        if self.games == 0 {
            return 0.0;
        }
        self.wins as f64 / self.games as f64
    }
}

/// Evaluates a genome: the fixed-budget mirrored game set against every
/// suite opponent. Deterministic per (run seed, genome, suite, budget);
/// the result never depends on thread count.
///
/// # Errors
///
/// Returns the failed game's diagnostic when an episode cannot run — a
/// failed game invalidates the score, so fitness is only meaningful when
/// every game completed.
pub fn evaluate(
    genome: &Genome,
    run_seed: u64,
    suite: &OpponentSuite,
    reference_deck: &[CardDefinitionId],
    players: &[Player],
    definitions: &[CardDefinition],
    config: &FitnessConfig,
) -> Result<FitnessScore, String> {
    let genome_deck = genome.decklist();
    // The full game list, built deterministically before any game runs.
    let mut games: Vec<(u64, usize, bool)> = Vec::new();
    for (opponent_index, _) in suite.opponents().iter().enumerate() {
        for game in 0..config.games_per_opponent {
            let seed = game_seed(run_seed, genome.seed_hash(), opponent_index, game);
            // Mirrored: each seed plays twice, once per seat, so
            // first-player advantage cancels per opponent.
            for genome_first in [true, false] {
                games.push((seed, opponent_index, genome_first));
            }
        }
    }

    let threads = config.threads.max(1);
    let chunk_size = games.len().div_ceil(threads);
    let definitions_vec: Vec<CardDefinition> = definitions.to_vec();
    let reference: Vec<CardDefinitionId> = reference_deck.to_vec();
    let chunk_results: Vec<Result<usize, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = games
            .chunks(chunk_size)
            .map(|chunk| {
                let definitions_vec = &definitions_vec;
                let reference = &reference;
                let genome_deck = &genome_deck;
                let suite = &suite;
                let players = &players;
                scope.spawn(move || {
                    let mut wins = 0usize;
                    for (seed, opponent_index, genome_first) in chunk {
                        match play_game(
                            *seed,
                            *opponent_index,
                            *genome_first,
                            suite,
                            genome_deck,
                            reference,
                            players,
                            definitions_vec,
                        ) {
                            Ok(true) => wins += 1,
                            Ok(false) => {}
                            Err(error) => return Err(error),
                        }
                    }
                    Ok(wins)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(std::thread::ScopedJoinHandle::join)
            .map(|joined| match joined {
                Ok(result) => result,
                // A panicked worker is a loud failure: fitness is only
                // meaningful when every game ran.
                Err(rejoin) => Err(format!("fitness worker failed: {rejoin:?}")),
            })
            .collect()
    });

    let mut wins = 0usize;
    for result in chunk_results {
        wins += result?;
    }
    // Every chunk accounted for its games (a failure aborted above), so
    // the played count is the full game list.
    Ok(FitnessScore { wins, games: games.len() })
}

/// Plays one fitness game; returns whether the genome seat won.
#[expect(
    clippy::too_many_arguments,
    reason = "the game carries the whole evaluation context; a context struct would only move the same names"
)]
fn play_game(
    seed: u64,
    opponent_index: usize,
    genome_first: bool,
    suite: &OpponentSuite,
    genome_deck: &[CardDefinitionId],
    reference_deck: &[CardDefinitionId],
    players: &[Player],
    definitions: &[CardDefinition],
) -> Result<bool, String> {
    let Some(opponent) = suite.opponents().get(opponent_index) else {
        return Err(format!("opponent index {opponent_index} is outside the suite"));
    };
    let genome_player = if genome_first { seat_id(players, 0) } else { seat_id(players, 1) };
    let opponent_player = if genome_first { seat_id(players, 1) } else { seat_id(players, 0) };
    let mut decks: BTreeMap<PlayerId, Vec<CardDefinitionId>> = BTreeMap::new();
    decks.insert(genome_player, genome_deck.to_vec());
    decks.insert(opponent_player, reference_deck.to_vec());

    let mut genome_agent: Box<dyn Agent> = Box::new(HeuristicAgent::new());
    let mut opponent_agent = opponent.agent();
    let mut seats: [&mut dyn Agent; 2] = if genome_first {
        [&mut *genome_agent, &mut *opponent_agent]
    } else {
        [&mut *opponent_agent, &mut *genome_agent]
    };
    let record = run(
        seed,
        players,
        definitions.iter().cloned(),
        &decks,
        &mut seats,
        &EpisodeConfig::default(),
    )
    .map_err(|error| error.to_string())?;
    Ok(record.result.winner == genome_player)
}

/// The seat's player ID, or a fallback ID when the seat is missing (the
/// caller always passes two seats).
fn seat_id(players: &[Player], index: usize) -> PlayerId {
    players.get(index).map_or_else(|| PlayerId::new(index as u64 + 1), Player::id)
}

/// The game seed: a splitmix-style fold over the run seed, the genome
/// hash, the opponent index, and the game index.
#[must_use]
pub fn game_seed(run_seed: u64, genome_hash: u64, opponent_index: usize, game: usize) -> u64 {
    let state = run_seed
        .wrapping_add(genome_hash.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        .wrapping_add((opponent_index as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9))
        .wrapping_add((game as u64).wrapping_mul(0x94d0_49bb_1331_11eb));
    DeterministicRng::new(state).next_u64()
}
