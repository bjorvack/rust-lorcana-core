//! Display-text fidelity audits over the real Set 1 catalog
//! (fix-card-data-text-fidelity tasks 3.0-3.2).
//!
//! The ability-name count check is a hard failure (design decision 4):
//! every ALL-CAPS printed ability name in `text` must be covered by at
//! least one encoded ability or effect, so a missing encoding like
//! Mickey's CEASELESS WORKER cannot be invisible. The word-to-field audit
//! is advisory with a checked-in allowlist (design decision 1): a scan of
//! `text` outside reminder parentheses requires the matching typed field,
//! and a hit may be allowlisted with a non-empty `interpretation` in the
//! coverage matrix so every exception carries a reason.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::CardDefinition;

use support::load_registry;

fn definitions() -> Vec<CardDefinition> {
    let registry: CardRegistry = load_registry();
    registry.definitions().cloned().collect()
}

fn allowlisted_ids() -> BTreeSet<String> {
    #[derive(Deserialize, Debug)]
    #[serde(deny_unknown_fields)]
    struct CoverageMatrix {
        entries: Vec<CoverageEntry>,
    }

    #[derive(Deserialize, Debug)]
    #[serde(deny_unknown_fields)]
    struct CoverageEntry {
        id: String,
        #[serde(default)]
        #[expect(dead_code)]
        family: String,
        #[serde(default)]
        #[expect(dead_code)]
        status: String,
        #[serde(default)]
        #[expect(dead_code)]
        reference: String,
        #[serde(default)]
        interpretation: Option<String>,
        #[serde(default)]
        #[expect(dead_code)]
        tests: Vec<String>,
    }

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("cards")
        .join("sets")
        .join("set-1-coverage.ron");
    let matrix: CoverageMatrix = ron::from_str(&std::fs::read_to_string(path).expect("coverage"))
        .expect("coverage matrix parses");
    matrix
        .entries
        .into_iter()
        .filter(|entry| entry.interpretation.as_deref().is_some_and(|text| !text.is_empty()))
        .map(|entry| entry.id)
        .collect()
}

/// ALL-CAPS printed ability names, one per text line, taken from the
/// leading token run before the first mixed-case word. Keyword reminder
/// lines start with a mixed-case keyword name and never match.
fn ability_headers(text: &str) -> Vec<String> {
    let mut headers = Vec::new();
    for line in text.split('\n') {
        let mut header: Vec<&str> = Vec::new();
        for token in line.split_whitespace() {
            let has_letter = token.chars().any(|c| c.is_ascii_alphabetic());
            let all_upper =
                token.chars().all(|c| !c.is_ascii_alphabetic() || c.is_ascii_uppercase());
            if has_letter && all_upper {
                header.push(token.trim_end_matches(['!', '.', '?', ',', ':']));
            } else {
                break;
            }
        }
        if !header.is_empty() {
            headers.push(header.join(" "));
        }
    }
    headers
}

/// One printed ability name may cover several encoded abilities (the
/// "when you play and whenever he quests" wording family), so the count
/// check only requires every printed name to have at least one encoding.
#[test]
fn every_printed_ability_name_has_an_encoded_ability_or_effect() {
    for definition in definitions() {
        let headers = ability_headers(&definition.rules_text());
        let encoded = definition.abilities.len() + definition.effects.len();
        assert!(
            headers.len() <= encoded,
            "{} prints {} ability name(s) {:?} but encodes {} ability/effect(s)",
            definition.id,
            headers.len(),
            headers,
            encoded
        );
    }
}

/// Reminder text (keyword explanations in parentheses) is generated
/// wording, not card-specific semantics, so the audit skips it.
fn strip_reminder_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Removes wording the audit must not read as a selection qualifier:
/// printed ability names (names carry no ownership semantics and are
/// covered by the count check), "during your turn" timing phrases, and
/// "the other" card-ordering phrasing ("put one ... and the other ...").
fn strip_non_qualifier_wording(text: &str) -> String {
    let mut out = String::new();
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        let mut stripped = false;
        if let Some(header) = ability_headers(line).first() {
            if trimmed.starts_with(header.as_str()) {
                // Drop the leading ALL-CAPS name run; keep the rules text.
                let rest = trimmed[header.len()..].trim_start();
                if !rest.is_empty() {
                    out.push_str(rest);
                    stripped = true;
                }
            }
        }
        if !stripped {
            out.push_str(trimmed);
        }
        out.push('\n');
    }
    out.replace("your turn", "the turn").replace("the other ", "")
}

