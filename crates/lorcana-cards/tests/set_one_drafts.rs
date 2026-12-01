//! Schema validation for machine-drafted clauses: every draft in the
//! generated `cards/sets/set-1-drafts.ron` must parse through the real
//! effect and ability serde types (add-set-one-content task 7.1). Drafts
//! are suggestions for human review; this test only guarantees they stay
//! syntactically and structurally valid, not that they are correct.

use std::path::Path;

use serde::Deserialize;

use lorcana_core::expression::{AbilityExpr, EffectExpr};

fn drafts_path() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("cards")
        .join("sets")
        .join("set-1-drafts.ron")
        .canonicalize()?)
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct DraftCatalog {
    drafts: Vec<CardDraft>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CardDraft {
    id: String,
    clauses: Vec<DraftClause>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct DraftClause {
    text: String,
    target: DraftTarget,
    ron: String,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
enum DraftTarget {
    Effects,
    Abilities,
}

fn load_drafts() -> Result<DraftCatalog, Box<dyn std::error::Error>> {
    Ok(ron::from_str(&std::fs::read_to_string(drafts_path()?)?)?)
}

#[test]
fn every_draft_clause_parses_through_the_real_types() {
    let catalog = load_drafts().unwrap();
    assert!(!catalog.drafts.is_empty(), "drafts file is empty");

    let mut clauses = 0;
    for draft in &catalog.drafts {
        assert!(!draft.id.is_empty(), "draft without a card id");
        assert!(!draft.clauses.is_empty(), "draft for {} has no clauses", draft.id);
        for clause in &draft.clauses {
            let parsed: Result<String, ron::error::SpannedError> = match clause.target {
                DraftTarget::Effects => {
                    ron::from_str::<EffectExpr>(&clause.ron).map(|_| String::new())
                }
                DraftTarget::Abilities => {
                    ron::from_str::<AbilityExpr>(&clause.ron).map(|_| String::new())
                }
            };
            let effect_kind = match clause.target {
                DraftTarget::Effects => "EffectExpr",
                DraftTarget::Abilities => "AbilityExpr",
            };
            if let Err(error) = parsed {
                panic!(
                    "draft clause for {} does not parse as {effect_kind}: {error}; ron: {}; text: {}",
                    draft.id, clause.ron, clause.text
                );
            }
            clauses += 1;
        }
    }
    assert!(clauses > 0);
}

/// A draft whose wording says "opposing" must never render `owner: Any`:
/// that is the dropped-qualifier bug that produced the Anna data error
/// (fix-card-data-text-fidelity task 1.3).
#[test]
fn opposing_wording_never_renders_owner_any() {
    let catalog = load_drafts().unwrap();
    for draft in &catalog.drafts {
        for clause in &draft.clauses {
            if clause.text.to_lowercase().contains("opposing") {
                assert!(
                    !clause.ron.contains("owner: Any"),
                    "draft for {} says 'opposing' but renders owner: Any; text: {}; ron: {}",
                    draft.id,
                    clause.text,
                    clause.ron
                );
            }
        }
    }
}
