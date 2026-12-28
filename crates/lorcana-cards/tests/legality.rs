//! Deck-legality behavior: `FormatRules` diagnostics, format snapshots,
//! and the card-defined modification pipeline (openspec
//! `add-ai-arena-foundation`, capability `deck-legality`).

#![expect(clippy::expect_used, reason = "integration fixtures unwrap setup values")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_cards::legality::{
    DeckDiagnostic, DeckDiagnosticCode, DeckEntry, DeckList, DeckModification, FormatRules,
    FormatSnapshot, LegalityStatus,
};
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardFile, CardKind, CardName, Classification, Ink, InkSet,
    PrintingEntry, PrintingsFile, Rarity, SchemaVersion, SetCode, SetDef, SetNumber,
};

/// The synthetic exempted classification. "Hunny" itself is not yet in the
/// known-value registry (it arrives with later sets), so the CR 1.10.1.3
/// examples are exercised against a classification the catalog knows.
const EXEMPTED: &str = "Ally";

/// A synthetic one-set catalog built through the real registry validation.
struct Catalog {
    registry: CardRegistry,
}

impl Catalog {
    fn build(definitions: &[CardDefinition]) -> Self {
        let files: Vec<(PathBuf, CardFile)> = definitions
            .iter()
            .map(|definition| {
                (
                    PathBuf::from(format!("{}.ron", definition.id)),
                    CardFile {
                        schema_version: SchemaVersion::CURRENT,
                        definition: definition.clone(),
                    },
                )
            })
            .collect();
        let manifest = SetDef {
            schema_version: SchemaVersion::CURRENT,
            number: SetNumber::new(99).expect("set number"),
            code: Some(SetCode::new("tst").expect("set code")),
            name: "Legality Test Set".to_owned(),
            release_date: "2026-01-01".to_owned(),
            expected_gameplay_cards: None,
        };
        let printings = definitions
            .iter()
            .enumerate()
            .map(|(index, definition)| PrintingEntry {
                definition: definition.id.clone(),
                collector_number: format!("{:03}", index + 1),
                rarity: Rarity::Common,
                language: "en".to_owned(),
            })
            .collect();
        let registry = CardRegistry::build_with(
            &files,
            &[(PathBuf::from("set-99.ron"), manifest)],
            &[(
                PathBuf::from("set-99-printings.ron"),
                PrintingsFile { schema_version: SchemaVersion::CURRENT, printings },
            )],
            Strictness::Strict,
        )
        .expect("synthetic catalog builds");
        Self { registry }
    }
}

