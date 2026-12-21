//! The descriptor reachability probe (openspec `widen-decksearch-cells`,
//! design D1): samples legal decks from the configured catalog and reports
//! where their behavioral descriptors actually fall, so the grid's bands can
//! be judged against the range decks can reach instead of the range the
//! bands were nominally drawn over.
//!
//! The sample is the search's own deck sources: basin-biased random decks
//! (aggro through control — the extremes the init population uses) plus
//! short mutation walks from each, measuring every step. It is
//! deterministic per seed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lorcana_cards::legality::FormatSnapshot;
use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::rng::DeterministicRng;
use lorcana_encoding::deck_measures;

use crate::descriptors::{ArchiveKey, Bands, Descriptors};
use crate::genome::Genome;
use crate::mutations::{MutationOutcome, Mutator, MUTATION_KINDS};
use crate::search::{biased_random_deck, BASINS};

/// The probe's sampling configuration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProbeConfig {
    /// The seed driving deck construction and mutation walks.
    pub seed: u64,
    /// How many basin-biased random decks to start walks from.
    pub decks: usize,
    /// Mutation steps walked from each starting deck (each step's child
    /// is sampled too).
    pub walk_steps: usize,
    /// The grid's band counts the probe reports occupancy under.
    pub bands: Bands,
}

impl Default for ProbeConfig {
    fn default() -> Self {
        Self { seed: 2026, decks: 120, walk_steps: 4, bands: crate::descriptors::DEFAULT_BANDS }
    }
}

/// Order statistics of one descriptor over the sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DescriptorStats {
    /// The smallest sampled value.
    pub min: f64,
    /// The 5th percentile (nearest rank).
    pub p5: f64,
    /// The median.
    pub p50: f64,
    /// The 95th percentile (nearest rank).
    pub p95: f64,
    /// The largest sampled value.
    pub max: f64,
}

impl DescriptorStats {
    /// Order statistics of `values`; all zero for an empty sample.
    fn of(values: &mut [f64]) -> Self {
        values.sort_by(f64::total_cmp);
        let at = |quantile: f64| -> f64 {
            if values.is_empty() {
                return 0.0;
            }
            #[expect(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "sample counts are small; the rounded rank is a valid index"
            )]
            let rank = ((values.len() - 1) as f64 * quantile).round() as usize;
            values[rank.min(values.len() - 1)]
        };
        Self { min: at(0.0), p5: at(0.05), p50: at(0.5), p95: at(0.95), max: at(1.0) }
    }
}

/// What the probe measured.
#[derive(Clone, Debug, PartialEq)]
pub struct ReachabilityReport {
    /// Decks sampled (starting decks plus walk children).
    pub samples: usize,
    /// Pace descriptor statistics.
    pub pace: DescriptorStats,
    /// Control-density descriptor statistics.
    pub control_density: DescriptorStats,
    /// Mean-cost descriptor statistics.
    pub mean_cost: DescriptorStats,
    /// The band counts occupancy is reported under.
    pub bands: Bands,
    /// Sampled decks per pace band.
    pub pace_histogram: Vec<usize>,
    /// Sampled decks per control band.
    pub control_histogram: Vec<usize>,
    /// Sampled decks per curve band.
    pub curve_histogram: Vec<usize>,
    /// Distinct grid cells the sample reached.
    pub occupied_cells: usize,
    /// The grid's total cells.
    pub total_cells: usize,
    /// The distinct cells the sample reached (the reachable set).
    pub cells: BTreeSet<ArchiveKey>,
}

impl ReachabilityReport {
    /// Bands no sampled deck landed in, as `(dimension, band)` pairs.
    #[must_use]
    pub fn unreachable_bands(&self) -> Vec<(&'static str, usize)> {
        let mut missing = Vec::new();
        for (name, histogram) in [
            ("pace", &self.pace_histogram),
            ("control", &self.control_histogram),
            ("curve", &self.curve_histogram),
        ] {
            for (band, count) in histogram.iter().enumerate() {
                if *count == 0 {
                    missing.push((name, band));
                }
            }
        }
        missing
    }

