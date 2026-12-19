//! The deterministic arena: seeded episode execution, legal-action
//! enumeration, and the agent boundary for the AI training loop.
//!
//! An episode drives the turn machine with per-game seeds and agents. An
//! agent sees only the redacted [`GameView`](lorcana_core::state::events::GameView)
//! for its seat, its own decklist, and the enumerated legal actions — never
//! the underlying [`GameState`](lorcana_core::state::game::GameState) — so
//! hidden information cannot reach a model's inputs by construction.
//!
//! Enumeration is probe-based: every candidate is tried on a cloned
//! machine, so the enumerated set and the engine's acceptance agree by
//! construction. The cost is one clone per candidate; the benchmark
//! harness measures whether that trade holds.

mod action;
mod agent;
mod batch;
mod benchmark;
mod compare;
mod enumerate;
mod episode;
mod mcts;
mod rating;
mod search;
mod strategy;
pub mod telemetry;

pub use action::{Answer, LegalAction};
pub use agent::{Agent, HeuristicAgent, Knowledge, RandomAgent};
#[cfg(not(target_arch = "wasm32"))]
pub use batch::{run_batch, BatchOutcome};
pub use benchmark::{run_benchmark, BenchmarkReport};
pub use compare::{run_compare, CompareAgents, CompareConfig, CompareReport};
pub use enumerate::{apply, enumerate};
pub use episode::{
    decision_actor, run, run_recorded, EpisodeConfig, EpisodeError, EpisodeRecord, RecordingMeta,
};
pub use mcts::{DeterminizationRecord, MctsAgent, MctsConfig, RolloutPolicy};
pub use rating::{
    elo_diff_to_win_rate, series_elo, win_rate_to_elo_diff, Decision, EloRating, Outcome,
    SeriesElo, Sprt, SprtConfig,
};
pub use search::{
    run_series_game, SearchAgent, SearchContext, SearchError, SeatAgent, SeriesError,
};
pub use strategy::{
    weight_search, CandidateRecord, SearchCorpus, StrategyProfile, StrategyWeights, TunableAgent,
    WeightSearchConfig, WeightSearchReport, WEIGHT_DIMENSIONS,
};
pub use telemetry::{
    read_shard, write_shard, DecisionRecord, GameFooter, GameTranscript, ReplayAgent, Shard,
    ShardHeader, SHARD_SCHEMA_VERSION,
};

/// How many subset answers one decision may enumerate before the
/// enumeration falls back to a deterministic restricted sample. Card
/// selections in practice offer at most a handful of candidates; a larger
/// space is sampled, not exhaustively listed.
pub const SUBSET_ENUMERATION_CAP: usize = 4096;

/// How many ordering answers one decision may enumerate. Orderings beyond
/// five cards are sampled (identity, reverse, rotations) instead of
/// enumerating every permutation.
pub const ORDERING_ENUMERATION_LIMIT: usize = 5;