fn item(id: &str, ink: Ink, classifications: &[&str]) -> CardDefinition {
    CardDefinition {
        id: id.parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: id.to_owned(), also_named: vec![] },
        inks: InkSet::from_vec(vec![ink]).expect("inks"),
        cost: 1,
        inkable: true,
        kind: CardKind::Item,
        classifications: classifications
            .iter()
            .map(|value| Classification::from_unchecked((*value).to_owned()))
            .collect(),
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

fn character(id: &str, inks: &[Ink], classifications: &[&str]) -> CardDefinition {
    let (name, version) = id.split_once("__").unwrap_or((id, "Al"));
    let full_name = format!("{name} \u{2013} {version}");
    CardDefinition {
        id: CardDefinitionId::from_full_name(&full_name).expect("valid id"),
        name: CardName { name: name.to_owned(), also_named: vec![] },
        inks: InkSet::from_vec(inks.to_vec()).expect("inks"),
        cost: 2,
        inkable: true,
        kind: CardKind::Character {
            version: version.to_owned(),
            strength: 1,
            willpower: 2,
            lore: 1,
        },
        classifications: classifications
            .iter()
            .map(|value| Classification::from_unchecked((*value).to_owned()))
            .collect(),
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

fn all_legal_snapshot(registry: &CardRegistry, format: &str) -> FormatSnapshot {
    FormatSnapshot::new(
        format,
        "2026-12-17",
        "test",
        registry
            .definitions()
            .map(|definition| (definition.id.clone(), LegalityStatus::Legal))
            .collect(),
    )
    .expect("snapshot")
}

fn deck(inks: &[Ink], entries: &[(&str, u32)]) -> DeckList {
    DeckList {
        inks: inks.to_vec(),
        entries: entries
            .iter()
            .map(|(slug, copies)| DeckEntry { definition: def_id(slug), copies: *copies })
            .collect(),
    }
}

fn def_id(slug: &str) -> CardDefinitionId {
    slug.parse::<CardDefinitionId>().expect("valid id")
}

fn codes(diagnostics: &[DeckDiagnostic]) -> Vec<DeckDiagnosticCode> {
    diagnostics.iter().map(|diagnostic| diagnostic.code).collect()
}

/// Sixty cards within two inks pass every Constructed check.
#[test]
fn a_valid_sixty_card_deck_passes() {
    let mut definitions: Vec<CardDefinition> =
        (1..=14).map(|index| item(&format!("filler-{index}"), Ink::Amber, &[])).collect();
    definitions.push(item("ruby-filler", Ink::Ruby, &[]));
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let mut entries: Vec<DeckEntry> = (1..=14)
        .map(|index| DeckEntry { definition: def_id(&format!("filler-{index}")), copies: 4 })
        .collect();
    entries.push(DeckEntry { definition: def_id("ruby-filler"), copies: 4 });
    let list = DeckList { inks: vec![Ink::Amber, Ink::Ruby], entries };
    assert_eq!(list.entries.iter().map(|entry| entry.copies).sum::<u32>(), 60);
    FormatRules::standard().validate(&snapshot, &catalog.registry, &list).expect("legal deck");
}

#[test]
fn five_copies_of_one_card_are_rejected() {
    let definitions: Vec<CardDefinition> =
        (1..=15).map(|index| item(&format!("filler-{index}"), Ink::Amber, &[])).collect();
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let entries: Vec<DeckEntry> = (1..=14)
        .map(|index| DeckEntry { definition: def_id(&format!("filler-{index}")), copies: 4 })
        .collect();
    let mut entries = entries;
    entries.push(DeckEntry { definition: def_id("filler-15"), copies: 5 });
    let list = DeckList { inks: vec![Ink::Amber], entries };
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("over the copy limit");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::CopyLimit));
}

/// Separate deck entries of one definition sum before the limit.
///
/// Cross-definition same-full-name grouping (errata siblings sharing one
/// full name) activates when revision-suffixed definitions become
/// expressible through registry validation; grouping already keys on the
/// full printed name, so no legality-side change is needed then.
#[test]
fn separate_entries_of_one_definition_sum_before_the_limit() {
    let definitions: Vec<CardDefinition> =
        (1..=15).map(|index| item(&format!("filler-{index}"), Ink::Amber, &[])).collect();
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let within = DeckList {
        inks: vec![Ink::Amber],
        entries: (1..=14)
            .map(|index| DeckEntry { definition: def_id(&format!("filler-{index}")), copies: 4 })
            .chain([DeckEntry { definition: def_id("filler-15"), copies: 4 }])
            .collect(),
    };
    FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &within)
        .expect("four copies pass");

    let over = DeckList {
        inks: vec![Ink::Amber],
        entries: (1..=14)
            .map(|index| DeckEntry { definition: def_id(&format!("filler-{index}")), copies: 4 })
            .chain([
                DeckEntry { definition: def_id("filler-15"), copies: 2 },
                DeckEntry { definition: def_id("filler-15"), copies: 3 },
            ])
            .collect(),
    };
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &over)
        .expect_err("five copies of one name");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::CopyLimit));
}

#[test]
fn a_deck_below_the_minimum_is_rejected() {
    let definitions: Vec<CardDefinition> =
        (1..=15).map(|index| item(&format!("filler-{index}"), Ink::Amber, &[])).collect();
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let short = DeckList {
        inks: vec![Ink::Amber],
        entries: (1..=14)
            .map(|index| DeckEntry { definition: def_id(&format!("filler-{index}")), copies: 4 })
            .chain([DeckEntry { definition: def_id("filler-15"), copies: 3 }])
            .collect(),
    };
    assert_eq!(short.entries.iter().map(|entry| entry.copies).sum::<u32>(), 59);
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &short)
        .expect_err("below the minimum");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::DeckSize));
}

