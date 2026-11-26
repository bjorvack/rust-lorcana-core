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
