//! Set 1 catalog completeness: the configured `cards/` corpus, the set
//! manifest, and the coverage matrix stay in sync with the documented
//! First Chapter inventory and with the official name corpus.
//!
//! The mechanical gap report is the
//! `set_one_completeness_reports_outstanding_gaps` test: it fails while any
//! card is Pending (unencoded) or Encoded (no referenced test body exercises
//! it). Every Set 1 card is Verified, so it runs in the ordinary gate. Run it
//! standalone with
//! `cargo test -p lorcana-cards --test set_one_catalog -- set_one_completeness --nocapture`.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lorcana_cards::coverage::{CoverageEntry, CoverageMatrix, Family, Status};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardKind, SetDef};

fn cards_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards").canonicalize()?)
}

/// The behavior-test sources a coverage-matrix entry may reference, keyed
/// by module name, read from the workspace's test directories.
fn test_sources() -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let files = [
        ("set_one_behavior", "crates/lorcana-cards/tests/set_one_behavior.rs"),
        ("set_one_abilities", "crates/lorcana-cards/tests/set_one_abilities.rs"),
        ("behavior_harness", "crates/lorcana-cards/tests/behavior_harness.rs"),
        ("set_one_shift", "crates/lorcana-cards/tests/set_one_shift.rs"),
        ("set_one_catalog", "crates/lorcana-cards/tests/set_one_catalog.rs"),
        ("set_one_representatives", "crates/lorcana-cards/tests/set_one_representatives.rs"),
        ("behavior_single_effects", "crates/lorcana-cards/tests/behavior_single_effects.rs"),
        ("behavior_clauses", "crates/lorcana-cards/tests/behavior_clauses.rs"),
        ("behavior_deck_manipulation", "crates/lorcana-cards/tests/behavior_deck_manipulation.rs"),
        ("behavior_control_flow", "crates/lorcana-cards/tests/behavior_control_flow.rs"),
        ("behavior_interactions", "crates/lorcana-cards/tests/behavior_interactions.rs"),
        ("turn_actions", "crates/lorcana-core/tests/turn_actions"),
        ("set_three_behavior", "crates/lorcana-cards/tests/set_three_behavior.rs"),
        ("set_four_behavior", "crates/lorcana-cards/tests/set_four_behavior.rs"),
    ];
    files
        .into_iter()
        .map(|(module, relative)| {
            let source = read_test_source(&workspace.join(relative))?;
            Ok((module.to_owned(), source))
        })
        .collect()
}

