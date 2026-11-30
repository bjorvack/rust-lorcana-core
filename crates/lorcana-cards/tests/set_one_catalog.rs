//! Set 1 catalog completeness: the configured `cards/` corpus, the set
//! manifest, and the coverage matrix stay in sync with the documented
//! First Chapter inventory and with the official name corpus.
//!
//! The mechanical gap report is the ignored
//! `set_one_completeness_reports_outstanding_gaps` test: it fails while any
//! card is unencoded or untested and is enforced at the Set 1 completion
//! gate (add-set-one-content tasks 1.2, 6.2). Run it with
//! `cargo test -p lorcana-cards --test set_one_catalog -- --ignored --nocapture`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use lorcana_cards::loader;
use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinition, CardKind, SetDef};

fn cards_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards").canonicalize()?)
}

fn load_catalog() -> Result<(CardRegistry, Vec<PathBuf>), Box<dyn std::error::Error>> {
    let dir = cards_dir()?;
    let mut card_paths: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    card_paths.sort();

    let mut files = Vec::new();
    for path in &card_paths {
        files.push((path.clone(), loader::load_card_file(path)?));
    }
    let manifest_path = dir.join("sets").join("set-1.ron");
    let manifest: SetDef = loader::load_set_manifest(&manifest_path)?;
    // The formatted diagnostics keep every file-level validation failure
    // visible when the corpus breaks.
    let registry = CardRegistry::build(&files, &[(manifest_path, manifest)])
        .map_err(|diagnostics| format!("catalog validation failed: {diagnostics:?}"))?;
    Ok((registry, card_paths))
}

