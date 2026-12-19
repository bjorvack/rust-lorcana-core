//! The tournament-anchor importer: the sibling inkdecks cache in,
//! committed eval anchors out (openspec `add-tournament-anchor-eval`).
//!
//! Every deck-shaped payload the [`crate::cache_scan`] finds is
//! name-matched against the registry (normalized full printed names,
//! design D2), validated through `FormatRules::standard()` plus the
//! committed format snapshot (D3), deduplicated by the SHA-256 of its
//! sorted definition/count list (D4), and written as `<hash>.json` under
//! the output directory with an `anchors.json` index. Every rejected deck
//! lands in `rejections.json` with its reason class, the offending names
//! or diagnostics, and its source metadata. Re-running over an unchanged
//! cache rewrites byte-identical files (D1): the outputs carry no
//! wall-clock data.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lorcana_cards::legality::{DeckEntry, DeckList, FormatRules, FormatSnapshot};
use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinitionId, Ink};
use lorcana_core::sha256::sha256_hex;
use serde::Serialize;

use crate::cache_scan::{self, DeckPayload};

/// One anchor's provenance: where the deck came from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct AnchorSource {
    /// The cache file the deck came from, relative to the cache root.
    cache_path: String,
    /// The inkdecks deck id, when the payload carried one.
    #[serde(skip_serializing_if = "Option::is_none")]
    deck_id: Option<String>,
    /// The tournament the decklist entry belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    tournament: Option<String>,
    /// The tournament's date (`YYYY-MM-DD`).
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    /// The player who piloted the deck.
    #[serde(skip_serializing_if = "Option::is_none")]
    player: Option<String>,
    /// The deck's final placement in the tournament.
    #[serde(skip_serializing_if = "Option::is_none")]
    placement: Option<u32>,
    /// The deck's archetype as the source classified it.
    #[serde(skip_serializing_if = "Option::is_none")]
    archetype: Option<String>,
}

/// One card of a written anchor: the identity-level definition and its
/// copy count.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct AnchorCard {
    /// The definition's stable full-name slug.
    definition: CardDefinitionId,
    /// How many copies the deck includes.
    count: u32,
}

/// The written `<hash>.json` anchor file.
#[derive(Debug, Serialize)]
struct AnchorFile {
    /// The identity hash: SHA-256 over the sorted definition/count list.
    hash: String,
    /// The source deck's name (the first source's, in sorted order).
    name: String,
    /// The deck's inks, sorted.
    inks: Vec<Ink>,
    /// The identity-level deck, sorted by definition id.
    cards: Vec<AnchorCard>,
    /// Every source that produced this deck, sorted.
    sources: Vec<AnchorSource>,
}

/// The legality snapshot the import validated under, recorded in both
/// output files.
#[derive(Debug, Serialize)]
struct SnapshotIdentity {
    /// The format name, such as `infinity`.
    format: String,
    /// The snapshot's content hash.
    content_sha256: String,
}

/// One index entry of `anchors.json`.
#[derive(Debug, Serialize)]
struct IndexAnchor {
    /// The identity hash.
    hash: String,
    /// The source deck's name.
    name: String,
    /// Total card count (the sum of the copy counts).
    total_cards: u32,
    /// Distinct definitions.
    distinct_cards: usize,
    /// Every source that produced this deck.
    sources: Vec<AnchorSource>,
}

/// Corpus statistics over the imported anchors.
#[derive(Debug, Serialize)]
struct CorpusStats {
    /// How many anchors the import produced.
    anchors: usize,
    /// How many source decks were scanned in total.
    sources: usize,
    /// The smallest imported deck's card count.
    minimum_deck_size: u32,
    /// The largest imported deck's card count.
    maximum_deck_size: u32,
}

/// The committed `anchors.json` index.
#[derive(Debug, Serialize)]
struct AnchorIndex {
    /// The legality snapshot the import validated under.
    snapshot: SnapshotIdentity,
    /// Corpus statistics.
    corpus: CorpusStats,
    /// Every anchor, sorted by hash.
    anchors: Vec<IndexAnchor>,
}

/// Why a candidate deck was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum RejectionReason {
    /// At least one card name matched no registered definition.
    Unmatched,
    /// The deck failed `FormatRules` validation.
    Legality,
}

