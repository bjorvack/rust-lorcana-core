//! The mined synergy pairs as an optional fitness-shaping term (design
//! D7): decks whose cards participate in high-lift pairs receive the
//! configured bonus. An absent or hash-mismatched artifact leaves
//! fitness unshaped without error — the file is an *optional* input, and
//! the loader is silent about its absence.
//!
//! The artifact (`fixtures/synergy/pairs.json`, written by
//! `lorcana-cli mine-synergy`) carries a canonical content hash over the
//! line-oriented text format the miner's module docs define. This module
//! rebuilds that text from the parsed artifact and refuses to shape on a
//! mismatch, so a stale file can never silently shape a search.

use std::collections::BTreeMap;
use std::path::Path;

use lorcana_core::schema::CardDefinitionId;
use lorcana_core::sha256::sha256_hex;
use serde::Deserialize;

use crate::genome::Genome;

/// The shaping bonus a fully high-lift-covered deck gains (a fraction of
/// the win-rate scale fitness lives on). Bounded and small by design:
/// shaping nudges ties, it does not outweigh measured games.
pub const SHAPING_WEIGHT: f64 = 0.05;

/// The shaping outcome: shaped, silently absent, or present-but-unusable
/// (the caller may report the reason, but nothing errors).
#[derive(Clone, Debug, PartialEq)]
pub enum LoadOutcome {
    /// The artifact parsed, verified, and shapes fitness.
    Shaped(SynergyShaping),
    /// The file does not exist — fitness runs unshaped, silently.
    Absent,
    /// The file exists but is unusable (unparsable or hash mismatch) —
    /// fitness runs unshaped; the reason is informational.
    Unusable(String),
}

/// One parsed pair record.
#[derive(Clone, Debug, Deserialize)]
pub struct PairRecord {
    /// The lower definition ID of the pair.
    pub a: CardDefinitionId,
    /// The higher definition ID of the pair.
    pub b: CardDefinitionId,
    /// How many corpus decks contain both cards.
    pub count: usize,
    /// Lift over the corpus.
    pub lift: f64,
    /// Whether the miner's interaction graph predicts the pair
    /// (informational; excluded from the canonical content).
    pub graph_predicted: bool,
}

/// The parsed artifact (the miner's `pairs.json` shape).
#[derive(Clone, Debug, Deserialize)]
pub struct PairsArtifact {
    /// The artifact schema version.
    pub schema: u32,
    /// The corpus statistics.
    pub corpus: CorpusStats,
    /// The mining parameters.
    pub parameters: Parameters,
    /// The top pairs by count.
    pub pairs_by_count: Vec<PairRecord>,
    /// The top pairs by lift.
    pub pairs_by_lift: Vec<PairRecord>,
    /// The interaction-graph overlap summary (informational).
    pub interaction_graph: GraphSummary,
    /// SHA-256 over the canonical content text.
    pub content_sha256: String,
}

/// The corpus statistics block.
#[derive(Clone, Debug, Deserialize)]
pub struct CorpusStats {
    /// Deck-shaped payloads the scan returned.
    pub payloads_scanned: usize,
    /// Unique deduplicated decks that contributed.
    pub decks_mined: usize,
    /// Payloads that collapsed into an already-mined deck.
    pub decks_duplicated: usize,
    /// Payloads whose cards matched no definition.
    pub decks_without_matches: usize,
    /// Raw card names skipped, with skipped-instance counts.
    pub skipped_cards: BTreeMap<String, usize>,
    /// Total skipped card instances.
    pub skipped_card_instances: usize,
}

/// The mining parameters block.
#[derive(Clone, Debug, Deserialize)]
pub struct Parameters {
    /// The `--top` value.
    pub top: usize,
    /// The `--min-count` value.
    pub min_count: usize,
}

/// The interaction-graph summary block.
#[derive(Clone, Debug, Deserialize)]
pub struct GraphSummary {
    /// Listed pairs the graph predicts.
    pub predicted: usize,
    /// Listed pairs the graph does not predict.
    pub unpredicted: usize,
}

/// The shaping term built from a verified artifact: the high-lift pairs
/// (lift at or above [`lorcana_encoding::SYNERGY_HIGH_LIFT`]) fitness
/// bonuses flow through.
#[derive(Clone, Debug, PartialEq)]
pub struct SynergyShaping {
    high_lift_pairs: Vec<(CardDefinitionId, CardDefinitionId)>,
}

impl SynergyShaping {
    /// How many high-lift pairs the shaping term carries.
    #[must_use]
    pub fn high_lift_pair_count(&self) -> usize {
        self.high_lift_pairs.len()
    }

