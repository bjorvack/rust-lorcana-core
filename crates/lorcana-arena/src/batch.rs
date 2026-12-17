//! Parallel batch execution: identical seeds produce identical transcripts
//! whether run sequentially or across threads. Native only; threads do not
//! exist on the wasm target.

use std::collections::BTreeMap;

use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

use crate::agent::Agent;
use crate::episode::{run, EpisodeConfig, EpisodeError, EpisodeRecord};

/// The per-seed outcome of one batch entry.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(target_arch = "wasm32", expect(dead_code, reason = "the parallel batch is native-only"))]
pub struct BatchOutcome {
    /// The seed the episode ran under.
    pub seed: u64,
    /// The episode's result, or why it failed.
    pub outcome: Result<EpisodeRecord, EpisodeError>,
}

/// Runs one episode per seed, chunked across threads. Agents are built per
/// seed from the factory, so a seed's transcript never depends on thread
/// scheduling.
///
/// With `threads` of one this is sequential execution.
///
/// # Errors
///
/// Per-seed failures are captured in each [`BatchOutcome`]; only an
/// entirely unusable configuration (a deck that cannot set up) surfaces as
/// `Err` per seed the same way.
#[cfg_attr(target_arch = "wasm32", expect(dead_code, reason = "the parallel batch is native-only"))]
pub fn run_batch<F>(
    seed_corpus: &[u64],
    players: &[Player],
    definitions: impl IntoIterator<Item = CardDefinition> + Clone,
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    make_agents: F,
    config: &EpisodeConfig,
    threads: usize,
) -> Vec<BatchOutcome>
where
    F: Fn(u64) -> Vec<Box<dyn Agent>> + Sync,
{
    let threads = threads.max(1);
    let chunk_size = seed_corpus.len().div_ceil(threads);
    let definitions: Vec<CardDefinition> = definitions.into_iter().collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = seed_corpus
            .chunks(chunk_size)
            .map(|chunk| {
                scope.spawn(|| {
                    chunk
                        .iter()
                        .map(|seed| {
                            let mut agents = make_agents(*seed);
                            let mut agent_refs: Vec<&mut dyn Agent> =
                                Vec::with_capacity(agents.len());
                            for agent in &mut agents {
                                agent_refs.push(&mut **agent);
                            }
                            let outcome = run(
                                *seed,
                                players,
                                definitions.iter().cloned(),
                                decks,
                                &mut agent_refs,
                                config,
                            );
                            BatchOutcome { seed: *seed, outcome }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(std::thread::ScopedJoinHandle::join).flatten().collect()
    })
}