/// Word-boundary match so "another" does not satisfy the "other" rule.
fn contains_word(text: &str, word: &str) -> bool {
    let mut matched = false;
    let mut start = 0;
    while let Some(index) = text[start..].find(word) {
        let absolute = start + index;
        let end = absolute + word.len();
        let before_ok =
            text[..absolute].chars().next_back().map_or(true, |c| !c.is_ascii_alphabetic());
        let after_ok = text[end..].chars().next().map_or(true, |c| !c.is_ascii_alphabetic());
        if before_ok && after_ok {
            matched = true;
            break;
        }
        start = absolute + 1;
    }
    matched
}

/// The word-to-field table from design decision 2. The markers are
/// substrings of the typed data serialized to RON, so the audit never
/// depends on a particular struct field path. "may" is satisfied either by
/// an `Optional` effect or by an `UpTo` quantity selection (both encode a
/// player option); "another"/"other" are satisfied by any non-source
/// reference shape (`exclude`, challenge participation, or
/// `OtherThanSource`).
fn word_to_field_markers() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("opposing", vec!["Opponent", "OpposingCharacter"]),
        ("may", vec!["Optional(", "UpTo("]),
        ("up to", vec!["UpTo("]),
        // `AnotherControlledVictim` is the typed "one of your other
        // characters" trigger participation.
        ("your", vec!["You", "AnotherControlledVictim"]),
        (
            "another",
            vec![
                "exclude",
                "OtherThanSource",
                "AnotherControlledVictim",
                "CharacterBanishedInChallenge",
            ],
        ),
        (
            "other",
            vec![
                "exclude",
                "OtherThanSource",
                "AnotherControlledVictim",
                "CharacterBanishedInChallenge",
            ],
        ),
    ]
}

/// The definition without display text, so a marker can only be satisfied
/// by typed data: printed text such as a Shift reminder's "You may pay"
/// would otherwise satisfy the "your" rule by itself.
fn typed_data(definition: &CardDefinition) -> CardDefinition {
    use lorcana_core::expression::AbilityExpr;
    let mut typed = definition.clone();
    typed.text.clear();
    for ability in &mut typed.abilities {
        match ability {
            AbilityExpr::Triggered(ability) => (ability.name, ability.text) = (None, None),
            AbilityExpr::Activated(ability) => (ability.name, ability.text) = (None, None),
            AbilityExpr::Static(ability) => (ability.name, ability.text) = (None, None),
            AbilityExpr::Replacement(ability) => (ability.name, ability.text) = (None, None),
            AbilityExpr::Unencoded { name, text, .. } => {
                name.clear();
                text.clear();
            }
        }
    }
    typed
}

#[test]
fn wording_trigger_words_have_matching_typed_fields() {
    let allowlist = allowlisted_ids();
    let mut failures = Vec::new();
    let mut allowlisted_hits = Vec::new();
    for definition in definitions() {
        let text = strip_non_qualifier_wording(&strip_reminder_text(&definition.rules_text()))
            .to_lowercase();
        if text.trim().is_empty() {
            continue;
        }
        let serialized = ron::to_string(&typed_data(&definition)).expect("serialize definition");
        for (word, markers) in word_to_field_markers() {
            if !contains_word(&text, word) {
                continue;
            }
            if markers.iter().any(|marker| serialized.contains(marker)) {
                continue;
            }
            if allowlist.contains(definition.id.as_str()) {
                allowlisted_hits.push(format!("{}: {word:?}", definition.id));
                continue;
            }
            failures.push(format!(
                "{} says {word:?} but the encoded data has none of {markers:?}",
                definition.id
            ));
        }
    }
    // Visible so the allowlist cannot silently grow without review.
    if !allowlisted_hits.is_empty() {
        println!("allowlisted audit hits ({}):", allowlisted_hits.len());
        for hit in &allowlisted_hits {
            println!("  {hit}");
        }
    }
    assert!(
        failures.is_empty(),
        "{} wording-versus-data audit hit(s); fix the data or record an interpretation \
         in the coverage matrix:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