#[test]
fn three_selected_inks_are_rejected() {
    let definitions = vec![
        item("amber-filler", Ink::Amber, &[]),
        item("ruby-filler", Ink::Ruby, &[]),
        item("steel-filler", Ink::Steel, &[]),
    ];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let list = deck(&[Ink::Amber, Ink::Ruby, Ink::Steel], &[("amber-filler", 60)]);
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("three ink types");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::InkColor));
}

#[test]
fn a_foreign_ink_card_without_an_exemption_is_rejected() {
    let definitions =
        vec![item("amber-filler", Ink::Amber, &[]), item("steel-guest", Ink::Steel, &[])];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let list = deck(&[Ink::Amber], &[("amber-filler", 59), ("steel-guest", 1)]);
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("foreign ink");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::InkColor));
    assert!(diagnostics.iter().any(|diagnostic| diagnostic.message.contains("steel-guest")));
}

/// Rotation (`not_legal`) and an explicit ban are distinct diagnostics.
#[test]
fn rotated_and_banned_statuses_are_distinct_diagnostics() {
    let definitions =
        vec![item("amber-filler", Ink::Amber, &[]), item("steel-guest", Ink::Steel, &[])];
    let catalog = Catalog::build(&definitions);
    let mut statuses: BTreeMap<CardDefinitionId, LegalityStatus> = catalog
        .registry
        .definitions()
        .map(|definition| (definition.id.clone(), LegalityStatus::Legal))
        .collect();
    statuses.insert(def_id("amber-filler"), LegalityStatus::NotLegal);
    statuses.insert(def_id("steel-guest"), LegalityStatus::Banned);
    let snapshot = FormatSnapshot::new("test", "2026-12-17", "test", statuses).expect("snapshot");

    let list = deck(&[Ink::Amber], &[("amber-filler", 30), ("steel-guest", 30)]);
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("both cards illegal");
    let found = codes(&diagnostics);
    assert!(found.contains(&DeckDiagnosticCode::NotLegalInFormat));
    assert!(found.contains(&DeckDiagnosticCode::BannedInFormat));
}

#[test]
fn an_unknown_status_value_fails_the_snapshot_load() {
    let path = temp_ron(
        "unknown-status",
        "(\n    format: \"test\",\n    fetched: \"2026-12-17\",\n    source: \"test\",\n    \
         content_sha256: \"00\",\n    statuses: { \"amber-filler\": \"banned-forever\" },\n)\n",
    );
    let error = FormatSnapshot::load(&path).expect_err("unknown status value");
    assert!(error.contains("unknown legality status"), "{error}");
}

#[test]
fn a_tampered_snapshot_fails_its_integrity_check() {
    // Valid statuses under a deliberately wrong recorded hash.
    let path = temp_ron(
        "tampered",
        "(\n    format: \"test\",\n    fetched: \"2026-12-17\",\n    source: \"test\",\n    \
         content_sha256: \"0000000000000000000000000000000000000000000000000000000000000000\",\n    \
         statuses: { \"amber-filler\": \"legal\" },\n)\n",
    );
    let error = FormatSnapshot::load(&path).expect_err("hash mismatch");
    assert!(error.contains("content hash mismatch"), "{error}");
}

fn temp_ron(name: &str, content: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!("lorcana-legality-{name}.ron"));
    std::fs::write(&path, content).expect("write temp snapshot");
    path
}

// --- Card-defined modifications (CR 1.10.1.3) ----------------------------

