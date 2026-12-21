//! The MAP-Elites search loop: a seeded, stratified init population
//! (anchors when present, else — or plus — legality-valid random decks
//! biased across the strategy basins), then generations of mutation
//! children evaluated into the archive. Everything is deterministic per
//! seed: the RNG is consumed sequentially, fitness is keyed on (run
//! seed, genome), and the archive replaces strictly-better only.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use lorcana_cards::legality::{FormatRules, FormatSnapshot, LegalityStatus};
use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, Ink};
use lorcana_core::state::rng::DeterministicRng;
use lorcana_core::state::Player;
use lorcana_encoding::{classify, deck_measures, StrategyLabel};

use crate::archive::{Archive, Cell, CellMetadata};
use crate::descriptors::{ArchiveKey, DEFAULT_BANDS};
use crate::fitness::{evaluate, FitnessConfig, OpponentSuite};
use crate::genome::Genome;
use crate::mutations::{MutationOutcome, Mutator, MUTATION_KINDS};
use crate::reachability::{probe, ProbeConfig};
use crate::synergy::SynergyShaping;

/// The search configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchConfig {
    /// The seed driving mutations and game seeds.
    pub seed: u64,
    /// How many generations of mutation children to run.
    pub generations: usize,
    /// How many children each generation evaluates (and the init
    /// population's target size, anchors included).
    pub population: usize,
    /// The fitness budget: mirrored games per suite opponent.
    pub games_per_opponent: usize,
    /// Fitness worker threads.
    pub threads: usize,
    /// The grid's band counts (pace, control, curve).
    pub bands: (usize, usize, usize),
    /// Generations already completed by earlier chunks of this search
    /// (warm-start). The init population is recorded at this generation
    /// and children continue from `generation_offset + 1`; zero for a
    /// fresh search, which then behaves exactly as before warm-start
    /// existed.
    pub generation_offset: usize,
    /// Decks the reachability probe samples to report spread against
    /// reachable cells (zero skips the probe and the report omits the
    /// figure). The probe uses its own seeded stream, so it never
    /// changes the search itself.
    pub reachability_decks: usize,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            seed: 2026,
            generations: 6,
            population: 12,
            games_per_opponent: 2,
            threads: 1,
            bands: DEFAULT_BANDS,
            generation_offset: 0,
            reachability_decks: 0,
        }
    }
}

/// Per-strategy archive summary (design D6's per-strategy breakdown).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategySummary {
    /// Occupied cells whose elite carries the label.
    pub cells: usize,
    /// The best fitness among those cells.
    pub best_fitness: f64,
    /// The strategy's best elite's deck, named by its generation.
    pub best_generation: usize,
}

/// The archive's spread: occupied cells over total, with per-dimension
/// coverage (the answer to design D9's descriptor-coarseness question).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpreadReport {
    /// Occupied cells.
    pub occupied_cells: usize,
    /// Total cells in the grid.
    pub total_cells: usize,
    /// Distinct pace bands occupied.
    pub pace_bands_occupied: usize,
    /// Distinct control bands occupied.
    pub control_bands_occupied: usize,
    /// Distinct curve bands occupied.
    pub curve_bands_occupied: usize,
    /// Cells a legal deck can reach under the grid: the reachability
    /// probe's sample (see [`crate::reachability`]) united with the
    /// occupied cells, so occupied never exceeds it. A lower-bound
    /// estimate that tightens with the probe size; absent when the search
    /// ran without a probe (`reachability_decks` of zero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reachable_cells: Option<usize>,
}

/// The search outcome: the final archive plus the run's bookkeeping.
#[derive(Clone, Debug)]
pub struct SearchOutcome {
    /// The final archive.
    pub archive: Archive,
    /// Generations actually run (the config's count).
    pub generations_run: usize,
    /// Fitness evaluations performed (init plus children).
    pub evaluations: usize,
    /// Mutations reported as skipped (repair exhaustion or no proposal).
    pub mutations_skipped: usize,
    /// Per-strategy archive breakdown.
    pub strategies: BTreeMap<StrategyLabel, StrategySummary>,
    /// The archive's spread.
    pub spread: SpreadReport,
}