/// One rejected deck in `rejections.json`.
#[derive(Debug, Serialize)]
struct Rejection {
    /// Why the deck was rejected.
    reason: RejectionReason,
    /// The source deck's name.
    deck_name: String,
    /// The cache file the deck came from, relative to the cache root.
    cache_path: String,
    /// The tournament the decklist entry belongs to, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    tournament: Option<String>,
    /// The tournament's date, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    /// The player who piloted the deck, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    player: Option<String>,
    /// The names that matched no registered definition.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unmatched: Vec<String>,
    /// The rendered deck-legality diagnostics.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    diagnostics: Vec<String>,
}

/// The committed `rejections.json` report.
#[derive(Debug, Serialize)]
struct RejectionReport {
    /// The legality snapshot the import validated under.
    snapshot: SnapshotIdentity,
    /// Every rejected deck, sorted by source.
    rejections: Vec<Rejection>,
}

/// An imported, deduplicated deck awaiting its file write.
struct Imported {
    hash: String,
    name: String,
    inks: BTreeSet<Ink>,
    cards: BTreeMap<CardDefinitionId, u32>,
    sources: Vec<AnchorSource>,
}

/// The parsed command-line options.
struct Options {
    cache_dir: PathBuf,
    snapshot: PathBuf,
    out: PathBuf,
}

/// Parses `import-anchors` arguments and runs the import.
///
/// # Errors
///
/// Returns an error message when an argument is malformed, the registry
/// or snapshot cannot be loaded, or an output cannot be written.
pub(crate) fn command(cards_dir: &Path, args: &[String]) -> Result<i32, String> {
    let mut options = Options {
        cache_dir: default_cache_dir(),
        snapshot: repo_root().join("fixtures").join("formats").join("infinity.ron"),
        out: repo_root().join("fixtures").join("eval-anchors"),
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--cache-dir" => {
                index += 1;
                let value = args.get(index).ok_or("--cache-dir requires a path")?;
                options.cache_dir = PathBuf::from(value);
            }
            "--snapshot" => {
                index += 1;
                let value = args.get(index).ok_or("--snapshot requires a path")?;
                options.snapshot = PathBuf::from(value);
            }
            "--out" => {
                index += 1;
                let value = args.get(index).ok_or("--out requires a path")?;
                options.out = PathBuf::from(value);
            }
            other => return Err(format!("unknown import-anchors argument {other:?}")),
        }
        index += 1;
    }
    run(&options, cards_dir)?;
    Ok(0)
}

/// The sibling project's inkdecks cache, one level above this repo.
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

/// Runs one import: scan, match, validate, dedup, write.
///
/// # Errors
///
/// Returns an error message when the registry, snapshot, cache, or an
/// output file cannot be read or written.
fn run(options: &Options, cards_dir: &Path) -> Result<(), String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let snapshot = FormatSnapshot::load(&options.snapshot)?;
    let names = name_index(&registry)?;
    let tournaments = tournament_sources(&options.cache_dir)?;
    let payloads = cache_scan::scan(&options.cache_dir)?;

    let mut imported: BTreeMap<String, Imported> = BTreeMap::new();
    let mut rejections: Vec<Rejection> = Vec::new();
    for payload in &payloads {
        let sources = payload_sources(payload, &tournaments);
        match import_deck(payload, &names, &registry, &snapshot) {
            Ok(identity) => {
                let entry = imported.entry(identity.hash.clone()).or_insert_with(|| Imported {
                    hash: identity.hash,
                    name: identity.name,
                    inks: identity.inks,
                    cards: identity.cards,
                    sources: Vec::new(),
                });
                entry.sources.extend(sources);
            }
            Err(rejection) => rejections.push(Rejection {
                reason: rejection.reason,
                deck_name: payload.name.clone(),
                cache_path: payload.cache_path.clone(),
                tournament: sources.iter().find_map(|source| source.tournament.clone()),
                date: sources.iter().find_map(|source| source.date.clone()),
                player: sources.iter().find_map(|source| source.player.clone()),
                unmatched: rejection.unmatched,
                diagnostics: rejection.diagnostics,
            }),
        }
    }

    for anchor in imported.values_mut() {
        anchor.sources.sort();
        anchor.sources.dedup();
    }

    // A refresh must not leave anchors behind whose decks left the cache:
    // remove committed anchor files the new set no longer contains.
    std::fs::create_dir_all(&options.out)
        .map_err(|error| format!("cannot create {}: {error}", options.out.display()))?;
    prune_stale_anchors(&options.out, &imported)?;

    let index = write_anchor_files(options, &snapshot, &imported)?;
    let report = RejectionReport {
        snapshot: SnapshotIdentity {
            format: snapshot.format.clone(),
            content_sha256: snapshot.content_sha256().to_owned(),
        },
        rejections,
    };
    write_json(&options.out.join("rejections.json"), &report)?;

    println!(
        "import-anchors: {} payload(s) scanned, {} anchor(s) written, {} rejected -> {}",
        payloads.len(),
        index.corpus.anchors,
        report.rejections.len(),
        options.out.display()
    );
    for rejection in &report.rejections {
        println!(
            "  rejected ({:?}): {} [{}] {}",
            rejection.reason,
            rejection.deck_name,
            rejection.cache_path,
            rejection
                .unmatched
                .first()
                .or_else(|| rejection.diagnostics.first())
                .cloned()
                .unwrap_or_default()
        );
    }
    Ok(())
}

