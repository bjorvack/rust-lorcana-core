//! `mine-synergy`: pairwise card co-occurrence mining over the sibling
//! inkdecks cache (openspec `add-search-and-deck-methodology`, capability
//! `synergy-priors`, design D7).
//!
//! The miner reuses the anchors change's [`crate::cache_scan`] helper to
//! extract deck-shaped payloads, matches card names to registry definitions
//! through the same normalized full-name matching the anchors importer
//! uses, and computes pairwise co-occurrence counts and lift over the
//! deduplicated corpus. Output is the committed
//! `fixtures/synergy/pairs.json` artifact: the top pairs by count and by
//! lift, keyed by definition IDs, with corpus stats and a canonical
//! content hash.
//!
//! Determinism: mining is a pure function of the corpus and the registry.
//! Every collection is ordered (`BTreeMap`, stable sorts over sorted
//! iteration), ties break by definition-ID order, and the artifact
//! serializes with fixed field order, so a re-run over an unchanged cache
//! is byte-identical.
//!
//! Canonical content hash: SHA-256 over the artifact's *operative* content
//! rendered as line-oriented canonical text (the format both the miner and
//! the deck-search consumer rebuild from parsed values; the interaction-
//! graph annotations are informational and intentionally excluded):
//!
//! ```text
//! lorcana-synergy-v1
//! min_count <n>
//! top <k>
//! decks_mined <n>
//! decks_duplicated <n>
//! decks_without_matches <n>
//! skipped_instances <n>
//! skipped <name> <count>          (per entry, sorted by name)
//! pairs_by_count <a> <b> <count> <lift:.6>
//! pairs_by_lift <a> <b> <count> <lift:.6>
//! ```
//!
//! The deck search rebuilds this text from the parsed artifact and leaves
//! fitness unshaped when the hash does not match.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::sha256::sha256_hex;

use crate::cache_scan::{self, DeckPayload};
use crate::import_anchors::normalize_name;

/// The artifact's schema version.
pub(crate) const ARTIFACT_SCHEMA: u32 = 1;

/// The default number of pairs listed in each of the two output lists.
pub(crate) const DEFAULT_TOP: usize = 40;

/// The default minimum co-occurrence count for a pair to be listed.
///
/// Lift is noisy at count 1 (one deck containing both cards can reach the
/// maximum lift), so the default filters single-deck pairs out;
/// `--min-count 1` restores them.
pub(crate) const DEFAULT_MIN_COUNT: usize = 2;

/// The parsed command-line options.
pub(crate) struct Options {
    cache_dir: PathBuf,
    top: usize,
    min_count: usize,
    out: PathBuf,
}

/// One mined card pair.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct MinedPair {
    /// The lower definition ID of the pair (pair keys are unordered; this
    /// is the lexicographically smaller ID).
    pub a: CardDefinitionId,
    /// The higher definition ID of the pair.
    pub b: CardDefinitionId,
    /// How many deduplicated corpus decks contain both cards.
    pub count: usize,
    /// Lift `P(a∧b) / (P(a)·P(b))` over the mined decks; 1.0 is
    /// independence, above 1.0 is co-occurrence beyond chance.
    pub lift: f64,
    /// Whether the computed interaction graph predicts this pair
    /// (informational; see [`InteractionGraph`]).
    pub graph_predicted: bool,
}

/// The mined corpus statistics, including the unknown-card skip counts
/// the spec requires.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct CorpusStats {
    /// Deck-shaped payloads the scan returned.
    pub payloads_scanned: usize,
    /// Unique deduplicated decks that contributed at least one matched
    /// card.
    pub decks_mined: usize,
    /// Payloads that collapsed into an already-mined deck (the same deck
    /// found twice, a deck file plus an embedded copy).
    pub decks_duplicated: usize,
    /// Payloads whose cards matched no registry definition.
    pub decks_without_matches: usize,
    /// Raw card names skipped because no definition matches, with the
    /// number of skipped instances (copies) each.
    pub skipped_cards: BTreeMap<String, usize>,
    /// Total skipped card instances across the corpus.
    pub skipped_card_instances: usize,
}

