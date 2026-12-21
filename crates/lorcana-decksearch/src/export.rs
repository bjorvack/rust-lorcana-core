//! Exporting the archive: the archive JSON (descriptors, fitness,
//! genomes, metadata, config echo) and every elite as an arena-playable
//! decklist in the anchors fixture's shape — the same shape the eval
//! harness's anchor loader consumes, so exported elites load anywhere
//! anchors do.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use lorcana_core::schema::CardDefinitionId;

use crate::archive::{Archive, Cell};
use crate::genome::Genome;
use crate::search::{SearchConfig, SearchOutcome, SpreadReport, StrategySummary};
use lorcana_encoding::StrategyLabel;

/// The archive JSON's schema version. Version 2 bands the descriptors over
/// their measured ranges (`widen-decksearch-cells`); a version-1 archive's
/// keys mean something else, so `--init-archive` rejects it.
pub const ARCHIVE_SCHEMA: u32 = 2;

/// One elite's decklist entry, in the anchors fixture's card shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EliteCard {
    /// The card's definition ID.
    pub definition: String,
    /// How many copies the deck includes.
    pub count: u32,
}

/// One elite's exported decklist: the anchors fixture's file shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EliteFile {
    /// The deck's identity hash (SHA-256 over the sorted definition/count
    /// lines) — the file stem convention matches the anchors'.
    pub hash: String,
    /// A human-readable name naming the strategy, key, generation, and
    /// fitness.
    pub name: String,
    /// The deck's inks.
    pub inks: Vec<String>,
    /// The deck's definition counts.
    pub cards: Vec<EliteCard>,
}

/// One cell's exported record.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CellExport {
    /// The grid key's component bands.
    pub key: crate::descriptors::ArchiveKey,
    /// The cell's fitness (win rate plus any synergy shaping).
    pub fitness: f64,
    /// The backing game count.
    pub games: usize,
    /// The generation that produced the elite.
    pub generation: usize,
    /// The ink pair and strategy label (metadata, never keys).
    pub metadata: crate::archive::CellMetadata,
    /// The elite deck: definition ID -> copies.
    pub genome: BTreeMap<String, u32>,
}

/// The full archive export.
#[derive(Clone, Debug, Serialize)]
pub struct ArchiveExport {
    /// The export schema version.
    pub schema: u32,
    /// The search configuration echo.
    pub config: ConfigEcho,
    /// Generations completed by earlier chunks before this run (warm-start
    /// provenance). Omitted when zero, so a fresh run's archive JSON is
    /// unchanged by the warm-start feature.
    #[serde(skip_serializing_if = "is_zero")]
    pub generation_offset: usize,
    /// The archive's spread.
    pub spread: SpreadReport,
    /// The per-strategy breakdown.
    pub strategies: BTreeMap<String, StrategySummary>,
    /// Every occupied cell, in key order.
    pub cells: Vec<CellExport>,
}

/// The configuration echo (the run's provenance).
#[derive(Clone, Debug, Serialize)]
pub struct ConfigEcho {
    /// The run seed.
    pub seed: u64,
    /// Generations run.
    pub generations: usize,
    /// Children per generation.
    pub population: usize,
    /// Mirrored fitness games per opponent.
    pub games_per_opponent: usize,
    /// Fitness worker threads.
    pub threads: usize,
}

/// Exports the outcome as the archive JSON structure.
#[must_use]
pub fn archive_export(outcome: &SearchOutcome, config: &SearchConfig) -> ArchiveExport {
    let cells = outcome
        .archive
        .occupied()
        .map(|cell| CellExport {
            key: cell.key,
            fitness: cell.fitness,
            games: cell.games,
            generation: cell.generation,
            metadata: cell.metadata.clone(),
            genome: cell
                .genome
                .counts()
                .iter()
                .map(|(id, count)| (id.as_str().to_owned(), *count))
                .collect(),
        })
        .collect();
    ArchiveExport {
        schema: ARCHIVE_SCHEMA,
        generation_offset: config.generation_offset,
        config: ConfigEcho {
            seed: config.seed,
            generations: config.generations,
            population: config.population,
            games_per_opponent: config.games_per_opponent,
            threads: config.threads,
        },
        spread: outcome.spread.clone(),
        strategies: outcome
            .strategies
            .iter()
            .map(|(label, summary)| (label.as_str().to_owned(), summary.clone()))
            .collect(),
        cells,
    }
}