/// Microbots pattern: the override lifts the copy limit for its own full
/// name while the card is present; without the override the standard limit
/// applies again.
#[test]
fn a_copy_limit_override_permits_more_copies_while_present() {
    let mut rules = FormatRules::standard();
    rules.minimum_deck_size = 12;
    let definitions = vec![item("microbots", Ink::Sapphire, &[])];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");
    let list = deck(&[Ink::Sapphire], &[("microbots", 12)]);

    let diagnostics = rules
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("without the override twelve copies exceed the limit");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::CopyLimit));

    rules
        .card_modifications
        .insert(def_id("microbots"), vec![DeckModification::CopyLimitOverride { limit: None }]);
    rules.validate(&snapshot, &catalog.registry, &list).expect("the override permits any number");
}

/// Christopher Robin – Hunny Sage pattern: a classification-filtered ink
/// exemption admits foreign-ink cards of that classification and nothing
/// else.
#[test]
fn an_ink_exemption_admits_only_its_classification() {
    let mut rules = FormatRules::standard();
    rules.minimum_deck_size = 3;
    // Dual-ink adjuster (the CR example is Amethyst/Sapphire); the deck
    // selects both its inks.
    let definitions = vec![
        character("Party Host__Al", &[Ink::Amber, Ink::Sapphire], &[]),
        item("ally-guest", Ink::Steel, &[EXEMPTED]),
        item("stranger", Ink::Steel, &[]),
    ];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");
    rules.card_modifications.insert(
        def_id("party-host-al"),
        vec![DeckModification::InkExemption { classification: EXEMPTED.to_owned() }],
    );

    let list = deck(
        &[Ink::Amber, Ink::Sapphire],
        &[("party-host-al", 1), ("ally-guest", 1), ("stranger", 1)],
    );
    let diagnostics = rules
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("the stranger is foreign-ink without an exemption");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::InkColor));
    assert!(diagnostics.iter().any(|diagnostic| diagnostic.message.contains("stranger")));
    assert!(!diagnostics.iter().any(|diagnostic| diagnostic.message.contains("ally-guest")));

    let without_stranger =
        deck(&[Ink::Amber, Ink::Sapphire], &[("party-host-al", 1), ("ally-guest", 2)]);
    rules
        .validate(&snapshot, &catalog.registry, &without_stranger)
        .expect("the exempted classification enters freely");
}

/// The CR 1.10.1.3 seed rule: an adjusting card that itself fails the ink
/// check ("could not be included in the first place") grants nothing.
#[test]
fn an_adjuster_outside_the_deck_inks_grants_no_exemption() {
    let mut rules = FormatRules::standard();
    rules.minimum_deck_size = 3;
    // The dual-ink Amber/Sapphire adjuster sits in an Amber-only deck, so
    // its own ink check fails and its exemption stays inactive.
    let definitions = vec![
        character("Party Host__Al", &[Ink::Amber, Ink::Sapphire], &[]),
        item("ally-guest", Ink::Steel, &[EXEMPTED]),
        item("amber-filler", Ink::Amber, &[]),
    ];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");
    rules.card_modifications.insert(
        def_id("party-host-al"),
        vec![DeckModification::InkExemption { classification: EXEMPTED.to_owned() }],
    );

    let list = deck(&[Ink::Amber], &[("party-host-al", 1), ("ally-guest", 1), ("amber-filler", 1)]);
    let diagnostics = rules
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("the adjuster itself is foreign-ink");
    let found = codes(&diagnostics);
    assert!(found.contains(&DeckDiagnosticCode::InkColor));
    assert!(diagnostics.iter().any(|diagnostic| diagnostic.message.contains("party-host-al")));
    assert!(diagnostics.iter().any(|diagnostic| diagnostic.message.contains("ally-guest")));
}