/// The mining parameters the artifact was produced with.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Parameters {
    /// The `--top` value: how many pairs each output list carries.
    pub top: usize,
    /// The `--min-count` value: the co-occurrence floor for listing.
    pub min_count: usize,
}

/// The informational interaction-graph overlap summary over the listed
/// pairs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct GraphSummary {
    /// Listed pairs the interaction graph predicts.
    pub predicted: usize,
    /// Listed pairs the interaction graph does not predict.
    pub unpredicted: usize,
}

/// The serialized artifact shape (`fixtures/synergy/pairs.json`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct SynergyArtifact {
    /// The artifact schema version.
    pub schema: u32,
    /// The mined corpus statistics.
    pub corpus: CorpusStats,
    /// The mining parameters.
    pub parameters: Parameters,
    /// The top pairs by co-occurrence count (count descending, then
    /// definition-ID order), capped at `parameters.top`.
    pub pairs_by_count: Vec<MinedPair>,
    /// The top pairs by lift (lift descending, then count descending,
    /// then definition-ID order), capped at `parameters.top`.
    pub pairs_by_lift: Vec<MinedPair>,
    /// The interaction-graph overlap summary over the listed pairs.
    pub interaction_graph: GraphSummary,
    /// SHA-256 over the canonical content text (see the module docs).
    pub content_sha256: String,
}

/// Parses `mine-synergy` arguments and runs the miner.
///
/// # Errors
///
/// Returns an error message when an argument is malformed, the catalog or
/// cache cannot be loaded, or the artifact cannot be written.
pub(crate) fn command(cards_dir: &Path, args: &[String]) -> Result<i32, String> {
    let mut options = Options {
        cache_dir: default_cache_dir(),
        top: DEFAULT_TOP,
        min_count: DEFAULT_MIN_COUNT,
        out: repo_root().join("fixtures").join("synergy"),
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--cache-dir" => {
                index += 1;
                let value = args.get(index).ok_or("--cache-dir requires a path")?;
                options.cache_dir = PathBuf::from(value);
            }
            "--top" => {
                index += 1;
                let value = args.get(index).ok_or("--top requires a number")?;
                options.top = value
                    .parse()
                    .map_err(|_| format!("--top expects a number, found {value:?}"))?;
            }
            "--min-count" => {
                index += 1;
                let value = args.get(index).ok_or("--min-count requires a number")?;
                options.min_count = value
                    .parse()
                    .map_err(|_| format!("--min-count expects a number, found {value:?}"))?;
            }
            "--out" => {
                index += 1;
                let value = args.get(index).ok_or("--out requires a path")?;
                options.out = PathBuf::from(value);
            }
            other => return Err(format!("unknown mine-synergy argument {other:?}")),
        }
        index += 1;
    }
    run(&options, cards_dir)?;
    Ok(0)
}

/// The sibling project's inkdecks cache, one level above this repo (the
/// anchors importer's default, same one-way discipline).
fn default_cache_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("lorcana-deck-builder")
        .join(".data-cache")
        .join("inkdecks")
}

/// This repository's root, for the fixture defaults.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// Runs one mining pass: scan, match, mine, write, report.
///
/// # Errors
///
/// Returns an error message when the catalog or cache cannot be read, or
/// the artifact cannot be written.
fn run(options: &Options, cards_dir: &Path) -> Result<(), String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let names = crate::import_anchors::name_index(&registry)?;
    let payloads = cache_scan::scan(&options.cache_dir)?;
    let artifact = mine(&payloads, &names, &registry, options.top, options.min_count);

    std::fs::create_dir_all(&options.out)
        .map_err(|error| format!("cannot create {}: {error}", options.out.display()))?;
    let out_path = options.out.join("pairs.json");
    let mut json = serde_json::to_string_pretty(&artifact)
        .map_err(|error| format!("artifact serialization failed: {error}"))?;
    json.push('\n');
    std::fs::write(&out_path, json)
        .map_err(|error| format!("cannot write {}: {error}", out_path.display()))?;

    println!(
        "mine-synergy: {} payload(s) scanned, {} deck(s) mined ({} duplicated, {} without \
         matches), {} skipped card instance(s) -> {}",
        artifact.corpus.payloads_scanned,
        artifact.corpus.decks_mined,
        artifact.corpus.decks_duplicated,
        artifact.corpus.decks_without_matches,
        artifact.corpus.skipped_card_instances,
        out_path.display()
    );
    println!("top pairs by lift (of {} listed):", artifact.pairs_by_lift.len());
    for pair in artifact.pairs_by_lift.iter().take(10) {
        println!(
            "  {:>7.3}  {} x {} (count {}){}",
            pair.lift,
            pair.a,
            full_name_of(&registry, &pair.b),
            pair.count,
            if pair.graph_predicted { " [graph-predicted]" } else { "" }
        );
    }
    println!(
        "interaction-graph overlap: {} predicted, {} unpredicted of {} listed pair(s)",
        artifact.interaction_graph.predicted,
        artifact.interaction_graph.unpredicted,
        artifact.interaction_graph.predicted + artifact.interaction_graph.unpredicted
    );
    Ok(())
}