/// The registry's normalized-full-name index. Two definitions normalizing
/// to one key would silently shadow each other, so the collision is a
/// loud data error.
///
/// # Errors
///
/// Returns an error message when two definitions normalize to the same
/// name.
pub(crate) fn name_index(
    registry: &CardRegistry,
) -> Result<BTreeMap<String, CardDefinitionId>, String> {
    let mut names: BTreeMap<String, CardDefinitionId> = BTreeMap::new();
    for definition in registry.definitions() {
        let key = normalize_name(&definition.full_name());
        let previous = names.insert(key.clone(), definition.id.clone());
        if let Some(previous) = previous {
            return Err(format!(
                "two definitions normalize to the same name {key:?}: {} and {}",
                previous, definition.id
            ));
        }
    }
    Ok(names)
}

/// Writes every anchor file plus the `anchors.json` index, and returns
/// the index for the summary report.
///
/// # Errors
///
/// Returns an error message when an output cannot be serialized or
/// written.
fn write_anchor_files(
    options: &Options,
    snapshot: &FormatSnapshot,
    imported: &BTreeMap<String, Imported>,
) -> Result<AnchorIndex, String> {
    let mut total_sizes = Vec::new();
    let mut index_anchors = Vec::new();
    for anchor in imported.values() {
        let file = AnchorFile {
            hash: anchor.hash.clone(),
            name: anchor.name.clone(),
            inks: anchor.inks.iter().copied().collect(),
            cards: anchor
                .cards
                .iter()
                .map(|(definition, count)| AnchorCard {
                    definition: definition.clone(),
                    count: *count,
                })
                .collect(),
            sources: anchor.sources.clone(),
        };
        write_json(&options.out.join(format!("{}.json", anchor.hash)), &file)?;
        let total: u32 = anchor.cards.values().copied().sum();
        total_sizes.push(total);
        index_anchors.push(IndexAnchor {
            hash: anchor.hash.clone(),
            name: anchor.name.clone(),
            total_cards: total,
            distinct_cards: anchor.cards.len(),
            sources: anchor.sources.clone(),
        });
    }

    let minimum_deck_size = total_sizes.iter().copied().min().unwrap_or(0);
    let maximum_deck_size = total_sizes.iter().copied().max().unwrap_or(0);
    let index = AnchorIndex {
        snapshot: SnapshotIdentity {
            format: snapshot.format.clone(),
            content_sha256: snapshot.content_sha256().to_owned(),
        },
        corpus: CorpusStats {
            anchors: imported.len(),
            sources: imported.values().map(|anchor| anchor.sources.len()).sum(),
            minimum_deck_size,
            maximum_deck_size,
        },
        anchors: index_anchors,
    };
    write_json(&options.out.join("anchors.json"), &index)?;
    Ok(index)
}

/// One candidate deck's import outcome before source attachment.
struct Identity {
    hash: String,
    name: String,
    inks: BTreeSet<Ink>,
    cards: BTreeMap<CardDefinitionId, u32>,
}

/// A candidate deck's rejection: its class plus the offending names or
/// rendered diagnostics.
struct Rejected {
    reason: RejectionReason,
    unmatched: Vec<String>,
    diagnostics: Vec<String>,
}

