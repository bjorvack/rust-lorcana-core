//! Structural validation integration: valid fixtures load with zero
//! diagnostics, and each documented structural rejection carries its stable
//! diagnostic code.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use std::path::{Path, PathBuf};

use lorcana_cards::diagnostics::DiagnosticCode;
use lorcana_cards::loader;
use lorcana_cards::registry::CardRegistry;
use lorcana_cards::validation::{self, MAX_COST};
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardFile, CardKind, CardName, Classification, Ink, InkSet,
    PrintingsFile, SchemaVersion, SetDef, SetNumber,
};

fn codes(diagnostics: &[lorcana_cards::diagnostics::Diagnostic]) -> Vec<DiagnosticCode> {
    diagnostics.iter().map(|diagnostic| diagnostic.code).collect()
}

fn fixture_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(rel)
}

/// A valid character definition whose ID matches its full-name slug and
/// whose filename stem, for tests that mutate one field at a time.
fn healer_definition() -> CardDefinition {
    CardDefinition {
        id: CardDefinitionId::from_full_name("Parse Proof \u{2013} Healer").expect("valid id"),
        name: CardName { name: "Parse Proof".to_owned(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amethyst]).expect("inks"),
        cost: 3,
        inkable: true,
        kind: CardKind::Character {
            version: "Healer".to_owned(),
            strength: 2,
            willpower: 3,
            lore: 1,
        },
        classifications: vec![Classification::from_unchecked("Dreamborn".to_owned())],
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

fn card_file_of(definition: CardDefinition) -> CardFile {
    CardFile { schema_version: SchemaVersion::CURRENT, definition }
}

#[test]
fn valid_fixtures_produce_no_structural_diagnostics() {
    for rel in [
        "cards/parse-proof-healer.ron",
        "cards/parse-bolt.ron",
        "cards/parse-anthem.ron",
        "cards/parse-lens.ron",
        "cards/valid-location-kind.ron",
    ] {
        let card: CardFile = loader::load_card_file(&fixture_path(rel)).unwrap();
        let diagnostics = validation::validate_card_file(&fixture_path(rel), &card);
        assert_eq!(diagnostics, Vec::new(), "for {rel}: {diagnostics:?}");
    }
    let manifest: SetDef =
        loader::load_set_manifest(&fixture_path("sets/parse-proof-set.ron")).unwrap();
    assert_eq!(
        validation::validate_set_manifest(&fixture_path("sets/parse-proof-set.ron"), &manifest),
        Vec::new()
    );
}

#[test]
fn invalid_location_stats_are_rejected_with_a_stable_code() {
    let path = fixture_path("cards/invalid-location-kind.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "numeric-bound");
}

#[test]
fn transparent_ink_sets_are_rechecked_for_duplicates() {
    let path = fixture_path("cards/invalid-duplicate-ink.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "invalid-ink-set");
}

#[test]
fn costs_outside_bounds_are_rejected() {
    let path = fixture_path("cards/invalid-cost-bound.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "numeric-bound");
    assert!(card.definition.cost > MAX_COST);
}

#[test]
fn invalid_set_codes_are_rejected_through_the_transparent_path() {
    let path = fixture_path("sets/invalid-set.ron");
    let manifest: SetDef = loader::load_set_manifest(&path).unwrap();
    let diagnostics = validation::validate_set_manifest(&path, &manifest);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "invalid-set-code");
}

#[test]
fn classifications_outside_the_allowed_registry_are_rejected() {
    let path = fixture_path("cards/invalid-classification.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "invalid-classification");
}

#[test]
fn keyword_parameters_outside_their_range_are_rejected() {
    let path = fixture_path("cards/invalid-keyword-parameter.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "invalid-keyword-parameter");
}

#[test]
fn kind_statistics_outside_bounds_are_rejected() {
    let path = fixture_path("cards/invalid-kind-statistics.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "numeric-bound");
}

#[test]
fn empty_additional_names_are_rejected() {
    let path = fixture_path("cards/invalid-name-matching.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "empty-name");
}

#[test]
fn cost_composition_rejects_a_free_shift() {
    let path = fixture_path("cards/invalid-cost-composition.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "invalid-play-option");
}

#[test]
fn duplicate_gameplay_ids_are_rejected_when_a_definition_loads_twice() {
    let first = fixture_path("cards/parse-bolt.ron");
    let second = fixture_path("cards/parse-bolt.ron");
    let first_card: CardFile = loader::load_card_file(&first).unwrap();
    let second_card: CardFile = loader::load_card_file(&second).unwrap();
    let files = vec![(first, first_card), (second, second_card)];
    let diagnostics = validation::validate_corpus(&files);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "duplicate-definition-id");
}

#[test]
fn semantic_pass_reports_missing_bindings_and_dangling_references() {
    use lorcana_cards::semantic;

    let missing = fixture_path("cards/invalid-missing-binding.ron");
    let card: CardFile = loader::load_card_file(&missing).unwrap();
    let diagnostics = semantic::validate_references(&missing, &card.definition);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "unresolved-binding");

    let dangling = fixture_path("cards/invalid-dangling-reference.ron");
    let card: CardFile = loader::load_card_file(&dangling).unwrap();
    let diagnostics = semantic::validate_references(&dangling, &card.definition);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "unresolved-binding");
}

#[test]
fn registry_construction_runs_the_semantic_pass() {
    use lorcana_cards::registry::CardRegistry;
    use lorcana_core::schema::SetDef;

    let missing = fixture_path("cards/invalid-missing-binding.ron");
    let card: CardFile = loader::load_card_file(&missing).unwrap();
    let manifest: SetDef =
        loader::load_set_manifest(&fixture_path("sets/parse-proof-set.ron")).unwrap();
    let printings =
        loader::load_printings_file(&fixture_path("sets/parse-proof-set-printings.ron")).unwrap();
    let error = CardRegistry::build(
        &[(missing.clone(), card)],
        &[(fixture_path("sets/parse-proof-set.ron"), manifest)],
        &[(fixture_path("sets/parse-proof-set-printings.ron"), printings)],
    )
    .expect_err("semantic failures must block registry construction");
    assert!(error.iter().any(|d| d.code.as_str() == "unresolved-binding"));
}

#[test]
fn printings_files_reject_unsupported_schema_versions() {
    let path = fixture_path("sets/parse-proof-set-printings.ron");
    let mut file: PrintingsFile = loader::load_printings_file(&path).unwrap();
    file.schema_version = SchemaVersion::new(99);
    let diagnostics = validation::validate_printings_file(&path, &file);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnsupportedSchemaVersion]);
    assert!(diagnostics[0].message.contains("99"), "{}", diagnostics[0].message);
}

#[test]
fn an_empty_set_code_is_rejected_through_the_transparent_path() {
    let manifest: SetDef = ron::from_str(
        "SetDef(schema_version: 2, number: 1, code: Some(\"\"), name: \"Empty Code\", \
         release_date: \"2023-08-18\", expected_gameplay_cards: None)",
    )
    .unwrap();
    let path = Path::new("sets/empty-code.ron");
    let diagnostics = validation::validate_set_manifest(path, &manifest);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidSetCode]);
    assert!(diagnostics[0].message.contains("must be non-empty"), "{}", diagnostics[0].message);
}

#[test]
fn a_path_without_a_file_stem_cannot_match_a_definition_id() {
    let card: CardFile =
        loader::load_card_file(&fixture_path("cards/parse-proof-healer.ron")).unwrap();
    let diagnostics = validation::validate_card_file(Path::new("."), &card);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::FilenameMismatch]);
    assert!(diagnostics[0].message.contains("no usable stem"), "{}", diagnostics[0].message);
}