/// The definition's full name, or the ID when it does not resolve (never
/// happens for mined pairs, which are definition-ID keyed).
fn full_name_of(registry: &CardRegistry, id: &CardDefinitionId) -> String {
    registry.definition(id).map_or_else(|| id.to_string(), CardDefinition::full_name)
}

/// Mines the corpus: match, deduplicate, count pairs, lift, list, hash.
///
/// Deduplication key: the anchors importer's identity hash over the
/// matched `definition count` lines, so the same deck found twice (a deck
/// file and an embedded copy) counts once. A payload whose cards match no
/// definition contributes no pairs; its raw names are counted as skipped.
/// Matched decks contribute pairs regardless of legality — mining is
/// statistical, and a deck missing one card's definition still counts the
/// pairs its known cards form.
#[must_use]
pub(crate) fn mine(
    payloads: &[DeckPayload],
    names: &BTreeMap<String, CardDefinitionId>,
    registry: &CardRegistry,
    top: usize,
    min_count: usize,
) -> SynergyArtifact {
    let graph = InteractionGraph::build(registry);
    let (mined, skipped_cards, skipped_instances, decks_without_matches, decks_duplicated) =
        match_payloads(payloads, names);
    let decks_mined = mined.len();
    let mut presence: BTreeMap<&CardDefinitionId, usize> = BTreeMap::new();
    let mut pair_counts: BTreeMap<(&CardDefinitionId, &CardDefinitionId), usize> = BTreeMap::new();
    for cards in mined.values() {
        for definition in cards.keys() {
            *presence.entry(definition).or_default() += 1;
        }
        let ids: Vec<&CardDefinitionId> = cards.keys().collect();
        for (a_index, a) in ids.iter().enumerate() {
            for b in &ids[a_index + 1..] {
                // `cards` is a BTreeMap, so the ids slice is sorted and
                // a < b by definition ID already.
                *pair_counts.entry((*a, *b)).or_default() += 1;
            }
        }
    }

    let listed: Vec<MinedPair> = pair_counts
        .iter()
        .filter(|(_, &count)| count >= min_count)
        .map(|(pair, &count)| MinedPair {
            a: pair.0.clone(),
            b: pair.1.clone(),
            count,
            lift: lift(
                count,
                presence.get(pair.0).copied().unwrap_or(0),
                presence.get(pair.1).copied().unwrap_or(0),
                decks_mined,
            ),
            graph_predicted: graph.predicts(pair.0, pair.1),
        })
        .collect();
    // Stable sorts over the pair map's (a, b)-sorted iteration: ties keep
    // definition-ID order.
    let mut by_count = listed.clone();
    by_count.sort_by_key(|pair| std::cmp::Reverse(pair.count));
    let mut by_lift = listed;
    by_lift.sort_by(|left, right| {
        right
            .lift
            .partial_cmp(&left.lift)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| right.count.cmp(&left.count))
    });

    // The summary counts unique listed pairs: the two lists overlap, and
    // a pair in both must count once.
    let mut predicted = 0usize;
    let mut unpredicted = 0usize;
    let mut counted: BTreeMap<(&CardDefinitionId, &CardDefinitionId), bool> = BTreeMap::new();
    for (pair, flag) in
        by_count.iter().chain(&by_lift).map(|pair| ((&pair.a, &pair.b), pair.graph_predicted))
    {
        match counted.entry(pair) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(flag);
                if flag {
                    predicted += 1;
                } else {
                    unpredicted += 1;
                }
            }
            std::collections::btree_map::Entry::Occupied(_) => {}
        }
    }
    let interaction_graph = GraphSummary { predicted, unpredicted };
    let mut artifact = SynergyArtifact {
        schema: ARTIFACT_SCHEMA,
        corpus: CorpusStats {
            payloads_scanned: payloads.len(),
            decks_mined,
            decks_duplicated,
            decks_without_matches,
            skipped_cards,
            skipped_card_instances: skipped_instances,
        },
        parameters: Parameters { top, min_count },
        pairs_by_count: by_count.into_iter().take(top).collect(),
        pairs_by_lift: by_lift.into_iter().take(top).collect(),
        interaction_graph,
        content_sha256: String::new(),
    };
    artifact.content_sha256 = canonical_hash(&artifact);
    artifact
}