fn load_coverage_matrix() -> Result<CoverageMatrix, Box<dyn std::error::Error>> {
    let path = cards_dir()?.join("sets").join("set-1-coverage.ron");
    Ok(ron::from_str(&std::fs::read_to_string(path)?)?)
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CoverageMatrix {
    entries: Vec<CoverageEntry>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CoverageEntry {
    id: String,
    family: String,
    status: String,
    reference: String,
    interpretation: Option<String>,
    tests: Vec<String>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct NameEntry {
    name: String,
    version: Option<String>,
    kind: CatalogKind,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
enum CatalogKind {
    Character,
    Action,
    Song,
    Item,
    Location,
}

fn corpus_full_name(entry: &NameEntry) -> String {
    match entry.version.as_deref() {
        Some(version) if entry.kind.has_version() => format!("{} \u{2013} {}", entry.name, version),
        _ => entry.name.clone(),
    }
}

impl CatalogKind {
    fn has_version(self) -> bool {
        matches!(self, Self::Character | Self::Location)
    }
}

fn load_corpus() -> Result<Vec<NameEntry>, Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("real-name-corpus.ron");
    Ok(ron::from_str(&std::fs::read_to_string(path)?)?)
}

#[test]
fn full_catalog_validates_and_counts() {
    let (registry, paths) = load_catalog().unwrap();
    assert_eq!(paths.len(), 204, "one file per base gameplay card");
    assert_eq!(registry.definition_count(), 204);

    let printings: Vec<_> = registry.printings_in_set(1).collect();
    assert_eq!(printings.len(), 216, "204 base printings plus 12 Enchanted");
    let enchanted = printings
        .iter()
        .filter(|(_, printing)| printing.rarity == lorcana_core::schema::Rarity::Enchanted)
        .count();
    assert_eq!(enchanted, 12, "twelve Enchanted alternate-art printings");

    // Every Enchanted printing is an extra printing of an existing
    // definition, never its own gameplay definition.
    for (definition, printing) in &printings {
        if printing.rarity == lorcana_core::schema::Rarity::Enchanted {
            let linked = registry.printings_of(&definition.id);
            assert!(linked.len() > 1, "enchanted printing of {}", definition.id);
            assert!(linked.iter().any(|p| p.rarity != lorcana_core::schema::Rarity::Enchanted));
        }
    }
}

#[test]
fn inventory_matches_documented_counts() {
    let (registry, _) = load_catalog().unwrap();
    let mut characters = 0;
    let mut actions = 0;
    let mut songs = 0;
    let mut items = 0;
    for definition in registry.definitions() {
        match &definition.kind {
            CardKind::Character { .. } => characters += 1,
            CardKind::Action { song } => {
                actions += 1;
                if *song {
                    songs += 1;
                }
            }
            CardKind::Item => items += 1,
            CardKind::Location { .. } => panic!("Set 1 has no locations: {}", definition.id),
        }
    }
    assert_eq!(characters, 149);
    assert_eq!(actions, 35);
    assert_eq!(songs, 12);
    assert_eq!(items, 20);
}

#[test]
fn definitions_match_the_official_name_corpus() {
    let (registry, _) = load_catalog().unwrap();
    let expected: BTreeSet<String> = load_corpus()
        .unwrap()
        .iter()
        .filter(|entry| entry.kind != CatalogKind::Location)
        .map(corpus_full_name)
        .collect();
    let actual: BTreeSet<String> = registry.definitions().map(CardDefinition::full_name).collect();
    let missing: Vec<_> = expected.difference(&actual).collect();
    let extra: Vec<_> = actual.difference(&expected).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "catalog differs from the official corpus; missing: {missing:?}, extra: {extra:?}"
    );
}

#[test]
fn enchanted_printings_add_no_gameplay_definitions() {
    let (registry, _) = load_catalog().unwrap();

    // The catalog contains exactly 204 gameplay definitions.
    assert_eq!(registry.definition_count(), 204, "Set 1 has exactly 204 base gameplay definitions");

    // Get all printings in Set 1
    let all_printings: Vec<_> = registry.printings_in_set(1).collect();

    // Count Enchanted rarity printings
    let enchanted_printings: Vec<_> = all_printings
        .iter()
        .filter(|(_, printing)| printing.rarity == lorcana_core::schema::Rarity::Enchanted)
        .collect();

    assert_eq!(enchanted_printings.len(), 12, "There are exactly 12 Enchanted printings");

    // Verify collector numbers for all Enchanted printings
    let expected_collector_numbers: BTreeSet<&str> =
        ["205", "206", "207", "208", "209", "210", "211", "212", "213", "214", "215", "216"]
            .into_iter()
            .collect();

    let actual_collector_numbers: BTreeSet<&str> = enchanted_printings
        .iter()
        .map(|(_, printing)| printing.collector_number.as_str())
        .collect();

    assert_eq!(
        actual_collector_numbers,
        expected_collector_numbers,
        "Enchanted printings must have collector numbers 205-216: missing={}, extra={}",
        expected_collector_numbers
            .difference(&actual_collector_numbers)
            .copied()
            .collect::<Vec<_>>()
            .join(", "),
        actual_collector_numbers
            .difference(&expected_collector_numbers)
            .copied()
            .collect::<Vec<_>>()
            .join(", ")
    );

    // Each Enchanted printing lives in a card file whose definition id matches the file's base
    // gameplay definition (i.e. the printings are additional printings of existing definitions —
    // the number of definitions stays 204 with and without them).
    for (definition, printing) in &enchanted_printings {
        let linked = registry.printings_of(&definition.id);
        assert!(
                linked.len() > 1,
                "Enchanted printing {} must be an alternate-art of an existing definition that has other printings",
                printing.collector_number
            );
        // The base definition should have at least one non-Enchanted printing
        assert!(
            linked.iter().any(|p| p.rarity != lorcana_core::schema::Rarity::Enchanted),
            "Definition {} only has Enchanted printings, which violates the alternate-art model",
            definition.id
        );
    }
}

#[test]
fn coverage_matrix_covers_every_definition() {
    let (registry, _) = load_catalog().unwrap();
    let matrix = load_coverage_matrix().unwrap();
    let definition_ids: BTreeSet<String> =
        registry.definitions().map(|d| d.id.to_string()).collect();
    let matrix_ids: BTreeSet<String> = matrix.entries.iter().map(|e| e.id.clone()).collect();

    let unmatriculated: Vec<_> = definition_ids.difference(&matrix_ids).collect();
    let stale: Vec<_> = matrix_ids.difference(&definition_ids).collect();
    assert!(
        unmatriculated.is_empty() && stale.is_empty(),
        "matrix and card files diverge; unmapped: {unmatriculated:?}, stale: {stale:?}"
    );

    for entry in &matrix.entries {
        assert!(!entry.family.trim().is_empty(), "{} has no family", entry.id);
        assert!(entry.reference.starts_with("TFC "), "{} has no official reference", entry.id);
        assert!(
            matches!(entry.status.as_str(), "Encoded" | "Authored" | "Pending"),
            "{} has unknown status {:?}",
            entry.id,
            entry.status
        );
        if let Some(note) = &entry.interpretation {
            assert!(!note.trim().is_empty(), "{} has an empty interpretation note", entry.id);
        }
    }
}

/// The completion-gate gap report. Ignored so the gate stays green while
/// encoding is in progress; failing output lists every outstanding gap and
/// the test is un-ignored when Set 1 is declared complete.
#[test]
#[ignore = "Set 1 encoding in progress; run explicitly for the gap report"]
fn set_one_completeness_reports_outstanding_gaps() {
    let (registry, _) = load_catalog().unwrap();
    let matrix = load_coverage_matrix().unwrap();
    let full_name_of = |id: &str| {
        registry
            .definitions()
            .find(|d| d.id.to_string() == id)
            .map_or_else(|| id.to_owned(), CardDefinition::full_name)
    };

    let mut pending: Vec<String> = Vec::new();
    let mut untested: Vec<String> = Vec::new();
    for entry in &matrix.entries {
        // Pending = abilities or effects not yet encoded; anything without
        // test locations still owes behavior coverage.
        if entry.status == "Pending" {
            pending.push(full_name_of(&entry.id));
        }
        if entry.tests.is_empty() {
            untested.push(full_name_of(&entry.id));
        }
    }

    assert!(
        pending.is_empty() && untested.is_empty(),
        "Set 1 is incomplete: {} cards with unencoded mechanics: {:?}; {} cards without behavior tests: {:?}",
        pending.len(),
        pending,
        untested.len(),
        untested
    );
}