/// Normalizes, matches, and validates one payload into an identity-level
/// deck.
///
/// # Errors
///
/// Returns the deck's [`Rejected`] record when a card name matches no
/// definition, the deck fails `FormatRules` validation, or hashing fails
/// (the input is a bounded in-memory string, so hashing cannot in
/// practice).
fn import_deck(
    payload: &DeckPayload,
    names: &BTreeMap<String, CardDefinitionId>,
    registry: &CardRegistry,
    snapshot: &FormatSnapshot,
) -> Result<Identity, Rejected> {
    let mut unmatched: BTreeSet<String> = BTreeSet::new();
    let mut cards: BTreeMap<CardDefinitionId, u32> = BTreeMap::new();
    let mut inks: BTreeSet<Ink> = BTreeSet::new();
    for raw in &payload.cards {
        let Some(definition_id) = names.get(&normalize_name(&raw.name)) else {
            unmatched.insert(raw.name.clone());
            continue;
        };
        // The registry built strictly over the committed catalog, so the
        // matched id always resolves here.
        let Some(definition) = registry.definition(definition_id) else {
            unmatched.insert(raw.name.clone());
            continue;
        };
        *cards.entry(definition_id.clone()).or_insert(0) += raw.count;
        inks.extend(definition.inks.as_slice().iter().copied());
    }
    if !unmatched.is_empty() {
        return Err(Rejected {
            reason: RejectionReason::Unmatched,
            unmatched: unmatched.into_iter().collect(),
            diagnostics: Vec::new(),
        });
    }

    let deck = DeckList {
        inks: inks.iter().copied().collect(),
        entries: cards
            .iter()
            .map(|(definition, count)| DeckEntry { definition: definition.clone(), copies: *count })
            .collect(),
    };
    if let Err(diagnostics) = FormatRules::standard().validate(snapshot, registry, &deck) {
        return Err(Rejected {
            reason: RejectionReason::Legality,
            unmatched: Vec::new(),
            diagnostics: diagnostics.iter().map(ToString::to_string).collect(),
        });
    }

    let hash = identity_hash(&cards).map_err(|error| Rejected {
        reason: RejectionReason::Legality,
        unmatched: Vec::new(),
        diagnostics: vec![error],
    })?;
    Ok(Identity { hash, name: payload.name.clone(), inks, cards })
}

/// The identity hash: SHA-256 over the sorted `definition count` lines.
///
/// # Errors
///
/// Returns the hashing error message when the canonical content exceeds
/// the hashable length (not reachable for real decks).
fn identity_hash(cards: &BTreeMap<CardDefinitionId, u32>) -> Result<String, String> {
    let mut content = String::new();
    for (definition, count) in cards {
        content.push_str(definition.as_str());
        content.push(' ');
        content.push_str(&count.to_string());
        content.push('\n');
    }
    sha256_hex(content.as_bytes())
}