/// Matches every payload against the registry's name index and
/// deduplicates the matched decks by their identity hash. Returns the
/// mined decks (identity hash -> definition counts) plus the corpus
/// stats: per-name skipped-instance counts, the total skipped instances,
/// the payloads without matches, and the payloads that collapsed into an
/// already-mined deck.
type MinedDecks = BTreeMap<String, BTreeMap<CardDefinitionId, u32>>;

fn match_payloads(
    payloads: &[DeckPayload],
    names: &BTreeMap<String, CardDefinitionId>,
) -> (MinedDecks, BTreeMap<String, usize>, usize, usize, usize) {
    let mut skipped_cards: BTreeMap<String, usize> = BTreeMap::new();
    let mut skipped_instances = 0usize;
    let mut decks_without_matches = 0usize;
    let mut decks_duplicated = 0usize;
    let mut mined: MinedDecks = BTreeMap::new();
    for payload in payloads {
        let mut matched: BTreeMap<CardDefinitionId, u32> = BTreeMap::new();
        for raw in &payload.cards {
            let Some(definition_id) = names.get(&normalize_name(&raw.name)) else {
                let count = usize::try_from(raw.count).unwrap_or(0);
                *skipped_cards.entry(raw.name.clone()).or_default() += count;
                skipped_instances += count;
                continue;
            };
            *matched.entry(definition_id.clone()).or_insert(0) += raw.count;
        }
        if matched.is_empty() {
            decks_without_matches += 1;
            continue;
        }
        if mined.insert(identity_hash(&matched), matched).is_some() {
            decks_duplicated += 1;
        }
    }
    (mined, skipped_cards, skipped_instances, decks_without_matches, decks_duplicated)
}

/// Lift `P(a∧b) / (P(a)·P(b))` over `decks` decks; 0.0 when the corpus is
/// empty or a card is absent (an absent card forms no pairs, so the guard
/// is defensive).
#[expect(
    clippy::cast_precision_loss,
    reason = "deck and pair counts are small integers; f64 represents them exactly"
)]
fn lift(pair_count: usize, a_count: usize, b_count: usize, decks: usize) -> f64 {
    if decks == 0 || a_count == 0 || b_count == 0 {
        return 0.0;
    }
    let decks = decks as f64;
    (pair_count as f64 / decks) / ((a_count as f64 / decks) * (b_count as f64 / decks))
}

/// The identity hash: SHA-256 over the sorted `definition count` lines
/// (the anchors importer's deck identity, reused as the dedupe key).
fn identity_hash(cards: &BTreeMap<CardDefinitionId, u32>) -> String {
    let mut content = String::new();
    for (definition, count) in cards {
        content.push_str(definition.as_str());
        content.push(' ');
        content.push_str(&count.to_string());
        content.push('\n');
    }
    // The input is a bounded in-memory string, so hashing cannot fail in
    // practice; the empty fallback cannot collide with a real deck (real
    // decks carry at least one card).
    sha256_hex(content.as_bytes()).unwrap_or_default()
}

