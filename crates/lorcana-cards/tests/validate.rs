//! Structural validation integration: valid fixtures load with zero
//! diagnostics, and each documented structural rejection carries its stable
//! diagnostic code.

use std::path::Path;

use lorcana_cards::loader;
use lorcana_cards::validation::{self, MAX_COST};
use lorcana_core::schema::{CardFile, SetDef};

fn fixture_path(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(rel)
}

#[test]
fn valid_fixtures_produce_no_structural_diagnostics() {
    for rel in [
        "cards/parse-proof-healer.ron",
        "cards/parse-bolt.ron",
        "cards/parse-anthem.ron",
        "cards/parse-lens.ron",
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
fn location_kind_is_rejected_with_a_stable_code() {
    let path = fixture_path("cards/invalid-location-kind.ron");
    let card: CardFile = loader::load_card_file(&path).unwrap();
    let diagnostics = validation::validate_card_file(&path, &card);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code.as_str(), "unsupported-card-kind");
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