/// Reads one test source; a directory module (e.g. `turn_actions/`) is
/// concatenated file by file, deterministically sorted, so coverage-matrix
/// references like `turn_actions::<fn>` keep resolving across the split.
fn read_test_source(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    if !path.is_dir() {
        return Ok(std::fs::read_to_string(path)?);
    }
    let mut files = Vec::new();
    collect_rs_files(path, &mut files)?;
    files.sort();
    let mut source = String::new();
    for file in files {
        source.push_str(&std::fs::read_to_string(&file)?);
    }
    Ok(source)
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_rs_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Extracts the body of every top-level `fn` per module, keyed by
/// `"module::function"`. A body runs to the next top-level `fn`; this is a
/// smoke check, not a control-flow analysis.
fn function_bodies(sources: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut bodies = BTreeMap::new();
    for (module, source) in sources {
        let mut current: Option<(String, String)> = None;
        for line in source.lines() {
            if let Some(rest) = line.strip_prefix("fn ") {
                if let Some((name, body)) = current.take() {
                    bodies.insert(format!("{module}::{name}"), body);
                }
                let name = rest.split('(').next().unwrap_or_default().trim().to_owned();
                current = Some((name, String::new()));
            } else if let Some((_, body)) = current.as_mut() {
                body.push_str(line);
                body.push('\n');
            }
        }
        if let Some((name, body)) = current.take() {
            bodies.insert(format!("{module}::{name}"), body);
        }
    }
    bodies
}

type LoadedCatalog = (CardRegistry, Vec<PathBuf>, BTreeSet<String>);

fn load_catalog() -> Result<LoadedCatalog, Box<dyn std::error::Error>> {
    let dir = cards_dir()?;
    // Set 1's slice of the shared cards directory: definitions with a
    // printing in set 1, so later sets' imported placeholder files stay
    // out of the First Chapter completeness assertions.
    let printings_path = dir.join("sets").join("set-1-printings.ron");
    let set_printings = loader::load_printings_file(&printings_path)?;
    let printed: BTreeSet<String> =
        set_printings.printings.iter().map(|entry| entry.definition.to_string()).collect();
    let mut all_paths: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    all_paths.sort();

    let mut files = Vec::new();
    for path in &all_paths {
        let file = loader::load_card_file(path)?;
        if printed.contains(file.definition.id.as_str()) {
            files.push((path.clone(), file));
        }
    }
    let card_paths: Vec<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
    let unencoded = files
        .iter()
        .filter(|(path, file)| {
            lorcana_cards::semantic::validate_kind_semantics(path, &file.definition).iter().any(
                |diagnostic| {
                    diagnostic.code == lorcana_cards::diagnostics::DiagnosticCode::UnencodedAbility
                },
            )
        })
        .map(|(_, file)| file.definition.id.to_string())
        .collect();
    let manifest_path = dir.join("sets").join("set-1.ron");
    let manifest: SetDef = loader::load_set_manifest(&manifest_path)?;
    // Lenient loading lets the gap report classify placeholders as Pending;
    // every other validation failure remains fatal.
    let registry = CardRegistry::build_with(
        &files,
        &[(manifest_path, manifest)],
        &[(printings_path, set_printings)],
        Strictness::Lenient,
    )
    .map_err(|diagnostics| format!("catalog validation failed: {diagnostics:?}"))?;
    Ok((registry, card_paths, unencoded))
}

fn load_coverage_matrix() -> Result<CoverageMatrix, Box<dyn std::error::Error>> {
    let path = cards_dir()?.join("sets").join("set-1-coverage.ron");
    Ok(ron::from_str(&std::fs::read_to_string(path)?)?)
}

#[derive(serde::Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct NameEntry {
    name: String,
    version: Option<String>,
    kind: CatalogKind,
}

#[derive(serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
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
    let (registry, paths, _) = load_catalog().unwrap();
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
    let (registry, _, _) = load_catalog().unwrap();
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
    let (registry, _, _) = load_catalog().unwrap();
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
    let (registry, _, _) = load_catalog().unwrap();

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

/// Every evidence body: the Rust test functions plus the declarative
/// scenario tests constructed from `cards/sets/*-behavior.ron`.
fn evidence_bodies() -> BTreeMap<String, String> {
    let mut bodies = function_bodies(&test_sources().expect("read test sources"));
    bodies.extend(
        lorcana_cards::scenario::scenario_test_bodies(&cards_dir().expect("cards dir"))
            .expect("scenario evidence"),
    );
    bodies
}

fn status_mismatches(
    entries: &[CoverageEntry],
    unencoded: &BTreeSet<String>,
    bodies: &BTreeMap<String, String>,
) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| {
            let observed = entry.observed_status(unencoded.contains(&entry.id), bodies);
            (entry.status != observed).then(|| {
                format!("{} claims {}, but evidence gives {observed}", entry.id, entry.status)
            })
        })
        .collect()
}