/// The artifact's canonical content text (the module docs carry the
/// format). The deck-search consumer rebuilds this text from the parsed
/// artifact and leaves fitness unshaped when the hash does not match.
#[must_use]
pub(crate) fn canonical_text(artifact: &SynergyArtifact) -> String {
    use std::fmt::Write as _;

    // `write!` into a `String` is infallible; the `let _ =` keeps the
    // append pattern clippy-clean without unwraps.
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

/// The canonical content hash over [`canonical_text`].
#[must_use]
pub(crate) fn canonical_hash(artifact: &SynergyArtifact) -> String {
    // The input is a bounded in-memory string; see `identity_hash`.
    sha256_hex(canonical_text(artifact).as_bytes()).unwrap_or_default()
}

/// The coarse card kinds the interaction graph distinguishes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TargetKind {
    /// A character.
    Character,
    /// A song (an action with `song: true`).
    Song,
    /// Anything else (non-song actions, items, locations).
    Other,
}

/// How broadly a definition reacts, from its typed features.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Reaction {
    /// Reacts to cards of any kind being played or discarded.
    AnyCard,
    /// Reacts to characters (banished, quested, damaged, challenged,
    /// readied).
    Character,
    /// Reacts to songs being played or sung.
    Song,
}

/// The computed interaction graph (design D7's informational cross-check).
///
/// Edges come from typed features only — the vocabulary families
/// [`lorcana_encoding::definition_families`] walks out of the AST, never
/// rules text. A definition *reacts to* the card kinds its triggers and
/// keywords reference:
///
/// - play/discard triggers (`CardPlayed`, `CardDiscarded`) reach any card;
/// - character-event triggers (banished, quested, damaged, challenged,
///   readied, damage removed) reach characters;
/// - `Singer` reaches songs (a singer enables playing them);
/// - `Support` reaches characters (its quest targets them).
///
/// Deliberately coarse and conservative: it predicts archetype-level
/// reactivity, not named-card references. A high-lift pair it does not
/// predict is a finding, not an error — the summary exists to make the
/// graph's coverage against real human decks measurable.
struct InteractionGraph {
    /// Definition ID -> the reactions it expresses.
    reactions: BTreeMap<CardDefinitionId, Vec<Reaction>>,
    /// Definition ID -> its coarse kind.
    kinds: BTreeMap<CardDefinitionId, TargetKind>,
}

impl InteractionGraph {
    /// Builds the graph over the registry's definitions.
    fn build(registry: &CardRegistry) -> Self {
        let mut reactions = BTreeMap::new();
        let mut kinds = BTreeMap::new();
        for definition in registry.definitions() {
            let families = lorcana_encoding::definition_families(definition);
            let mut own: Vec<Reaction> = Vec::new();
            for trigger in &families.trigger_kinds {
                match trigger.as_str() {
                    "CardPlayed" | "CardDiscarded" => own.push(Reaction::AnyCard),
                    "CharacterBanished"
                    | "CharacterBanishedInChallenge"
                    | "CharacterQuested"
                    | "CharacterDamaged"
                    | "ChallengeDeclared"
                    | "ObjectReadied"
                    | "DamageRemoved" => own.push(Reaction::Character),
                    _ => {}
                }
            }
            if families.keywords.contains("Singer") {
                own.push(Reaction::Song);
            }
            if families.keywords.contains("Support") {
                own.push(Reaction::Character);
            }
            own.sort();
            own.dedup();
            reactions.insert(definition.id.clone(), own);
            kinds.insert(definition.id.clone(), Self::kind_of(definition));
        }
        Self { reactions, kinds }
    }

    /// The definition's coarse kind.
    fn kind_of(definition: &CardDefinition) -> TargetKind {
        match &definition.kind {
            CardKind::Character { .. } => TargetKind::Character,
            CardKind::Action { song: true } => TargetKind::Song,
            CardKind::Action { song: false } | CardKind::Item | CardKind::Location { .. } => {
                TargetKind::Other
            }
        }
    }

    /// Whether the graph predicts the pair: either side reacts to the
    /// kind the other side is.
    fn predicts(&self, a: &CardDefinitionId, b: &CardDefinitionId) -> bool {
        self.reaction_reaches(a, b) || self.reaction_reaches(b, a)
    }