/// Chaining: an exemption admits a card whose own copy-limit override then
/// applies. With too few rounds the pipeline reports non-convergence
/// instead of pretending.
#[test]
fn chained_modifications_converge_and_the_round_bound_is_enforced() {
    let mut rules = FormatRules::standard();
    rules.minimum_deck_size = 3;
    let definitions = vec![
        character("Party Host__Al", &[Ink::Amber, Ink::Sapphire], &[]),
        item("ally-stacker", Ink::Steel, &[EXEMPTED]),
        item("amber-filler", Ink::Amber, &[]),
    ];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");
    rules.card_modifications.insert(
        def_id("party-host-al"),
        vec![DeckModification::InkExemption { classification: EXEMPTED.to_owned() }],
    );
    rules
        .card_modifications
        .insert(def_id("ally-stacker"), vec![DeckModification::CopyLimitOverride { limit: None }]);

    let list = deck(
        &[Ink::Amber, Ink::Sapphire],
        &[("party-host-al", 1), ("ally-stacker", 6), ("amber-filler", 1)],
    );

    let mut bounded = rules.clone();
    bounded.max_modifier_rounds = 1;
    let diagnostics = bounded
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("one round cannot converge a two-deep chain");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::RuleModifierCycle));

    rules.validate(&snapshot, &catalog.registry, &list).expect("the chain converges");
}

// --- Definition-declared deck copy limits ---------------------------------

/// 99 Puppies pattern: the definition declares its own deck copy limit;
/// the deck is legal up to the declared amount and nowhere past it.
#[test]
fn a_declared_deck_copy_limit_is_honored_up_to_its_amount() {
    let mut definitions: Vec<CardDefinition> =
        (1..=15).map(|index| item(&format!("filler-{index}"), Ink::Amber, &[])).collect();
    let mut puppies = item("dalmatian-puppy-tail-wagger", Ink::Amber, &[]);
    puppies.deck_copy_limit = Some(99);
    definitions.push(puppies);
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    // Five copies: over the default four, within the declared 99.
    let five = DeckList {
        inks: vec![Ink::Amber],
        entries: (1..=14)
            .map(|index| DeckEntry { definition: def_id(&format!("filler-{index}")), copies: 4 })
            .chain([DeckEntry { definition: def_id("dalmatian-puppy-tail-wagger"), copies: 5 }])
            .collect(),
    };
    assert_eq!(five.entries.iter().map(|entry| entry.copies).sum::<u32>(), 61);
    FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &five)
        .expect("five copies are within the declared limit");

    // Exactly the declared amount is still legal.
    let at_limit = deck(&[Ink::Amber], &[("dalmatian-puppy-tail-wagger", 99)]);
    FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &at_limit)
        .expect("the declared limit itself is legal");

    // One past it is not.
    let over = deck(&[Ink::Amber], &[("dalmatian-puppy-tail-wagger", 100)]);
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &over)
        .expect_err("past the declared limit");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::CopyLimit));
}

/// The declared limit is per definition: a card without one keeps the
/// 4-copy default even in a deck that also carries a declared-limit card.
#[test]
fn a_definition_without_a_declared_limit_keeps_the_default() {
    let mut definitions: Vec<CardDefinition> =
        (1..=14).map(|index| item(&format!("filler-{index}"), Ink::Amber, &[])).collect();
    let mut puppies = item("dalmatian-puppy-tail-wagger", Ink::Amber, &[]);
    puppies.deck_copy_limit = Some(99);
    definitions.push(puppies);
    definitions.push(item("plain-filler", Ink::Amber, &[]));
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let list = deck(
        &[Ink::Amber],
        &[
            ("dalmatian-puppy-tail-wagger", 5),
            ("plain-filler", 5),
            ("filler-1", 4),
            ("filler-2", 4),
            ("filler-3", 4),
            ("filler-4", 4),
            ("filler-5", 4),
            ("filler-6", 4),
            ("filler-7", 4),
            ("filler-8", 4),
            ("filler-9", 4),
            ("filler-10", 4),
            ("filler-11", 4),
            ("filler-12", 4),
            ("filler-13", 4),
        ],
    );
    assert_eq!(list.entries.iter().map(|entry| entry.copies).sum::<u32>(), 62);
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("five copies of the undeclared card exceed the default");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::CopyLimit));
    assert!(diagnostics.iter().any(|diagnostic| diagnostic.message.contains("plain-filler")));
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.message.contains("dalmatian-puppy-tail-wagger") }),
        "the declared-limit card is within its allowance"
    );
}

