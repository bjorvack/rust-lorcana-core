//! Crosscheck drift-class and exit-code behavior against synthetic
//! registry/snapshot pairs.

use std::path::{Path, PathBuf};

use super::compare;
use crate::snapshot::LorcastPrinting;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardFile, CardKind, CardName, Classification, Ink, InkSet,
    PrintingEntry, PrintingsFile, Rarity, SchemaVersion, SetCode, SetDef, SetNumber,
};

/// One dual-ink, dual-classification character plus a plain item: enough
/// surface for every comparison class.
fn definitions() -> Vec<CardDefinition> {
    vec![
        CardDefinition {
            id: CardDefinitionId::from_full_name("Test Hero \u{2013} Brave").expect("valid id"),
            name: CardName { name: "Test Hero".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber, Ink::Sapphire]).expect("inks"),
            cost: 3,
            inkable: true,
            kind: CardKind::Character {
                version: "Brave".to_owned(),
                strength: 2,
                willpower: 3,
                lore: 1,
            },
            classifications: vec![
                Classification::from_unchecked("Hero".to_owned()),
                Classification::from_unchecked("Floodborn".to_owned()),
            ],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        },
        CardDefinition {
            id: "test-song".parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "Test Song".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Action { song: true },
            classifications: vec![],
            text: "Deal 1 damage to chosen character.".to_owned(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        },
    ]
}

fn registry() -> CardRegistry {
    let files: Vec<(PathBuf, CardFile)> = definitions()
        .into_iter()
        .map(|definition| {
            (
                PathBuf::from(format!("{}.ron", definition.id)),
                CardFile { schema_version: SchemaVersion::CURRENT, definition },
            )
        })
        .collect();
    let manifest = SetDef {
        schema_version: SchemaVersion::CURRENT,
        number: SetNumber::new(99).expect("set number"),
        code: Some(SetCode::new("tst").expect("set code")),
        name: "Crosscheck Test Set".to_owned(),
        release_date: "2026-01-01".to_owned(),
        expected_gameplay_cards: None,
    };
    let printings = vec![
        PrintingEntry {
            definition: CardDefinitionId::from_full_name("Test Hero \u{2013} Brave").expect("id"),
            collector_number: "001".to_owned(),
            rarity: Rarity::Rare,
            language: "en".to_owned(),
        },
        PrintingEntry {
            definition: "test-song".parse::<CardDefinitionId>().expect("id"),
            collector_number: "002".to_owned(),
            rarity: Rarity::Common,
            language: "en".to_owned(),
        },
    ];
    CardRegistry::build_with(
        &files,
        &[(PathBuf::from("set-99.ron"), manifest)],
        &[(
            PathBuf::from("set-99-printings.ron"),
            PrintingsFile { schema_version: SchemaVersion::CURRENT, printings },
        )],
        Strictness::Strict,
    )
    .expect("synthetic catalog builds")
}

/// The snapshot twin of the synthetic registry: same data, different
/// spelling conventions (unpadded collector numbers, singular `ink`).
fn snapshot() -> Vec<LorcastPrinting> {
    vec![
        LorcastPrinting {
            name: "Test Hero".to_owned(),
            version: Some("Brave".to_owned()),
            card_type: vec!["Character".to_owned()],
            cost: 3,
            inkwell: true,
            ink: None,
            inks: Some(vec!["Sapphire".to_owned(), "Amber".to_owned()]),
            strength: Some(2),
            willpower: Some(3),
            lore: Some(1),
            move_cost: None,
            classifications: Some(vec!["Floodborn".to_owned(), "Hero".to_owned()]),
            text: None,
            keywords: vec![],
            collector_number: "1".to_owned(),
            rarity: "Rare".to_owned(),
        },
        LorcastPrinting {
            name: "Test Song".to_owned(),
            version: None,
            card_type: vec!["Action".to_owned(), "Song".to_owned()],
            cost: 2,
            inkwell: true,
            ink: Some("Amber".to_owned()),
            inks: None,
            strength: None,
            willpower: None,
            lore: None,
            move_cost: None,
            classifications: None,
            text: Some(
                "(A character with cost 2 or more can {E} to sing this song for free.) Deal 1 damage to chosen character."
                    .to_owned(),
            ),
            keywords: vec![],
            collector_number: "2".to_owned(),
            rarity: "Common".to_owned(),
        },
    ]
}

fn classes(findings: &[super::Finding]) -> Vec<super::Class> {
    findings.iter().map(|finding| finding.class).collect()
}

