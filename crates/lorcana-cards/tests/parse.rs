//! Parse verification for the RON loader: minimal valid character, action,
//! song, and item fixtures parse, and malformed or unknown-field fixtures
//! fail with located parse diagnostics.

use std::path::{Path, PathBuf};

use lorcana_cards::diagnostics::{self, DiagnosticCode};
use lorcana_cards::loader::{self};
use lorcana_core::expression::{AbilityExpr, EffectExpr, Keyword};
use lorcana_core::schema::{
    CardDefinitionId, CardFile, CardKind, PrintingEntry, PrintingsFile, Rarity, SchemaVersion,
    SetDef,
};

fn fixture_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(rel)
}

fn load_card(rel: &str) -> Result<CardFile, diagnostics::Diagnostic> {
    loader::load_card_file(&fixture_path(rel))
}

#[test]
fn character_fixture_parses_with_triggered_removal_binding() {
    let card = load_card("cards/parse-proof-healer.ron").unwrap();
    assert_eq!(card.definition.id.as_str(), "parse-proof-healer");
    assert_eq!(card.definition.full_name(), "Parse Proof \u{2013} Healer");
    assert_eq!(card.definition.expected_id(), Ok(card.definition.id.clone()));
    assert_eq!(card.definition.keywords, vec![Keyword::Rush]);
    let [AbilityExpr::Triggered(triggered)] = &card.definition.abilities[..] else {
        panic!("expected one triggered ability");
    };
    let EffectExpr::Sequence(clauses) = &triggered.effect else {
        panic!("expected a sequence of clauses");
    };
    assert_eq!(clauses.len(), 2);
}

#[test]
fn action_fixture_parses_with_damage_effect() {
    let card = load_card("cards/parse-bolt.ron").unwrap();
    assert_eq!(card.definition.kind, CardKind::Action { song: false });
    assert_eq!(card.definition.effects.len(), 1);
}

#[test]
fn song_fixture_parses_with_per_player_draw() {
    let card = load_card("cards/parse-anthem.ron").unwrap();
    let CardKind::Action { song } = card.definition.kind else {
        panic!("expected an action kind");
    };
    assert!(song);
}

#[test]
fn item_fixture_parses_minimally() {
    let card = load_card("cards/parse-lens.ron").unwrap();
    assert_eq!(card.definition.kind, CardKind::Item);
    assert_eq!(card.definition.keywords, Vec::new());
}

#[test]
fn set_manifest_parses_with_code_and_expected_inventory() {
    let manifest: SetDef = loader::load_set_manifest(&fixture_path("sets/parse-proof-set.ron"))
        .expect("valid manifest");
    assert_eq!(manifest.number.get(), 1);
    assert_eq!(manifest.code.as_ref().map(lorcana_core::schema::SetCode::as_str), Some("pft"));
    assert_eq!(manifest.expected_gameplay_cards, Some(4));
}

#[test]
fn malformed_ron_fails_with_parse_diagnostic_and_location() {
    let error = loader::load_card_file(&fixture_path("cards/parse-malformed.ron"))
        .expect_err("malformed fixture must fail");
    assert_eq!(error.code, DiagnosticCode::Parse);
    assert!(error.line.is_some());
    assert!(error.column.is_some());
}

#[test]
fn unknown_field_is_rejected_at_parse() {
    let error = loader::load_card_file(&fixture_path("cards/parse-unknown-field.ron"))
        .expect_err("unknown field must fail");
    assert_eq!(error.code, DiagnosticCode::Parse);
}

#[test]
fn unknown_keyword_is_rejected_at_parse() {
    let error = loader::load_card_file(&fixture_path("cards/parse-unknown-keyword.ron"))
        .expect_err("unknown keyword must fail before runtime use");
    assert_eq!(error.code, DiagnosticCode::Parse);
}

/// A sample printings file for the serde round-trip tests.
fn printings_sample(definition: CardDefinitionId) -> PrintingsFile {
    PrintingsFile {
        schema_version: SchemaVersion::CURRENT,
        printings: vec![PrintingEntry {
            definition,
            collector_number: "200".to_owned(),
            rarity: Rarity::Uncommon,
            language: "en".to_owned(),
        }],
    }
}

#[test]
fn printings_file_round_trips_through_serde() {
    let file = printings_sample("smash".parse().expect("valid id"));
    let text = ron::to_string(&file).expect("serializes");
    let parsed: PrintingsFile = ron::from_str(&text).expect("parses back");
    assert_eq!(parsed, file);
}

#[test]
fn card_file_rejects_embedded_printings() {
    // Printings moved to per-set files; a definition file carrying them is
    // an unknown field, so the old layout cannot load silently.
    let embedded = "CardFile(schema_version:2,definition:CardDefinition(id:\"smash\",name:CardName(name:\"Smash\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Action(song:false),classifications:[]),printings:[Printing(set:1,collector_number:\"200\",rarity:Uncommon,language:\"en\")])";
    assert!(ron::from_str::<CardFile>(embedded).is_err());
}

#[test]
fn printings_file_rejects_unknown_fields() {
    let text =
        ron::to_string(&printings_sample("smash".parse().expect("valid id"))).expect("serializes");
    let with_set = text.replace("collector_number:", "set: 1, collector_number:");
    assert!(ron::from_str::<PrintingsFile>(&with_set).is_err(), "per-printing set is gone");
    let with_top = text.replace("printings:", "set: 1, printings:");
    assert!(ron::from_str::<PrintingsFile>(&with_top).is_err(), "no file-level set field");
}