    /// Whether `reactor`'s reactions reach `target`'s kind.
    fn reaction_reaches(&self, reactor: &CardDefinitionId, target: &CardDefinitionId) -> bool {
        let Some(reactions) = self.reactions.get(reactor) else { return false };
        let Some(kind) = self.kinds.get(target) else { return false };
        reactions.iter().any(|reaction| match reaction {
            Reaction::AnyCard => true,
            Reaction::Character => *kind == TargetKind::Character,
            Reaction::Song => *kind == TargetKind::Song,
        })
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    /// The committed catalog the CLI loads (the anchors importer's
    /// registry path, lenient over every per-set printings file).
    fn registry() -> CardRegistry {
        let (registry, _) = crate::load_catalog(&crate::default_cards_dir()).expect("catalog");
        registry
    }

    fn payload(name: &str, cards: &[(&str, u32)]) -> DeckPayload {
        DeckPayload {
            cache_path: format!("decks/{name}.json"),
            name: name.to_owned(),
            id: None,
            cards: cards
                .iter()
                .map(|(card, count)| cache_scan::RawCard {
                    name: (*card).to_owned(),
                    count: *count,
                })
                .collect(),
        }
    }

    /// A three-deck corpus of real catalog names: deck one carries the
    /// Chief Bogo reactive character (a `CardPlayed` trigger) with two
    /// songs; deck two shares one song and one other card; deck three
    /// shares neither song.
    fn corpus() -> Vec<DeckPayload> {
        vec![
            payload(
                "alpha",
                &[
                    ("Chief Bogo - Respected Officer", 4),
                    ("Be Prepared", 4),
                    ("A Whole New World", 2),
                    ("Nonexistent Card", 1),
                ],
            ),
            payload("beta", &[("Be Prepared", 3), ("A Whole New World", 2), ("Smash", 4)]),
            payload("gamma", &[("Chief Bogo - Respected Officer", 2), ("Smash", 2)]),
        ]
    }

    fn mine_corpus(
        payloads: &[DeckPayload],
    ) -> (SynergyArtifact, BTreeMap<String, CardDefinitionId>, CardRegistry) {
        let registry = registry();
        let names = crate::import_anchors::name_index(&registry).expect("name index");
        (mine(payloads, &names, &registry, DEFAULT_TOP, 1), names, registry)
    }

    fn find_pair<'a>(artifact: &'a SynergyArtifact, id: &str) -> Option<&'a MinedPair> {
        let matches = |pair: &'a MinedPair| pair.a.as_str() == id || pair.b.as_str() == id;
        artifact
            .pairs_by_count
            .iter()
            .find(|pair| matches(pair))
            .or_else(|| artifact.pairs_by_lift.iter().find(|pair| matches(pair)))
    }

    #[test]
    fn mining_is_deterministic_for_a_corpus() {
        let (first, _, _) = mine_corpus(&corpus());
        let (second, _, _) = mine_corpus(&corpus());
        assert_eq!(first, second);
    }

    #[test]
    fn re_mining_serializes_byte_identically() {
        let (first, _, _) = mine_corpus(&corpus());
        let (second, _, _) = mine_corpus(&corpus());
        let first_json = serde_json::to_string_pretty(&first).expect("serialize");
        let second_json = serde_json::to_string_pretty(&second).expect("serialize");
        assert_eq!(first_json, second_json);
    }

    #[test]
    fn unknown_cards_are_skipped_and_counted() {
        let (artifact, names, registry) = mine_corpus(&corpus());
        assert_eq!(artifact.corpus.skipped_cards.get("Nonexistent Card"), Some(&1));
        assert_eq!(artifact.corpus.skipped_card_instances, 1);
        // The skipped card contributes no pairs and the deck still mines.
        let bogo =
            names.get(&normalize_name("Chief Bogo - Respected Officer")).expect("bogo resolves");
        let bogo_pairs = artifact
            .pairs_by_count
            .iter()
            .filter(|pair| &pair.a == bogo || &pair.b == bogo)
            .count();
        assert!(bogo_pairs > 0, "the matched cards still form pairs");
        for pair in artifact.pairs_by_count.iter().chain(&artifact.pairs_by_lift) {
            assert!(registry.definition(&pair.a).is_some(), "{} unknown", pair.a);
            assert!(registry.definition(&pair.b).is_some(), "{} unknown", pair.b);
        }
    }

    #[test]
    fn duplicated_decks_count_once() {
        let mut payloads = corpus();
        payloads.push(payload(
            "alpha-embed",
            &[
                ("Chief Bogo - Respected Officer", 4),
                ("Be Prepared", 4),
                ("A Whole New World", 2),
                ("Nonexistent Card", 1),
            ],
        ));
        let (artifact, _, _) = mine_corpus(&payloads);
        assert_eq!(artifact.corpus.decks_duplicated, 1);
        assert_eq!(artifact.corpus.decks_mined, 3);
        // A pair shared by alpha and beta counts once, not twice.
        let be_prepared_pair = find_pair(&artifact, "be-prepared").expect("be-prepared mined");
        assert!(be_prepared_pair.count <= 2, "{}", be_prepared_pair.count);
    }

    #[test]
    fn lift_matches_the_hand_computation() {
        // Aladdin (alpha, gamma = 2/3) x Smash (beta, gamma = 2/3),
        // together in gamma only (1/3): lift = (1/3) / ((2/3)*(2/3)).
        let (artifact, _, _) = mine_corpus(&corpus());
        let smash = find_pair(&artifact, "smash").expect("smash mined");
        assert_eq!(smash.count, 1);
        let expected = (1.0 / 3.0) / ((2.0 / 3.0) * (2.0 / 3.0));
        assert!((smash.lift - expected).abs() < 1e-9, "{}", smash.lift);
    }

    #[test]
    fn min_count_filters_the_listing() {
        let registry = registry();
        let names = crate::import_anchors::name_index(&registry).expect("name index");
        let artifact = mine(&corpus(), &names, &registry, DEFAULT_TOP, 2);
        for pair in artifact.pairs_by_count.iter().chain(&artifact.pairs_by_lift) {
            assert!(pair.count >= 2, "{pair:?}");
        }
    }

    #[test]
    fn top_caps_each_list() {
        let registry = registry();
        let names = crate::import_anchors::name_index(&registry).expect("name index");
        let artifact = mine(&corpus(), &names, &registry, 1, 1);
        assert!(artifact.pairs_by_count.len() <= 1);
        assert!(artifact.pairs_by_lift.len() <= 1);
    }

    #[test]
    fn the_interaction_graph_flags_reactive_pairs() {
        // Chief Bogo - Respected Officer carries a CardPlayed trigger, so
        // its pairs are predicted; a pair between two non-reactive cards
        // is not.
        let (artifact, _, _) = mine_corpus(&corpus());
        let bogo_pair = find_pair(&artifact, "chief-bogo-respected-officer").expect("bogo mined");
        assert!(bogo_pair.graph_predicted, "{bogo_pair:?}");
        assert!(
            artifact.interaction_graph.unpredicted > 0,
            "the summary counts unpredicted pairs too"
        );
    }

    #[test]
    fn the_canonical_hash_covers_the_operative_content() {
        let (artifact, _, _) = mine_corpus(&corpus());
        assert_eq!(artifact.content_sha256, canonical_hash(&artifact));
        // A changed corpus changes the hash.
        let (other, _, _) = mine_corpus(&payloads_without_beta());
        assert_ne!(artifact.content_sha256, other.content_sha256);
    }

    fn payloads_without_beta() -> Vec<DeckPayload> {
        corpus().into_iter().filter(|payload| payload.name != "beta").collect()
    }

    #[test]
    fn a_payload_without_matches_is_counted() {
        let payloads = vec![payload("empty", &[("Nonexistent Card", 2)])];
        let (artifact, _, _) = mine_corpus(&payloads);
        assert_eq!(artifact.corpus.decks_without_matches, 1);
        assert_eq!(artifact.corpus.decks_mined, 0);
        assert_eq!(artifact.pairs_by_count.len(), 0);
        assert_eq!(artifact.pairs_by_lift.len(), 0);
    }
}