/// Normalizes one printed full name for matching: apostrophe variants
/// unify on the ASCII apostrophe, every dash variant (ASCII hyphen
/// included) unifies on the en dash our full names use, case folds to
/// lowercase, and whitespace collapses to single spaces.
#[must_use]
pub(crate) fn normalize_name(raw: &str) -> String {
    let mapped: String = raw
        .chars()
        .map(|character| match character {
            '\u{2018}' | '\u{2019}' | '\u{02BC}' => '\'',
            '-' | '\u{2010}' | '\u{2011}' | '\u{2014}' => '\u{2013}',
            character if character.is_whitespace() => ' ',
            character => character,
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Builds the tournament metadata map from the cache's tournament files:
/// deck id -> the tournament and decklist-entry provenance.
///
/// # Errors
///
/// Returns an error message when a tournament file cannot be read or
/// parsed.
fn tournament_sources(cache_dir: &Path) -> Result<BTreeMap<String, TournamentSource>, String> {
    let mut by_deck_id: BTreeMap<String, TournamentSource> = BTreeMap::new();
    for (_, path) in cache_scan::json_files(&cache_dir.join("tournaments"), "tournaments")? {
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
        let Some(object) = value.as_object() else { continue };
        let tournament_name = object.get("name").and_then(serde_json::Value::as_str);
        let date = object.get("date").and_then(serde_json::Value::as_str);
        let Some(decklists) = object.get("decklists").and_then(serde_json::Value::as_array) else {
            continue;
        };
        for entry in decklists {
            let Some(entry) = entry.as_object() else { continue };
            let Some(deck_id) = entry.get("deckId").and_then(serde_json::Value::as_str) else {
                continue;
            };
            by_deck_id.insert(
                deck_id.to_owned(),
                TournamentSource {
                    tournament: tournament_name.map(str::to_owned),
                    date: date.map(str::to_owned),
                    player: entry
                        .get("player")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                    placement: entry
                        .get("placement")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|placement| u32::try_from(placement).ok()),
                    archetype: entry
                        .get("archetype")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                },
            );
        }
    }
    Ok(by_deck_id)
}

/// One tournament's decklist-entry provenance.
struct TournamentSource {
    tournament: Option<String>,
    date: Option<String>,
    player: Option<String>,
    placement: Option<u32>,
    archetype: Option<String>,
}

/// Assembles a payload's source records: the tournament provenance when
/// the payload's deck id links to a tournament decklist entry, plus the
/// cache path itself.
fn payload_sources(
    payload: &DeckPayload,
    tournaments: &BTreeMap<String, TournamentSource>,
) -> Vec<AnchorSource> {
    let linked =
        payload.id.as_ref().and_then(|id| tournaments.get(id)).map(|source| AnchorSource {
            cache_path: payload.cache_path.clone(),
            deck_id: payload.id.clone(),
            tournament: source.tournament.clone(),
            date: source.date.clone(),
            player: source.player.clone(),
            placement: source.placement,
            archetype: source.archetype.clone(),
        });
    match linked {
        Some(source) => vec![source],
        None => vec![AnchorSource {
            cache_path: payload.cache_path.clone(),
            deck_id: payload.id.clone(),
            tournament: None,
            date: None,
            player: None,
            placement: None,
            archetype: None,
        }],
    }
}

/// Removes committed anchor files the new import no longer contains, so
/// a refreshed cache cannot leave stale decks in the fixture directory.
///
/// # Errors
///
/// Returns an error message when the directory cannot be read or a file
/// cannot be removed.
fn prune_stale_anchors(out: &Path, imported: &BTreeMap<String, Imported>) -> Result<(), String> {
    let entries = std::fs::read_dir(out)
        .map_err(|error| format!("cannot read {}: {error}", out.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".json") else { continue };
        // Anchor files are named by their 64-hex identity hash; the index
        // and rejection report carry different names and are rewritten.
        let is_anchor_file = stem.len() == 64 && stem.chars().all(|c| c.is_ascii_hexdigit());
        if !is_anchor_file {
            continue;
        }
        if !imported.contains_key(stem) {
            std::fs::remove_file(&path)
                .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
        }
    }
    Ok(())
}

/// Serializes one output file deterministically: pretty JSON with a
/// trailing newline. Struct field order (not map iteration) drives the
/// byte layout, so an unchanged cache rewrites identical bytes.
///
/// # Errors
///
/// Returns an error message when serialization or the write fails.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let mut json = serde_json::to_string_pretty(value)
        .map_err(|error| format!("cannot serialize {}: {error}", path.display()))?;
    json.push('\n');
    std::fs::write(path, json).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 60+ card legal deck in inkdecks spelling: 4 copies of each of 15
    /// heroes (ASCII hyphen before the version) plus one item (ASCII
    /// apostrophe) whose registry name carries the typographic one.
    fn anchor_deck_cards() -> String {
        let mut cards: Vec<String> = (0..15)
            .map(|index| format!(r#"{{"count":4,"name":"Test Hero - V{index}"}}"#))
            .collect();
        cards.push(r#"{"count":1,"name":"Test Hero's Item"}"#.to_owned());
        format!("[{}]", cards.join(","))
    }

    /// A deck-shaped JSON file body.
    fn deck_json(id: &str, name: &str, cards: &str) -> String {
        format!(r#"{{"id":"{id}","name":"{name}","cards":{cards}}}"#)
    }

    /// A tournament file linking deck ids to provenance.
    fn tournament_json() -> String {
        r#"{"id":"7","name":"Synthetic Tournament","date":"2023-08-09","decklists":[
            {"deckId":"777","deckName":"Anchored Deck","player":"Player One","placement":3,"archetype":"Test"}
        ]}"#
        .to_owned()
    }

    /// Writes the synthetic catalog the tests import against: 15 Amber
    /// heroes `Test Hero – V<i>` and the Steel item `Test Hero’s Item`
    /// (typographic apostrophe), plus the manifest and printings.
    fn write_catalog(dir: &Path) {
        std::fs::create_dir_all(dir.join("sets")).expect("sets dir");
        let mut definitions = Vec::new();
        let mut printings = Vec::new();
        for index in 0..15 {
            let id = format!("test-hero-v{index}");
            definitions.push((
                id.clone(),
                format!(
                    "CardFile(schema_version:2,definition:CardDefinition(id:\"{id}\",name:CardName(name:\"Test Hero\",also_named:[]),inks:[Amber],cost:1,inkable:true,kind:Character(version:\"V{index}\",strength:1,willpower:1,lore:1),classifications:[]))"
                ),
            ));
            printings.push(format!(
                "PrintingEntry(definition:\"{id}\",collector_number:\"{:03}\",rarity:Uncommon,language:\"en\")",
                index + 1
            ));
        }
        definitions.push((
            "test-heros-item".to_owned(),
            "CardFile(schema_version:2,definition:CardDefinition(id:\"test-heros-item\",name:CardName(name:\"Test Hero\u{2019}s Item\",also_named:[]),inks:[Steel],cost:2,inkable:false,kind:Item,classifications:[]))"
                .to_owned(),
        ));
        printings.push(
            "PrintingEntry(definition:\"test-heros-item\",collector_number:\"016\",rarity:Uncommon,language:\"en\")"
                .to_owned(),
        );
        for (id, definition) in &definitions {
            std::fs::write(dir.join(format!("{id}.ron")), definition).expect("card file");
        }
        std::fs::write(
            dir.join("sets").join("set-1.ron"),
            "SetDef(schema_version:2,number:1,code:Some(\"tfc\"),name:\"The First Chapter\",release_date:\"2023-08-18\",expected_gameplay_cards:Some(1))",
        )
        .expect("manifest");
        std::fs::write(
            dir.join("sets").join("set-1-printings.ron"),
            format!("PrintingsFile(schema_version:2,printings:[{}])", printings.join(",")),
        )
        .expect("printings");
    }

    /// A test's private cache directory with the given files written.
    fn write_cache(label: &str, files: &[(&str, String)]) -> PathBuf {
        let cache = crate::snapshot::fixture::temp_dir(label);
        let _ = std::fs::remove_dir_all(&cache);
        for (relative, body) in files {
            let path = cache.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("cache dir");
            std::fs::write(&path, body).expect("cache file");
        }
        cache
    }

    /// A committed format snapshot for the synthetic catalog.
    fn write_snapshot(dir: &Path) {
        std::fs::create_dir_all(dir).expect("snapshot dir");
        // The canonical content iterates ids in BTreeMap (lexicographic)
        // order; the hash must be computed over exactly that order.
        let mut statuses: BTreeMap<String, String> =
            (0..15).map(|index| (format!("test-hero-v{index}"), "legal".to_owned())).collect();
        statuses.insert("test-heros-item".to_owned(), "legal".to_owned());
        let mut content = String::from("format=infinity\nfetched=2026-12-19\nsource=test\n");
        let mut ron_statuses = Vec::new();
        for (id, status) in &statuses {
            content.push_str(id);
            content.push('=');
            content.push_str(status);
            content.push('\n');
            ron_statuses.push(format!("\"{id}\": \"{status}\""));
        }
        let digest = sha256_hex(content.as_bytes()).expect("hash");
        let ron = format!(
            "(\n    format: \"infinity\",\n    fetched: \"2026-12-19\",\n    source: \"test\",\n    content_sha256: \"{digest}\",\n    statuses: {{\n        {},\n    }},\n)\n",
            ron_statuses.join(",\n        ")
        );
        std::fs::write(dir.join("infinity.ron"), ron).expect("snapshot");
    }

    fn options(cache: &Path, snapshot_dir: &Path, out: &Path) -> Options {
        Options {
            cache_dir: cache.to_path_buf(),
            snapshot: snapshot_dir.join("infinity.ron"),
            out: out.to_path_buf(),
        }
    }

    fn catalog_dir(label: &str) -> PathBuf {
        let dir = crate::snapshot::fixture::temp_dir(label);
        let _ = std::fs::remove_dir_all(&dir);
        write_catalog(&dir);
        dir
    }

    fn output_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::new();
        for entry in std::fs::read_dir(dir).expect("out dir").flatten() {
            let path = entry.path();
            if path.is_file() {
                files.insert(
                    path.file_name().expect("name").to_string_lossy().to_string(),
                    std::fs::read(&path).expect("read"),
                );
            }
        }
        files
    }

    #[test]
    fn normalize_name_unifies_the_known_spelling_variants() {
        // ASCII hyphen between name and version maps to the en dash the
        // registry's full names use.
        assert_eq!(
            normalize_name("Duke of Weselton - Opportunistic Official"),
            "duke of weselton \u{2013} opportunistic official"
        );
        // Typographic apostrophes and em dashes unify.
        assert_eq!(normalize_name("Ursula\u{2019}s Cauldron"), normalize_name("Ursula's Cauldron"));
        assert_eq!(normalize_name("A \u{2014} B"), normalize_name("A - B"));
        // Whitespace collapses.
        assert_eq!(
            normalize_name("  Simba \u{00A0} -  Future King "),
            "simba \u{2013} future king"
        );
    }

    #[test]
    fn a_tournament_deck_imports_with_its_provenance() {
        let cache = write_cache(
            "anchors-import",
            &[
                ("decks/777.json", deck_json("777", "Anchored Deck", &anchor_deck_cards())),
                ("tournaments/7.json", tournament_json()),
            ],
        );
        let catalog = catalog_dir("anchors-import-cards");
        let snapshot_dir = crate::snapshot::fixture::temp_dir("anchors-import-snapshot");
        let _ = std::fs::remove_dir_all(&snapshot_dir);
        write_snapshot(&snapshot_dir);
        let out = crate::snapshot::fixture::temp_dir("anchors-import-out");
        let _ = std::fs::remove_dir_all(&out);

        run(&options(&cache, &snapshot_dir, &out), &catalog).expect("import succeeds");

        let index: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join("anchors.json")).expect("index"),
        )
        .expect("index parses");
        assert_eq!(index["corpus"]["anchors"], 1, "{index}");
        assert_eq!(index["corpus"]["sources"], 1);
        let anchor = &index["anchors"][0];
        assert_eq!(anchor["total_cards"], 61, "{anchor}");
        assert_eq!(anchor["distinct_cards"], 16);
        assert_eq!(anchor["sources"][0]["tournament"], "Synthetic Tournament");
        assert_eq!(anchor["sources"][0]["date"], "2023-08-09");
        assert_eq!(anchor["sources"][0]["player"], "Player One");
        assert_eq!(anchor["sources"][0]["placement"], 3);

        // The anchor file itself: identity-level cards, both inks, the
        // en-dash full names resolved to definition ids.
        let hash = anchor["hash"].as_str().expect("hash");
        let file: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join(format!("{hash}.json"))).expect("anchor file"),
        )
        .expect("anchor file parses");
        assert_eq!(file["cards"][0]["definition"], "test-hero-v0");
        assert_eq!(file["inks"], serde_json::json!(["Amber", "Steel"]));

        let rejections: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join("rejections.json")).expect("rejections"),
        )
        .expect("rejections parse");
        assert_eq!(rejections["rejections"].as_array().expect("list").len(), 0);

        for dir in [&cache, &catalog, &snapshot_dir, &out] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn an_unmatched_card_rejects_with_its_class() {
        let cards = r#"[{"count":4,"name":"Test Hero - V0"},{"count":2,"name":"Card From Set Nine - Missing"}]"#;
        let cache = write_cache(
            "anchors-unmatched",
            &[("decks/1.json", deck_json("1", "Future Deck", cards))],
        );
        let catalog = catalog_dir("anchors-unmatched-cards");
        let snapshot_dir = crate::snapshot::fixture::temp_dir("anchors-unmatched-snapshot");
        let _ = std::fs::remove_dir_all(&snapshot_dir);
        write_snapshot(&snapshot_dir);
        let out = crate::snapshot::fixture::temp_dir("anchors-unmatched-out");
        let _ = std::fs::remove_dir_all(&out);

        run(&options(&cache, &snapshot_dir, &out), &catalog).expect("import completes");

        let report: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join("rejections.json")).expect("rejections"),
        )
        .expect("rejections parse");
        let rejections = report["rejections"].as_array().expect("list");
        assert_eq!(rejections.len(), 1, "{report}");
        assert_eq!(rejections[0]["reason"], "unmatched");
        assert_eq!(rejections[0]["deck_name"], "Future Deck");
        assert_eq!(rejections[0]["cache_path"], "decks/1.json");
        assert_eq!(rejections[0]["unmatched"], serde_json::json!(["Card From Set Nine - Missing"]));
        let index: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join("anchors.json")).expect("index"),
        )
        .expect("index parses");
        assert_eq!(index["corpus"]["anchors"], 0, "the rejected deck imports no anchor");

        for dir in [&cache, &catalog, &snapshot_dir, &out] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn legality_rejections_carry_the_deck_legality_diagnostic() {
        // Thirty copies each of two same-ink heroes: deck size and inks
        // pass, the copy limit fails.
        let cards =
            r#"[{"count":30,"name":"Test Hero - V0"},{"count":30,"name":"Test Hero - V1"}]"#;
        let cache = write_cache(
            "anchors-legality",
            &[("decks/2.json", deck_json("2", "Stacked Deck", cards))],
        );
        let catalog = catalog_dir("anchors-legality-cards");
        let snapshot_dir = crate::snapshot::fixture::temp_dir("anchors-legality-snapshot");
        let _ = std::fs::remove_dir_all(&snapshot_dir);
        write_snapshot(&snapshot_dir);
        let out = crate::snapshot::fixture::temp_dir("anchors-legality-out");
        let _ = std::fs::remove_dir_all(&out);

        run(&options(&cache, &snapshot_dir, &out), &catalog).expect("import completes");

        let report: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join("rejections.json")).expect("rejections"),
        )
        .expect("rejections parse");
        let rejections = report["rejections"].as_array().expect("list");
        assert_eq!(rejections.len(), 1, "{report}");
        assert_eq!(rejections[0]["reason"], "legality");
        let diagnostics = rejections[0]["diagnostics"].as_array().expect("diagnostics");
        assert!(
            diagnostics.iter().any(|d| d.as_str().expect("string").contains("copy-limit")),
            "{diagnostics:?}"
        );

        for dir in [&cache, &catalog, &snapshot_dir, &out] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn identical_decks_from_different_sources_collapse_into_one_anchor() {
        let cards = anchor_deck_cards();
        let cache = write_cache(
            "anchors-dedup",
            &[
                ("decks/777.json", deck_json("777", "Anchored Deck", &cards)),
                ("decks/778.json", deck_json("778", "Same Deck Other Source", &cards)),
            ],
        );
        let catalog = catalog_dir("anchors-dedup-cards");
        let snapshot_dir = crate::snapshot::fixture::temp_dir("anchors-dedup-snapshot");
        let _ = std::fs::remove_dir_all(&snapshot_dir);
        write_snapshot(&snapshot_dir);
        let out = crate::snapshot::fixture::temp_dir("anchors-dedup-out");
        let _ = std::fs::remove_dir_all(&out);

        run(&options(&cache, &snapshot_dir, &out), &catalog).expect("import completes");

        let index: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join("anchors.json")).expect("index"),
        )
        .expect("index parses");
        assert_eq!(index["corpus"]["anchors"], 1, "{index}");
        assert_eq!(index["corpus"]["sources"], 2);
        let sources = index["anchors"][0]["sources"].as_array().expect("sources");
        assert_eq!(sources.len(), 2, "{index}");
        assert_eq!(sources[0]["cache_path"], "decks/777.json");
        assert_eq!(sources[1]["cache_path"], "decks/778.json");

        for dir in [&cache, &catalog, &snapshot_dir, &out] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn reimport_with_an_unchanged_cache_is_byte_identical() {
        let cache = write_cache(
            "anchors-idempotent",
            &[
                ("decks/777.json", deck_json("777", "Anchored Deck", &anchor_deck_cards())),
                ("tournaments/7.json", tournament_json()),
            ],
        );
        let catalog = catalog_dir("anchors-idempotent-cards");
        let snapshot_dir = crate::snapshot::fixture::temp_dir("anchors-idempotent-snapshot");
        let _ = std::fs::remove_dir_all(&snapshot_dir);
        write_snapshot(&snapshot_dir);
        let out = crate::snapshot::fixture::temp_dir("anchors-idempotent-out");
        let _ = std::fs::remove_dir_all(&out);

        run(&options(&cache, &snapshot_dir, &out), &catalog).expect("first import");
        let first = output_bytes(&out);
        assert!(!first.is_empty());

        run(&options(&cache, &snapshot_dir, &out), &catalog).expect("second import");
        let second = output_bytes(&out);
        assert_eq!(first, second, "an unchanged cache must rewrite identical bytes");

        for dir in [&cache, &catalog, &snapshot_dir, &out] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