#[test]
fn empty_main_names_additional_names_and_versions_are_rejected() {
    let path = Path::new("cards/parse-proof-healer.ron");

    let mut definition = healer_definition();
    definition.name.name = String::new();
    let diagnostics = validation::validate_card_file(path, &card_file_of(definition));
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::EmptyName && d.message.contains("main name")),
        "{diagnostics:?}"
    );

    let mut definition = healer_definition();
    definition.name.also_named = vec![String::new()];
    let diagnostics = validation::validate_card_file(path, &card_file_of(definition));
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::EmptyName]);
    assert!(
        diagnostics[0].message.contains("additional matching names"),
        "{}",
        diagnostics[0].message
    );

    let mut definition = healer_definition();
    definition.kind =
        CardKind::Character { version: "  ".to_owned(), strength: 2, willpower: 3, lore: 1 };
    let diagnostics = validation::validate_card_file(path, &card_file_of(definition));
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::EmptyName && d.message.contains("version")),
        "{diagnostics:?}"
    );
}

#[test]
fn empty_ink_collections_are_rejected_through_the_transparent_path() {
    let card: CardFile = ron::from_str(
        "CardFile(schema_version: 2, definition: CardDefinition(id: \"empty-inks\", \
         name: CardName(name: \"Empty Inks\", also_named: []), inks: [], cost: 1, \
         inkable: true, kind: Item, classifications: [], text: \"\", keywords: [], \
         abilities: [], effects: [], play_options: []))",
    )
    .unwrap();
    let diagnostics = validation::validate_card_file(Path::new("cards/empty-inks.ron"), &card);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidInkSet]);
    assert!(diagnostics[0].message.contains("must not be empty"), "{}", diagnostics[0].message);
}