    /// The share of grid cells the sample reached, in `[0, 1]`.
    #[must_use]
    pub fn reachable_fraction(&self) -> f64 {
        if self.total_cells == 0 {
            return 0.0;
        }
        #[expect(clippy::cast_precision_loss, reason = "cell counts are small integers")]
        let fraction = self.occupied_cells as f64 / self.total_cells as f64;
        fraction
    }
}

impl fmt::Display for ReachabilityReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "reachability: {} sampled decks", self.samples)?;
        for (name, stats) in [
            ("pace", &self.pace),
            ("control density", &self.control_density),
            ("mean cost", &self.mean_cost),
        ] {
            writeln!(
                f,
                "  {name:>15}: min {:.3}  p5 {:.3}  p50 {:.3}  p95 {:.3}  max {:.3}",
                stats.min, stats.p5, stats.p50, stats.p95, stats.max
            )?;
        }
        writeln!(f, "  pace bands    {:?}", self.pace_histogram)?;
        writeln!(f, "  control bands {:?}", self.control_histogram)?;
        writeln!(f, "  curve bands   {:?}", self.curve_histogram)?;
        write!(
            f,
            "  cells reached {}/{} ({:.0}%)",
            self.occupied_cells,
            self.total_cells,
            self.reachable_fraction() * 100.0
        )
    }
}

/// Runs the probe: basin-biased random decks, each walked
/// `config.walk_steps` random mutations, every deck measured.
///
/// A deck source that cannot produce a legal deck (or a mutation that
/// exhausts its repair) is skipped, never sampled illegal.
#[must_use]
pub fn probe(
    config: &ProbeConfig,
    registry: &CardRegistry,
    snapshot: &FormatSnapshot,
) -> ReachabilityReport {
    let mut rng = DeterministicRng::new(config.seed);
    let mutator = Mutator::new(registry, snapshot);
    let definitions: BTreeMap<CardDefinitionId, CardDefinition> = registry
        .definitions()
        .map(|definition| (definition.id.clone(), definition.clone()))
        .collect();

    let mut decks: Vec<Genome> = Vec::new();
    for index in 0..config.decks {
        let basin = BASINS[index % BASINS.len()];
        let Some(start) = biased_random_deck(&mut rng, registry, snapshot, basin) else {
            continue;
        };
        let mut current = start.clone();
        decks.push(start);
        for _ in 0..config.walk_steps {
            let kind = MUTATION_KINDS[rng.next_usize(MUTATION_KINDS.len()).unwrap_or(0)];
            if let MutationOutcome::Applied { genome, .. } =
                mutator.mutate(&mut rng, kind, &current)
            {
                decks.push(genome.clone());
                current = genome;
            }
        }
    }

    let mut pace = Vec::with_capacity(decks.len());
    let mut control = Vec::with_capacity(decks.len());
    let mut mean_cost = Vec::with_capacity(decks.len());
    let mut pace_histogram = vec![0; config.bands.0];
    let mut control_histogram = vec![0; config.bands.1];
    let mut curve_histogram = vec![0; config.bands.2];
    let mut cells: BTreeSet<ArchiveKey> = BTreeSet::new();
    for genome in &decks {
        let measures = deck_measures(
            genome
                .counts()
                .iter()
                .filter_map(|(id, count)| definitions.get(id).map(|card| (card, *count))),
        );
        let descriptors = Descriptors::from_measures(&measures);
        pace.push(descriptors.pace);
        control.push(descriptors.control_density);
        mean_cost.push(descriptors.mean_cost);
        let key = descriptors.archive_key(config.bands);
        if let Some(slot) = pace_histogram.get_mut(usize::from(key.pace)) {
            *slot += 1;
        }
        if let Some(slot) = control_histogram.get_mut(usize::from(key.control)) {
            *slot += 1;
        }
        if let Some(slot) = curve_histogram.get_mut(usize::from(key.curve)) {
            *slot += 1;
        }
        cells.insert(key);
    }

    ReachabilityReport {
        samples: decks.len(),
        pace: DescriptorStats::of(&mut pace),
        control_density: DescriptorStats::of(&mut control),
        mean_cost: DescriptorStats::of(&mut mean_cost),
        bands: config.bands,
        pace_histogram,
        control_histogram,
        curve_histogram,
        occupied_cells: cells.len(),
        cells,
        total_cells: config.bands.0 * config.bands.1 * config.bands.2,
    }
}
