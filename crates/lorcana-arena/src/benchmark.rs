//! The throughput benchmark: games/sec, decisions/sec, and per-game
//! duration percentiles for an agent pair over a fixed seed corpus.

use std::collections::BTreeMap;
use std::time::Instant;

use serde::Serialize;

use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

use crate::agent::Agent;
use crate::episode::{run_recorded, EpisodeConfig, RecordingMeta};

/// One benchmark run's measured numbers.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct BenchmarkReport {
    /// The host description (OS and architecture).
    pub host: String,
    /// How many seeds the run covered.
    pub seeds: usize,
    /// The agent names, in seat order.
    pub agents: Vec<String>,
    /// How many games failed (an episode error is data here, not a crash).
    pub failed_games: usize,
    /// Wall time over the whole run.
    pub wall_seconds: f64,
    /// Games completed per second.
    pub games_per_second: f64,
    /// Decisions applied per second across all games.
    pub decisions_per_second: f64,
    /// Median wall time per game.
    pub game_seconds_p50: f64,
    /// 99th-percentile wall time per game.
    pub game_seconds_p99: f64,
}

/// Runs the benchmark: one episode per seed, chunked across threads, with
/// per-game wall times.
#[must_use]
pub fn run_benchmark<F>(
    seeds: &[u64],
    players: &[Player],
    definitions: impl IntoIterator<Item = CardDefinition> + Clone,
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    make_agents: F,
    config: &EpisodeConfig,
) -> BenchmarkReport
where
    F: Fn(u64) -> Vec<Box<dyn Agent>> + Sync,
{
    // Measured sequentially so the reported per-game durations and rates
    // are not inflated by parallel scheduling.
    let definitions: Vec<CardDefinition> = definitions.into_iter().collect();
    let started = Instant::now();
    let mut game_seconds: Vec<f64> = Vec::with_capacity(seeds.len());
    let mut agents: Vec<String> = Vec::new();
    let mut decisions = 0usize;
    let mut failed = 0usize;

    for seed in seeds {
        let game_started = Instant::now();
        let mut seat_agents = make_agents(*seed);
        let mut agent_refs: Vec<&mut dyn Agent> = Vec::with_capacity(seat_agents.len());
        for agent in &mut seat_agents {
            agent_refs.push(&mut **agent);
        }
        let outcome = run_recorded(
            *seed,
            players,
            definitions.iter().cloned(),
            decks,
            &mut agent_refs,
            config,
            &RecordingMeta::default(),
        );
        match outcome {
            Ok((record, transcript)) => {
                game_seconds.push(game_started.elapsed().as_secs_f64());
                decisions += record.steps;
                if agents.is_empty() {
                    agents = transcript.header.agents;
                }
            }
            Err(_) => failed += 1,
        }
    }
    let wall = started.elapsed().as_secs_f64();
    game_seconds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let percentile = |fraction: f64| -> f64 {
        let count = game_seconds.len();
        if count == 0 {
            return 0.0;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "the percentile index is a bounded fraction of the sample count"
        )]
        let index = (fraction * count as f64) as usize;
        let index = index.min(count.saturating_sub(1));
        game_seconds[index]
    };
    let completed = game_seconds.len();
    #[expect(clippy::cast_precision_loss, reason = "rates are reported as floats")]
    let completed_f = completed as f64;
    #[expect(clippy::cast_precision_loss, reason = "rates are reported as floats")]
    let decisions_f = decisions as f64;
    BenchmarkReport {
        host: format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
        seeds: seeds.len(),
        agents,
        failed_games: failed,
        wall_seconds: wall,
        games_per_second: completed_f / wall.max(f64::EPSILON),
        decisions_per_second: decisions_f / wall.max(f64::EPSILON),
        game_seconds_p50: percentile(0.5),
        game_seconds_p99: percentile(0.99),
    }
}

impl BenchmarkReport {
    /// The report as JSON, the stable artifact the benchmark writes.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}