/// The init-population basin biases: one biased random deck per basin
/// stratifies the init across the classifier's labels (design D6's
/// "seed every basin" note).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Basin {
    Aggro,
    Control,
    Disruption,
    Ramp,
    Combo,
    Tempo,
}

pub(crate) const BASINS: [Basin; 6] =
    [Basin::Aggro, Basin::Control, Basin::Disruption, Basin::Ramp, Basin::Combo, Basin::Tempo];

/// Runs the MAP-Elites search.
///
/// # Errors
///
/// Returns the first failed fitness game's diagnostic — a failed game
/// invalidates the run's scores.
#[expect(
    clippy::too_many_arguments,
    reason = "the search consumes the run's whole context; a context struct would only move the same names"
)]
pub fn run(
    config: &SearchConfig,
    init: &[Genome],
    registry: &CardRegistry,
    snapshot: &FormatSnapshot,
    suite: &OpponentSuite,
    reference_deck: &[CardDefinitionId],
    players: &[Player],
    definitions: &[CardDefinition],
    synergy: Option<&SynergyShaping>,
) -> Result<SearchOutcome, String> {
    // A warm-started chunk mixes its offset into the mutation stream so it
    // does not replay the first chunk's draws; offset zero leaves the seed
    // (and so a fresh search) untouched. Fitness stays keyed on the plain
    // run seed, so re-evaluated warm genomes keep their scores.
    let rng_seed = if config.generation_offset == 0 {
        config.seed
    } else {
        config.seed ^ (config.generation_offset as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    };
    let mut rng = DeterministicRng::new(rng_seed);
    let mutator = Mutator::new(registry, snapshot);
    let definitions_map: BTreeMap<CardDefinitionId, CardDefinition> =
        definitions.iter().map(|definition| (definition.id.clone(), definition.clone())).collect();
    let fitness_config =
        FitnessConfig { games_per_opponent: config.games_per_opponent, threads: config.threads };
    let mut archive = Archive::new(config.bands);
    let mut evaluations = 0usize;
    let mut mutations_skipped = 0usize;

    let mut score = |genome: &Genome| -> Result<(f64, usize), String> {
        let score = evaluate(
            genome,
            config.seed,
            suite,
            reference_deck,
            players,
            definitions,
            &fitness_config,
        )?;
        evaluations += 1;
        let base = score.win_rate();
        let fitness = match synergy {
            Some(shaping) => shaping.shaped(base, genome),
            None => base,
        };
        Ok((fitness, score.games))
    };

    let record =
        |archive: &mut Archive, genome: Genome, fitness: f64, games: usize, generation: usize| {
            let measures = deck_measures(genome.counts().iter().filter_map(|(id, count)| {
                definitions_map.get(id).map(|definition| (definition, *count))
            }));
            let key = crate::descriptors::archive_key(&measures, config.bands);
            let strategy = classify(&measures, None);
            let mut inks: Vec<Ink> = Vec::new();
            for id in genome.counts().keys() {
                if let Some(definition) = definitions_map.get(id) {
                    inks.extend(definition.inks.as_slice().iter().copied());
                }
            }
            inks.sort();
            inks.dedup();
            archive.record(Cell {
                key,
                genome,
                fitness,
                games,
                generation,
                metadata: CellMetadata { inks, strategy },
            });
        };

    // Init: the anchors (or whatever the caller seeded) first, then
    // basin-biased random decks to the population target.
    let mut init_queue: Vec<Genome> = init.to_vec();
    while init_queue.len() < config.population {
        let basin = BASINS[init_queue.len() % BASINS.len()];
        match biased_random_deck(&mut rng, registry, snapshot, basin) {
            Some(genome) => init_queue.push(genome),
            None => break,
        }
    }
    let generation = config.generation_offset;
    for genome in &init_queue {
        let (fitness, games) = score(genome)?;
        record(&mut archive, genome.clone(), fitness, games, generation);
    }

    // Generations: children mutate the occupied cells round-robin (key
    // order), deterministically.
    for step in 1..=config.generations {
        let generation = config.generation_offset + step;
        let parent_keys: Vec<_> = archive.occupied().map(|cell| cell.key).collect();
        if parent_keys.is_empty() {
            break;
        }
        for index in 0..config.population {
            let parent_key = parent_keys[index % parent_keys.len()];
            let Some(parent) = archive.cell(&parent_key) else { continue };
            let kind_index = rng.next_usize(MUTATION_KINDS.len()).unwrap_or(0);
            let kind = MUTATION_KINDS[kind_index];
            match mutator.mutate(&mut rng, kind, &parent.genome) {
                MutationOutcome::Applied { genome, .. } => {
                    let (fitness, games) = score(&genome)?;
                    record(&mut archive, genome, fitness, games, generation);
                }
                MutationOutcome::Skipped { .. } => mutations_skipped += 1,
            }
        }
    }

    let strategies = strategy_breakdown(&archive);
    let reachable = reachable_cells(config, registry, snapshot);
    let spread = spread_report(&archive, reachable.as_ref());
    Ok(SearchOutcome {
        archive,
        generations_run: config.generations,
        evaluations,
        mutations_skipped,
        strategies,
        spread,
    })
}

/// The cells the reachability probe reaches under the config's grid, or
/// `None` when the config skips the probe. The probe draws from its own
/// seeded stream, so it never perturbs the search.
fn reachable_cells(
    config: &SearchConfig,
    registry: &CardRegistry,
    snapshot: &FormatSnapshot,
) -> Option<BTreeSet<ArchiveKey>> {
    (config.reachability_decks > 0).then(|| {
        let probe_config = ProbeConfig {
            seed: config.seed,
            decks: config.reachability_decks,
            bands: config.bands,
            ..ProbeConfig::default()
        };
        probe(&probe_config, registry, snapshot).cells
    })
}

/// The per-strategy breakdown over the archive's elites.
#[must_use]
pub fn strategy_breakdown(archive: &Archive) -> BTreeMap<StrategyLabel, StrategySummary> {
    let mut strategies: BTreeMap<StrategyLabel, StrategySummary> = BTreeMap::new();
    for cell in archive.occupied() {
        let summary = strategies.entry(cell.metadata.strategy).or_insert(StrategySummary {
            cells: 0,
            best_fitness: f64::NEG_INFINITY,
            best_generation: 0,
        });
        summary.cells += 1;
        if cell.fitness > summary.best_fitness {
            summary.best_fitness = cell.fitness;
            summary.best_generation = cell.generation;
        }
    }
    strategies
}

/// The archive's spread report.
#[must_use]
pub fn spread_report(archive: &Archive, reachable: Option<&BTreeSet<ArchiveKey>>) -> SpreadReport {
    let occupied: BTreeSet<ArchiveKey> = archive.occupied().map(|cell| cell.key).collect();
    let mut pace: BTreeSet<u8> = BTreeSet::new();
    let mut control: BTreeSet<u8> = BTreeSet::new();
    let mut curve: BTreeSet<u8> = BTreeSet::new();
    for cell in archive.occupied() {
        pace.insert(cell.key.pace);
        control.insert(cell.key.control);
        curve.insert(cell.key.curve);
    }
    SpreadReport {
        occupied_cells: archive.occupied_len(),
        total_cells: archive.total_cells(),
        pace_bands_occupied: pace.len(),
        control_bands_occupied: control.len(),
        curve_bands_occupied: curve.len(),
        reachable_cells: reachable.map(|cells| cells.union(&occupied).count()),
    }
}

/// Draws a legality-valid random deck biased toward one basin.
///
/// The bias restricts the candidate pool (cheap characters for aggro,
/// disruptive operators for control and disruption, acceleration and
/// expensive characters for ramp, high-copy concentration for combo);
/// legality is still validated through `FormatRules` after each draw.
/// Returns `None` when the bounded retry cannot produce a legal deck.
pub(crate) fn biased_random_deck(
    rng: &mut DeterministicRng,
    registry: &CardRegistry,
    snapshot: &FormatSnapshot,
    basin: Basin,
) -> Option<Genome> {
    for _ in 0..16 {
        if let Some(genome) = biased_deck_attempt(rng, registry, snapshot, basin) {
            let definitions: BTreeMap<CardDefinitionId, CardDefinition> = registry
                .definitions()
                .map(|definition| (definition.id.clone(), definition.clone()))
                .collect();
            let deck = genome.to_deck_list(&definitions);
            if FormatRules::standard().validate(snapshot, registry, &deck).is_ok() {
                return Some(genome);
            }
        }
    }
    None
}

/// One biased-deck attempt: an ink pair, then pool-filtered draws to 60
/// copies within the 4-copy limit. The pool is snapshot-legal, engine-
/// ready definitions (the mutator's pool rule).
fn biased_deck_attempt(
    rng: &mut DeterministicRng,
    registry: &CardRegistry,
    snapshot: &FormatSnapshot,
    basin: Basin,
) -> Option<Genome> {
    let inks = two_random_inks(rng);
    let pool: Vec<&CardDefinition> = registry
        .definitions()
        .filter(|definition| {
            snapshot.status(&definition.id) == Some(LegalityStatus::Legal)
                && crate::mutations::self_ready(definition)
                && definition.inks.as_slice().iter().all(|ink| inks.contains(ink))
                && basin_accepts(basin, definition)
        })
        .collect();
    if pool.is_empty() {
        return None;
    }
    let mut counts: BTreeMap<CardDefinitionId, u32> = BTreeMap::new();
    let mut total = 0u32;
    // The combo basin concentrates one card at its copy limit first.
    if basin == Basin::Combo {
        let index = rng.next_usize(pool.len())?;
        if let Some(card) = pool.get(index) {
            counts.insert(card.id.clone(), 4);
            total += 4;
        }
    }
    while total < 60 {
        let index = rng.next_usize(pool.len())?;
        let Some(card) = pool.get(index) else { break };
        let copies = *counts.get(&card.id).unwrap_or(&0);
        if copies >= 4 {
            // Skip saturated cards: a fresh draw keeps the fill moving.
            if rng.next_usize(4).is_none() {
                break;
            }
            continue;
        }
        counts.insert(card.id.clone(), copies + 1);
        total += 1;
    }
    if total < 60 {
        return None;
    }
    Some(Genome::new(counts))
}

/// Two distinct random inks (the deck's ink pair).
fn two_random_inks(rng: &mut DeterministicRng) -> Vec<Ink> {
    let all = [Ink::Amber, Ink::Amethyst, Ink::Emerald, Ink::Ruby, Ink::Sapphire, Ink::Steel];
    let first = rng.next_usize(all.len()).unwrap_or(0);
    let mut second = rng.next_usize(all.len().saturating_sub(1)).unwrap_or(0);
    if second >= first {
        second += 1;
    }
    vec![all[first], all[second]]
}

/// Whether the basin's bias accepts the definition (the pool filter;
/// `Tempo` accepts everything).
fn basin_accepts(basin: Basin, definition: &CardDefinition) -> bool {
    match basin {
        Basin::Aggro => {
            definition.cost <= 3 && matches!(definition.kind, CardKind::Character { .. })
        }
        Basin::Control => definition.cost >= 4 || definition.cost == 0,
        Basin::Disruption | Basin::Ramp | Basin::Combo | Basin::Tempo => true,
    }
}