/// Serde predicate for omitting a zero offset.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
const fn is_zero(value: &usize) -> bool {
    *value == 0
}

/// A previous archive loaded as a warm start: its genomes (key order) and
/// the generation offset the next chunk continues from.
#[derive(Clone, Debug, PartialEq)]
pub struct WarmStart {
    /// The previous archive's elite genomes, in key order.
    pub genomes: Vec<Genome>,
    /// The previous archive's offset plus the generations it ran: the
    /// `generation_offset` for the chunk that resumes from it.
    pub next_generation_offset: usize,
}

#[derive(Deserialize)]
struct WarmFile {
    schema: u32,
    #[serde(default)]
    generation_offset: usize,
    config: WarmConfig,
    cells: Vec<WarmCell>,
}

#[derive(Deserialize)]
struct WarmConfig {
    generations: usize,
}

#[derive(Deserialize)]
struct WarmCell {
    genome: BTreeMap<String, u32>,
}

/// Loads a previous archive JSON as a warm start.
///
/// An absent file is `Ok(None)`: the caller initializes fresh, exactly as
/// without the flag. A file that exists but cannot be used (unreadable,
/// unparseable, wrong schema, bad definition ID) is an error, because
/// silently restarting from scratch would discard a chunk's work.
///
/// # Errors
///
/// Returns a diagnostic naming the file and the problem.
pub fn load_warm_start(path: &Path) -> Result<Option<WarmStart>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let file: WarmFile = serde_json::from_str(&text)
        .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
    if file.schema != ARCHIVE_SCHEMA {
        return Err(format!(
            "{}: archive schema {} is not the supported schema {ARCHIVE_SCHEMA}",
            path.display(),
            file.schema
        ));
    }
    let mut genomes = Vec::with_capacity(file.cells.len());
    for cell in file.cells {
        let mut counts = BTreeMap::new();
        for (definition, count) in cell.genome {
            let id = definition.parse::<CardDefinitionId>().map_err(|error| {
                format!("{}: invalid definition id {definition:?}: {error}", path.display())
            })?;
            counts.insert(id, count);
        }
        genomes.push(Genome::new(counts));
    }
    Ok(Some(WarmStart {
        genomes,
        next_generation_offset: file.generation_offset + file.config.generations,
    }))
}

/// Exports one elite as the anchors-fixture decklist shape. The ink
/// names use the schema's variant spelling (the anchors' convention).
#[must_use]
pub fn elite_file(cell: &Cell) -> EliteFile {
    EliteFile {
        hash: cell.genome.identity_hash(),
        name: format!(
            "decksearch {} {} gen{} fit{:.3}",
            cell.metadata.strategy.as_str(),
            cell.key,
            cell.generation,
            cell.fitness
        ),
        inks: cell.metadata.inks.iter().map(|ink| ink_name(*ink)).collect(),
        cards: cell
            .genome
            .counts()
            .iter()
            .map(|(id, count)| EliteCard { definition: id.as_str().to_owned(), count: *count })
            .collect(),
    }
}

/// The elite files for every occupied cell, in key order, named by the
/// identity hash (the anchors' file convention).
#[must_use]
pub fn elite_files(archive: &Archive) -> Vec<(String, EliteFile)> {
    archive.occupied().map(|cell| (cell.genome.identity_hash(), elite_file(cell))).collect()
}

/// The ink's serialized name.
fn ink_name(ink: lorcana_core::schema::Ink) -> String {
    match ink {
        lorcana_core::schema::Ink::Amber => "Amber".to_owned(),
        lorcana_core::schema::Ink::Amethyst => "Amethyst".to_owned(),
        lorcana_core::schema::Ink::Emerald => "Emerald".to_owned(),
        lorcana_core::schema::Ink::Ruby => "Ruby".to_owned(),
        lorcana_core::schema::Ink::Sapphire => "Sapphire".to_owned(),
        lorcana_core::schema::Ink::Steel => "Steel".to_owned(),
    }
}

/// The strategy label's report key (re-exported for the report writer).
#[must_use]
pub fn strategy_key(label: StrategyLabel) -> &'static str {
    label.as_str()
}