/// CR 1.10.1.3 seed rule: a declared allowance applies only if the card
/// could be included in the first place — a foreign-ink carrier grants no
/// relaxation, so its copies over the default are reported too.
#[test]
fn a_declared_limit_outside_the_deck_inks_grants_no_relaxation() {
    let mut puppies = item("dalmatian-puppy-tail-wagger", Ink::Steel, &[]);
    puppies.deck_copy_limit = Some(99);
    let definitions = vec![item("amber-filler", Ink::Amber, &[]), puppies];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");

    let list = deck(&[Ink::Amber], &[("amber-filler", 55), ("dalmatian-puppy-tail-wagger", 5)]);
    let diagnostics = FormatRules::standard()
        .validate(&snapshot, &catalog.registry, &list)
        .expect_err("the carrier is foreign-ink");
    let found = codes(&diagnostics);
    assert!(found.contains(&DeckDiagnosticCode::InkColor));
    assert!(
        found.contains(&DeckDiagnosticCode::CopyLimit),
        "the inactive allowance must not relax the default limit"
    );
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.message.contains("dalmatian-puppy-tail-wagger")));
}

/// Chaining: once an ink exemption admits a declared-limit card, its own
/// declared limit applies.
#[test]
fn a_declared_limit_applies_once_an_exemption_admits_the_card() {
    let mut rules = FormatRules::standard();
    rules.minimum_deck_size = 3;
    let mut stacker = item("ally-stacker", Ink::Steel, &[EXEMPTED]);
    stacker.deck_copy_limit = Some(99);
    let definitions = vec![
        character("Party Host__Al", &[Ink::Amber, Ink::Sapphire], &[]),
        stacker,
        item("amber-filler", Ink::Amber, &[]),
    ];
    let catalog = Catalog::build(&definitions);
    let snapshot = all_legal_snapshot(&catalog.registry, "test");
    rules.card_modifications.insert(
        def_id("party-host-al"),
        vec![DeckModification::InkExemption { classification: EXEMPTED.to_owned() }],
    );

    let list = deck(
        &[Ink::Amber, Ink::Sapphire],
        &[("party-host-al", 1), ("ally-stacker", 6), ("amber-filler", 1)],
    );
    rules
        .validate(&snapshot, &catalog.registry, &list)
        .expect("the exemption admits the stacker, whose declared limit then applies");
}

// --- Real catalog + committed snapshots ----------------------------------

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("fixtures").join("formats")
}

/// A legal 60-card Set-1 deck: four copies each of the first fifteen
/// definitions in definition-ID order that fit within two inks.
fn real_set_one_deck(registry: &CardRegistry) -> DeckList {
    let mut inks: Vec<Ink> = Vec::new();
    let mut entries = Vec::new();
    for definition in registry.definitions() {
        if entries.len() == 15 {
            break;
        }
        let ink = definition.inks.as_slice()[0];
        if !inks.contains(&ink) {
            if inks.len() == 2 {
                continue;
            }
            inks.push(ink);
        }
        entries.push(DeckEntry { definition: definition.id.clone(), copies: 4 });
    }
    assert_eq!(entries.len(), 15, "catalog must yield fifteen same-ink definitions");
    DeckList { inks, entries }
}

#[test]
fn a_real_set_one_deck_is_legal_in_infinity_and_rejected_in_core() {
    let registry = support::load_registry_for_set(1);
    let deck = real_set_one_deck(&registry);

    let infinity =
        FormatSnapshot::load(&fixtures_dir().join("infinity.ron")).expect("infinity snapshot");
    assert_eq!(infinity.statuses.len(), 204);
    FormatRules::standard().validate(&infinity, &registry, &deck).expect("Set 1 is infinity-legal");

    let core = FormatSnapshot::load(&fixtures_dir().join("core.ron")).expect("core snapshot");
    let diagnostics = FormatRules::standard()
        .validate(&core, &registry, &deck)
        .expect_err("Set 1 rotated out of core");
    assert!(codes(&diagnostics).contains(&DeckDiagnosticCode::NotLegalInFormat));
    assert!(!codes(&diagnostics).contains(&DeckDiagnosticCode::BannedInFormat));
}