#[test]
fn deck_copy_limits_load_from_ron_as_optional_data() {
    let file = |limit: &str| {
        ron::from_str::<CardFile>(&format!(
            "CardFile(schema_version: 2, definition: CardDefinition(id: \"limited-puppy\", \
             name: CardName(name: \"Limited Puppy\", also_named: []), inks: [Amber], cost: 1, \
             inkable: true, kind: Item, classifications: [], text: \"\", keywords: [], \
             abilities: [], effects: [], play_options: []{limit}))"
        ))
        .unwrap()
    };

    let declared = file(", deck_copy_limit: Some(99)");
    assert_eq!(declared.definition.deck_copy_limit, Some(99));

    // The field is additive: files without it keep loading.
    let absent = file("");
    assert_eq!(absent.definition.deck_copy_limit, None);
}

#[test]
fn release_dates_are_shape_and_digit_checked_by_the_public_seam() {
    let manifest = |release_date: &str| SetDef {
        schema_version: SchemaVersion::CURRENT,
        number: SetNumber::new(1).expect("set"),
        code: None,
        name: "Set".to_owned(),
        release_date: release_date.to_owned(),
        expected_gameplay_cards: None,
    };
    let path = Path::new("sets/date-shape.ron");

    // Length-ten strings isolate the separator and digit sub-checks.
    for bad in ["2023/08/18", "2023-08/18", "2023-0a-18", "2023-08-1x"] {
        let diagnostics = validation::validate_set_manifest(path, &manifest(bad));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidReleaseDate], "{bad}");
    }
    assert_eq!(validation::validate_set_manifest(path, &manifest("2023-08-18")), Vec::new());
}

#[test]
fn malformed_ron_and_unreadable_files_report_typed_diagnostics() {
    let error = loader::parse_printings_file(
        Path::new("sets/broken-printings.ron"),
        "PrintingsFile(schema_version: 2, printings: [",
    )
    .unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Parse);
    assert!(error.line.is_some(), "{error:?}");

    let error =
        loader::parse_set_manifest(Path::new("sets/broken-set.ron"), "SetDef(").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Parse);

    let error = loader::load_card_file(Path::new("cards/does-not-exist.ron")).unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Io);
    assert!(error.line.is_none() && error.column.is_none(), "{error:?}");
}

#[test]
fn a_manifest_without_a_file_stem_pairs_with_no_printings_file() {
    let path = fixture_path("cards/parse-proof-healer.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let manifest: SetDef =
        loader::load_set_manifest(&fixture_path("sets/parse-proof-set.ron")).unwrap();
    let printings =
        loader::load_printings_file(&fixture_path("sets/parse-proof-set-printings.ron")).unwrap();
    // A stemless manifest path never enters the by-stem pairing index.
    let error = CardRegistry::build(
        &[(path, card)],
        &[(PathBuf::from("."), manifest)],
        &[(fixture_path("sets/parse-proof-set-printings.ron"), printings)],
    )
    .expect_err("a stemless manifest path cannot be paired by stem");
    let unknown = error
        .iter()
        .find(|diagnostic| diagnostic.code == DiagnosticCode::UnknownSetReference)
        .expect("pairing failure");
    assert!(unknown.message.contains("parse-proof-set"), "{}", unknown.message);
}

#[test]
fn a_printings_file_without_the_printings_suffix_is_reported_and_never_paired() {
    let path = fixture_path("cards/parse-proof-healer.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let manifest: SetDef =
        loader::load_set_manifest(&fixture_path("sets/parse-proof-set.ron")).unwrap();
    let printings =
        loader::load_printings_file(&fixture_path("sets/parse-proof-set-printings.ron")).unwrap();
    // A valid manifest stem without the `-printings` suffix: the naming rule
    // reports it and the join skips it instead of pairing a wrong set.
    let error = CardRegistry::build(
        &[(path, card)],
        &[(fixture_path("sets/parse-proof-set.ron"), manifest)],
        &[(PathBuf::from("sets/parse-proof-set.ron"), printings)],
    )
    .expect_err("the misnamed printings file pairs with nothing");
    let misnamed = error
        .iter()
        .find(|diagnostic| diagnostic.code == DiagnosticCode::FilenameMismatch)
        .expect("naming rule");
    assert!(misnamed.message.contains("-printings"), "{}", misnamed.message);
    assert!(error.iter().any(|diagnostic| diagnostic.code == DiagnosticCode::MissingPrinting));
    assert!(!error.iter().any(|diagnostic| diagnostic.code == DiagnosticCode::UnknownSetReference));
}