#[test]
fn coverage_matrix_covers_every_definition() {
    let (registry, _, unencoded) = load_catalog().unwrap();
    let matrix = load_coverage_matrix().unwrap();
    assert_eq!(matrix.entries.len(), 204, "one matrix entry per base gameplay card");
    let definition_ids: BTreeSet<String> =
        registry.definitions().map(|d| d.id.to_string()).collect();
    let matrix_ids: BTreeSet<String> = matrix.entries.iter().map(|e| e.id.clone()).collect();

    let unmatriculated: Vec<_> = definition_ids.difference(&matrix_ids).collect();
    let stale: Vec<_> = matrix_ids.difference(&definition_ids).collect();
    assert!(
        unmatriculated.is_empty() && stale.is_empty() && matrix_ids.len() == matrix.entries.len(),
        "matrix and card files diverge; unmapped: {unmatriculated:?}, stale: {stale:?}"
    );

    for entry in &matrix.entries {
        assert!(!entry.family.is_empty(), "{} has no family", entry.id);
        assert!(entry.reference.starts_with("TFC "), "{} has no official reference", entry.id);
        if let Some(note) = &entry.interpretation {
            assert!(!note.trim().is_empty(), "{} has an empty interpretation note", entry.id);
        }
    }

    // Every referenced test must exist: a dangling reference silently
    // claims coverage that is not there.
    let bodies = evidence_bodies();
    for entry in &matrix.entries {
        for test in &entry.tests {
            assert!(
                bodies.contains_key(test),
                "{} references {}, which does not exist",
                entry.id,
                test
            );
        }
    }
    let mismatches = status_mismatches(&matrix.entries, &unencoded, &bodies);
    assert!(mismatches.is_empty(), "matrix statuses contradict evidence: {mismatches:?}");
}

#[test]
fn verified_status_cannot_contradict_an_unencoded_placeholder() {
    let card: lorcana_core::schema::CardFile = ron::from_str(
        "CardFile(schema_version:2,definition:CardDefinition(id:\"placeholder-sample\",name:CardName(name:\"Placeholder Sample\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Action(song:false),classifications:[],effects:[Unencoded(text:\"Draw a card.\")]))",
    )
    .expect("placeholder card parses");
    let diagnostics = lorcana_cards::semantic::validate_kind_semantics(
        Path::new("cards/placeholder-sample.ron"),
        &card.definition,
    );
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == lorcana_cards::diagnostics::DiagnosticCode::UnencodedAbility
    }));

    let entry = CoverageEntry {
        id: card.definition.id.to_string(),
        family: vec![Family::Unclassified],
        status: Status::Verified,
        reference: "TFC 001".to_owned(),
        interpretation: None,
        tests: Vec::new(),
    };
    let mismatches = status_mismatches(
        std::slice::from_ref(&entry),
        &BTreeSet::from([entry.id.clone()]),
        &BTreeMap::new(),
    );
    assert_eq!(
        mismatches,
        vec!["placeholder-sample claims Verified, but evidence gives Pending".to_owned()]
    );
}

/// The completion-gate gap report: Set 1 is complete, so this runs in the
/// ordinary gate and fails if any card regresses to Pending or Encoded. Its
/// counts derive directly from the same evidence as status.
#[test]
fn set_one_completeness_reports_outstanding_gaps() {
    let (registry, _, unencoded) = load_catalog().unwrap();
    let matrix = load_coverage_matrix().unwrap();
    let full_name_of = |id: &str| {
        registry
            .definitions()
            .find(|d| d.id.to_string() == id)
            .map_or_else(|| id.to_owned(), CardDefinition::full_name)
    };

    let mut pending: Vec<String> = Vec::new();
    let mut encoded: Vec<String> = Vec::new();
    let bodies = evidence_bodies();
    for entry in &matrix.entries {
        match entry.observed_status(unencoded.contains(&entry.id), &bodies) {
            Status::Pending => pending.push(full_name_of(&entry.id)),
            Status::Encoded => encoded.push(full_name_of(&entry.id)),
            Status::Verified => {}
        }
    }

    assert!(
        pending.is_empty() && encoded.is_empty(),
        "Set 1 is incomplete: {} Pending cards with unencoded mechanics: {:?}; {} Encoded cards whose referenced tests do not exercise them: {:?}",
        pending.len(),
        pending,
        encoded.len(),
        encoded
    );
}
