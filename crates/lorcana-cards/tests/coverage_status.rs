//! Coverage-matrix status derivation and display spellings, driven with
//! synthetic entries and synthetic test-source bodies so no real catalog
//! status is involved (docs/testing.md: statuses are checked against fresh
//! evidence; `Pending` needs an unencoded placeholder, `Verified` needs a
//! referenced test body that mentions the quoted definition ID).

use std::collections::BTreeMap;

use lorcana_cards::coverage::{CoverageEntry, CoverageMatrix, Family, Status};

fn entry(id: &str, families: Vec<Family>, tests: Vec<&str>) -> CoverageEntry {
    CoverageEntry {
        id: id.to_owned(),
        family: families,
        status: Status::Verified,
        reference: "TFC 001".to_owned(),
        interpretation: None,
        tests: tests.into_iter().map(str::to_owned).collect(),
    }
}

#[test]
fn every_status_and_family_spells_its_ron_tag() {
    for (status, expected) in
        [(Status::Pending, "Pending"), (Status::Encoded, "Encoded"), (Status::Verified, "Verified")]
    {
        assert_eq!(status.as_str(), expected);
        assert_eq!(status.to_string(), expected);
    }

    for (family, expected) in [
        (Family::Vanilla, "Vanilla"),
        (Family::Damage, "Damage"),
        (Family::Healing, "Healing"),
        (Family::DrawDiscard, "DrawDiscard"),
        (Family::Banish, "Banish"),
        (Family::Lore, "Lore"),
        (Family::Movement, "Movement"),
        (Family::ReadyExert, "ReadyExert"),
        (Family::Stats, "Stats"),
        (Family::KeywordGrant, "KeywordGrant"),
        (Family::Bodyguard, "Bodyguard"),
        (Family::Challenger, "Challenger"),
        (Family::Evasive, "Evasive"),
        (Family::Reckless, "Reckless"),
        (Family::Rush, "Rush"),
        (Family::Singer, "Singer"),
        (Family::Support, "Support"),
        (Family::Ward, "Ward"),
        (Family::Unclassified, "Unclassified"),
    ] {
        assert_eq!(family.as_str(), expected);
        assert_eq!(family.to_string(), expected);
    }
}

#[test]
fn synthetic_matrices_parse_with_multiple_families_and_reject_unknown_values() {
    let matrix: CoverageMatrix = ron::from_str(
        "CoverageMatrix(entries: [CoverageEntry(id: \"sample\", family: [Damage, Lore], \
         status: Encoded, reference: \"TFC 001\", interpretation: None, \
         tests: [\"set_one_behavior::exercises_sample\"])])",
    )
    .expect("synthetic matrix parses");
    assert_eq!(matrix.entries.len(), 1);
    assert_eq!(matrix.entries[0].family, vec![Family::Damage, Family::Lore]);
    assert_eq!(matrix.entries[0].status, Status::Encoded);

    // Unknown fields, statuses, and families are all data errors.
    for malformed in [
        "CoverageMatrix(entries: [CoverageEntry(id: \"sample\", family: [Damage], \
         status: Encoded, reference: \"TFC 001\", interpretation: None, tests: [], \
         note: \"surprise\")])",
        "CoverageMatrix(entries: [CoverageEntry(id: \"sample\", family: [Damage], \
         status: Authored, reference: \"TFC 001\", interpretation: None, tests: [])])",
        "CoverageMatrix(entries: [CoverageEntry(id: \"sample\", family: [Teleport], \
         status: Encoded, reference: \"TFC 001\", interpretation: None, tests: [])])",
    ] {
        let error = ron::from_str::<CoverageMatrix>(malformed).expect_err("malformed matrix");
        let rendered = error.to_string();
        assert!(
            rendered.contains("note")
                || rendered.contains("Authored")
                || rendered.contains("Teleport"),
            "{rendered}"
        );
    }
}

#[test]
fn observed_status_transitions_follow_the_evidence() {
    let entry = entry(
        "sample",
        vec![Family::DrawDiscard],
        vec!["set_one_behavior::without_evidence", "set_one_behavior::exercises_sample"],
    );
    let mut bodies = BTreeMap::new();

    // No bodies at all: the referenced tests prove nothing yet.
    assert_eq!(entry.observed_status(false, &bodies), Status::Encoded);

    // A body that exists but never mentions the quoted definition ID is not
    // evidence that the test exercises the card.
    bodies.insert(
        "set_one_behavior::without_evidence".to_owned(),
        "scenario.card_in_play(\"other-card\", ...)".to_owned(),
    );
    bodies.insert(
        "set_one_behavior::exercises_sample".to_owned(),
        "an unrelated body without the identifier".to_owned(),
    );
    assert_eq!(entry.observed_status(false, &bodies), Status::Encoded);

    // The quoted definition ID in any referenced body is the evidence.
    bodies.insert(
        "set_one_behavior::exercises_sample".to_owned(),
        "scenario.card_in_play(\"sample\", p1(), \"sample\")".to_owned(),
    );
    assert_eq!(entry.observed_status(false, &bodies), Status::Verified);

    // A placeholder always regresses the card to Pending, verified or not.
    assert_eq!(entry.observed_status(true, &bodies), Status::Pending);
}

#[test]
fn the_quoted_id_must_be_the_definition_id_not_a_substring() {
    // "sampling" contains "sample" but not the quoted form `"sample"`.
    let entry = entry("sample", vec![Family::Stats], vec!["behavior_clauses::near_miss"]);
    let bodies = BTreeMap::from([(
        "behavior_clauses::near_miss".to_owned(),
        "scenario.card_in_play(\"sampling\", ...)".to_owned(),
    )]);
    assert_eq!(entry.observed_status(false, &bodies), Status::Encoded);
}