    /// The share of a deck's distinct definitions that participate in a
    /// high-lift pair whose partner is also in the deck, in `[0, 1]`.
    #[expect(
        clippy::cast_precision_loss,
        reason = "distinct-card counts convert to a float share at the scoring boundary"
    )]
    #[must_use]
    pub fn coverage(&self, genome: &Genome) -> f64 {
        let distinct = genome.counts().len();
        if distinct == 0 {
            return 0.0;
        }
        let mut covered = 0usize;
        for definition in genome.counts().keys() {
            let partnered = self.high_lift_pairs.iter().any(|(a, b)| {
                (a == definition && genome.counts().contains_key(b))
                    || (b == definition && genome.counts().contains_key(a))
            });
            if partnered {
                covered += 1;
            }
        }
        covered as f64 / distinct as f64
    }

    /// The shaped fitness: the measured win rate plus the shaping bonus,
    /// capped at 1.0 so shaping nudges ties without leaving the win-rate
    /// scale.
    #[must_use]
    pub fn shaped(&self, base: f64, genome: &Genome) -> f64 {
        (base + SHAPING_WEIGHT * self.coverage(genome)).min(1.0)
    }
}

/// Loads the pairs artifact as an optional shaping term.
///
/// # Errors
///
/// Never returns an error: absence, a parse failure, and a hash mismatch
/// all yield [`LoadOutcome::Absent`] or [`LoadOutcome::Unusable`] — the
/// spec requires an absent or hash-mismatched artifact to leave fitness
/// unshaped without error.
#[must_use]
pub fn load(path: &Path) -> Result<LoadOutcome, std::convert::Infallible> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(LoadOutcome::Absent);
    };
    let artifact: PairsArtifact = match serde_json::from_str(&text) {
        Ok(artifact) => artifact,
        Err(error) => return Ok(LoadOutcome::Unusable(format!("parse failed: {error}"))),
    };
    if artifact.schema != 1 {
        return Ok(LoadOutcome::Unusable(format!("unsupported schema {}", artifact.schema)));
    }
    let recorded = artifact.content_sha256.clone();
    match canonical_hash(&artifact) {
        Some(hash) if hash == recorded => {}
        Some(hash) => {
            return Ok(LoadOutcome::Unusable(format!(
                "content hash mismatch: artifact carries {recorded}, content hashes to {hash}"
            )));
        }
        None => return Ok(LoadOutcome::Unusable("content hash failed".to_owned())),
    }
    let mut high_lift_pairs: Vec<(CardDefinitionId, CardDefinitionId)> = artifact
        .pairs_by_count
        .iter()
        .chain(&artifact.pairs_by_lift)
        .filter(|pair| pair.lift >= lorcana_encoding::SYNERGY_HIGH_LIFT)
        .map(|pair| (pair.a.clone(), pair.b.clone()))
        .collect();
    high_lift_pairs.sort();
    high_lift_pairs.dedup();
    Ok(LoadOutcome::Shaped(SynergyShaping { high_lift_pairs }))
}

/// Rebuilds the canonical content text from the parsed artifact (the
/// miner's module docs define the format; the interaction-graph fields
/// are informational and excluded).
#[must_use]
pub fn canonical_text(artifact: &PairsArtifact) -> String {
    use std::fmt::Write as _;

    let mut text = String::new();
    let _ = writeln!(text, "lorcana-synergy-v1");
    let _ = writeln!(text, "min_count {}", artifact.parameters.min_count);
    let _ = writeln!(text, "top {}", artifact.parameters.top);
    let _ = writeln!(text, "decks_mined {}", artifact.corpus.decks_mined);
    let _ = writeln!(text, "decks_duplicated {}", artifact.corpus.decks_duplicated);
    let _ = writeln!(text, "decks_without_matches {}", artifact.corpus.decks_without_matches);
    let _ = writeln!(text, "skipped_instances {}", artifact.corpus.skipped_card_instances);
    for (name, count) in &artifact.corpus.skipped_cards {
        let _ = writeln!(text, "skipped {name} {count}");
    }
    for pair in &artifact.pairs_by_count {
        let _ =
            writeln!(text, "pairs_by_count {} {} {} {:.6}", pair.a, pair.b, pair.count, pair.lift);
    }
    for pair in &artifact.pairs_by_lift {
        let _ =
            writeln!(text, "pairs_by_lift {} {} {} {:.6}", pair.a, pair.b, pair.count, pair.lift);
    }
    text
}

/// The SHA-256 over [`canonical_text`]; `None` when hashing fails (a
/// bounded in-memory string, so effectively never).
#[must_use]
pub fn canonical_hash(artifact: &PairsArtifact) -> Option<String> {
    sha256_hex(canonical_text(artifact).as_bytes()).ok()
}