#[test]
fn a_matching_snapshot_reports_no_drift() {
    let findings = compare(&registry(), 99, &snapshot());
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn a_mutated_field_is_detected_under_its_class() {
    let registry = registry();

    let mut identity = snapshot();
    identity[0].version = Some("Cowardly".to_owned());
    assert_eq!(classes(&compare(&registry, 99, &identity)), vec![super::Class::Identity]);

    let mut inks = snapshot();
    inks[0].inks = Some(vec!["Sapphire".to_owned()]);
    assert_eq!(classes(&compare(&registry, 99, &inks)), vec![super::Class::Inks]);

    let mut cost = snapshot();
    cost[0].cost = 4;
    assert_eq!(classes(&compare(&registry, 99, &cost)), vec![super::Class::Cost]);

    let mut inkwell = snapshot();
    inkwell[0].inkwell = false;
    assert_eq!(classes(&compare(&registry, 99, &inkwell)), vec![super::Class::Inkwell]);

    let mut type_line = snapshot();
    type_line[1].card_type = vec!["Action".to_owned()];
    assert_eq!(classes(&compare(&registry, 99, &type_line)), vec![super::Class::TypeLine]);

    let mut classifications = snapshot();
    classifications[0].classifications = Some(vec!["Hero".to_owned()]);
    assert_eq!(
        classes(&compare(&registry, 99, &classifications)),
        vec![super::Class::Classifications]
    );

    let mut rarity = snapshot();
    rarity[0].rarity = "Common".to_owned();
    assert_eq!(classes(&compare(&registry, 99, &rarity)), vec![super::Class::Rarity]);

    let mut unrepresentable = snapshot();
    unrepresentable[0].rarity = "Promo".to_owned();
    assert_eq!(classes(&compare(&registry, 99, &unrepresentable)), vec![super::Class::Rarity]);

    let mut reminder = snapshot();
    reminder[1].text = Some("Deal 2 damage to chosen character.".to_owned());
    reminder[0].text = None;
    assert_eq!(classes(&compare(&registry, 99, &reminder)), vec![super::Class::ReminderText]);
}

#[test]
fn a_snapshot_print_without_a_registry_printing_is_a_collector_number_finding() {
    let mut extra = snapshot();
    extra.push(LorcastPrinting {
        name: "Test Hero".to_owned(),
        version: Some("Brave".to_owned()),
        card_type: vec!["Character".to_owned()],
        cost: 3,
        inkwell: true,
        ink: None,
        inks: Some(vec!["Amber".to_owned(), "Sapphire".to_owned()]),
        strength: Some(2),
        willpower: Some(3),
        lore: Some(1),
        move_cost: None,
        classifications: Some(vec!["Hero".to_owned(), "Floodborn".to_owned()]),
        text: Some("Evasive".to_owned()),
        keywords: vec![],
        collector_number: "7".to_owned(),
        rarity: "Enchanted".to_owned(),
    });
    let findings = compare(&registry(), 99, &extra);
    assert_eq!(classes(&findings), vec![super::Class::CollectorNumber]);
    assert!(findings[0].message.contains('7'));
}

#[test]
fn zero_padded_registry_numbers_join_unpadded_snapshot_numbers() {
    // The registry prints "001"/"002"; the snapshot spells "1"/"2". The
    // matching test above already proves the join; this asserts a padded
    // snapshot spelling joins too.
    let mut padded = snapshot();
    padded[0].collector_number = "001".to_owned();
    padded[1].collector_number = "002".to_owned();
    assert!(compare(&registry(), 99, &padded).is_empty());
}

/// The report path: reminder-text-only drift exits zero unstrict and one
/// under `--strict`; gameplay drift is always fatal.
#[test]
fn exit_codes_follow_strictness() {
    let registry = registry();
    let mut reminder = snapshot();
    reminder[1].text = Some("Deal 2 damage to chosen character.".to_owned());
    reminder[0].text = None;
    let findings = compare(&registry, 99, &reminder);
    assert_eq!(super::report(&findings, false), 0);
    assert_eq!(super::report(&findings, true), 1);

    let mut gameplay = snapshot();
    gameplay[0].cost = 9;
    let findings = compare(&registry, 99, &gameplay);
    assert_eq!(super::report(&findings, false), 1);
}

#[test]
fn epic_and_iconic_snapshot_rarities_are_representable() {
    assert_eq!(super::map_rarity("Epic"), Some(Rarity::Epic));
    assert_eq!(super::map_rarity("Iconic"), Some(Rarity::Iconic));
}

// ---------------------------------------------------------------------------
// Completed-set mode: one shared registry, pinned offline snapshots
// ---------------------------------------------------------------------------

use super::{Invocation, Scope};

fn parse_args(args: &[&str]) -> Result<Invocation, String> {
    super::parse(
        &args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>(),
        Path::new("research"),
    )
}

#[test]
fn completed_mode_selects_the_shared_registry_not_in_progress_sets() {
    let invocation = parse_args(&["--completed"]).expect("parses");
    assert_eq!(invocation.scope, Scope::Completed);

    // The completed list is the one shared registry, not a local copy:
    // Sets 1 and 2 are crosschecked, Sets 3 and 4 stay out.
    let sets = lorcana_cards::coverage::devtool::completed_sets();
    assert_eq!(sets, &[1, 2]);
    assert!(!sets.contains(&3) && !sets.contains(&4), "in-progress sets stay out");
}

#[test]
fn completed_mode_rejects_single_set_and_snapshot_options() {
    assert!(parse_args(&["--completed", "--set", "1"]).is_err());
    assert!(parse_args(&["--completed", "--snapshot", "cards.json"]).is_err());
    assert!(parse_args(&["--completed", "--refresh"]).is_err());
}

#[test]
fn single_set_mode_still_requires_a_set_number() {
    assert!(parse_args(&[]).is_err());
    let invocation = parse_args(&["--set", "1"]).expect("parses");
    assert_eq!(invocation.scope, Scope::Single(1));
}

#[test]
fn the_registered_completed_sets_pass_their_pinned_snapshot_crosschecks() {
    // The real offline proof: the catalog registry against the pinned
    // research snapshots of exactly the registered sets. Error-level
    // findings fail; reminder-text findings stay warnings.
    let (registry, _) = crate::load_catalog(&crate::default_cards_dir()).expect("catalog loads");
    let research_root = crate::import_set::default_research_dir();
    for &set in lorcana_cards::coverage::devtool::completed_sets() {
        let snapshot = super::load_snapshot(&research_root, set).expect("pinned snapshot loads");
        let findings = compare(&registry, set, &snapshot.printings);
        let errors: Vec<_> =
            findings.iter().filter(|finding| finding.class != super::Class::ReminderText).collect();
        assert!(errors.is_empty(), "set {set} has error-level findings: {errors:?}");
    }
}
