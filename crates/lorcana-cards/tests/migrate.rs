//! Migration integration tests: the pre-split card layout (embedded
//! printings, schema version 1 or 2) migrates through the public seams, and
//! every refusal carries its stable diagnostic naming the card.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use std::path::{Path, PathBuf};

use lorcana_cards::diagnostics::{Diagnostic, DiagnosticCode};
use lorcana_cards::migrate::{
    migrate_card_file, migrate_corpus, parse_legacy_card_file, CardMigration, ConditionMapping,
    LegacyCardFile,
};
use lorcana_core::expression::{
    AbilityExpr, AmountSpec, ConditionTiming, EffectExpr, ObjectRef, ObjectTarget, ValueExpr,
};
use lorcana_core::schema::{SchemaVersion, SetDef};

// --- fixtures --------------------------------------------------------------

/// Assembles a version-1 character file; `keywords` may be empty, and
/// `text` and `abilities` carry the case under test. The full name
/// "Test — {version}" must slug to `id`, matching the registry's identity
/// rule.
fn character_ron(
    schema_version: u32,
    id: &str,
    version: &str,
    keywords: &str,
    text: &str,
    abilities: &str,
) -> String {
    format!(
        "CardFile(schema_version: {schema_version}, definition: CardDefinition(\
         id: \"{id}\", name: CardName(name: \"Test\", also_named: []), \
         inks: [Steel], cost: 3, inkable: true, \
         kind: Character(version: \"{version}\", strength: 2, willpower: 3, lore: 1), \
         classifications: [\"Storyborn\"], {keywords}\
         text: \"{text}\", \
         abilities: [{abilities}], \
         ), printings: [Printing(set: 1, collector_number: \"001\", rarity: Common, \
         language: \"en\")])"
    )
}

/// An opposing-character single-target selection: the version-1 template's
/// typical `chosen` binding.
const OPPOSING_SELECTION: &str =
    "CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), \
     quantity: Exactly(1))";

/// A draw whose bind holds a scope's `chosen` use-count at exactly two
/// without giving the inlining walk a rewritable target, so non-`chosen`
/// inline targets stay observable through the public seam.
const DRAW_BOUND_TO_CHOSEN: &str = "Draw(player: You, count: Fixed(1), bind: Some(\"chosen\"))";

fn legacy(path: &str, input: &str) -> LegacyCardFile {
    parse_legacy_card_file(Path::new(path), input).expect("legacy file parses")
}

fn migrated(path: &str, input: &str) -> CardMigration {
    let file = legacy(path, input);
    migrate_card_file(Path::new(path), &file).expect("card migrates")
}

fn refused(path: &str, input: &str) -> Diagnostic {
    let file = legacy(path, input);
    migrate_card_file(Path::new(path), &file).expect_err("card is refused")
}

fn corpus_entry(path: &str, input: &str) -> (PathBuf, LegacyCardFile) {
    (PathBuf::from(path), legacy(path, input))
}

fn set_one_manifest() -> (PathBuf, SetDef) {
    let path = PathBuf::from("cards/sets/set-1.ron");
    let manifest: SetDef = ron::from_str(
        "SetDef(schema_version: 1, number: 1, code: Some(\"tfc\"), \
         name: \"The First Chapter\", release_date: \"2023-08-18\", \
         expected_gameplay_cards: None)",
    )
    .expect("manifest parses");
    (path, manifest)
}

fn triggered_ability(trigger: &str, effect: &str) -> String {
    format!("Triggered(TriggeredAbility(trigger: {trigger}, effect: {effect}))")
}

// --- parse and schema-version gates ----------------------------------------

#[test]
fn legacy_parse_rejects_unknown_fields_with_a_location() {
    let error = parse_legacy_card_file(
        Path::new("cards/test-card-a.ron"),
        "CardFile(schema_version: 1, definition: CardDefinition(bogus: 1))",
    )
    .expect_err("unknown field is refused");
    assert_eq!(error.code, DiagnosticCode::Parse);
    assert!(error.line.is_some() && error.column.is_some(), "{error:?}");
}

#[test]
fn a_file_beyond_versions_one_and_two_is_refused() {
    let input = character_ron(3, "test-card-a", "Card A", "", "", "");
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::UnsupportedSchemaVersion);
    assert!(
        error.message.contains("only version-1 and version-2 files migrate"),
        "{}",
        error.message
    );
    assert!(error.message.contains("this file is version 3"), "{}", error.message);
}

// --- printed-text placement -------------------------------------------------

#[test]
fn an_empty_printed_text_migrates_without_lines() {
    let input = character_ron(1, "test-card-a", "Card A", "", "", "");
    let card = migrated("cards/test-card-a.ron", &input);
    assert_eq!(card.file.definition.text, "");
    assert!(!card.reordered);
    assert_eq!(card.conditions, Vec::new());
}

#[test]
fn an_action_keeps_its_text_after_the_song_reminder_is_consumed() {
    const SONG: &str = "CardFile(schema_version: 1, definition: CardDefinition(\
         id: \"test-song\", name: CardName(name: \"Test Song\", also_named: []), \
         inks: [Steel], cost: 5, inkable: false, \
         kind: Action(song: true), classifications: [], \
         text: \"(A character with cost 5 or more can {E} to sing this song for free.)\\n\
                Banish all characters.\", \
         effects: [Draw(player: You, count: Fixed(1))], \
         ), printings: [Printing(set: 1, collector_number: \"001\", rarity: Common, \
         language: \"en\")])";
    let card = migrated("cards/test-song.ron", SONG);
    assert_eq!(card.file.definition.text, "Banish all characters.");
    // No `chosen` binding in the action's effects, so none are inlined.
    assert_eq!(card.file.definition.effects.len(), 1);
}

#[test]
fn a_keyword_reminder_line_is_consumed_when_it_matches_the_generator() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "keywords: [Rush], ",
        "Rush (This character can challenge the turn they're played.)",
        "",
    );
    let card = migrated("cards/test-card-a.ron", &input);
    assert_eq!(card.file.definition.text, "");
    assert_eq!(
        card.file.definition.rules_text(),
        "Rush (This character can challenge the turn they're played.)"
    );
}

#[test]
fn a_keyword_reminder_that_differs_from_the_generator_is_refused() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "keywords: [Rush], ",
        "Rush (This character can challenge whenever it wants.)",
        "",
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(error.message.contains("the keyword line"), "{}", error.message);
    assert!(error.message.contains("is not the generated text"), "{}", error.message);
}

#[test]
fn printed_lines_without_an_encoded_ability_are_refused() {
    let input = character_ron(1, "test-card-a", "Card A", "", "Just some printed text.", "");
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(error.message.contains("belong to no encoded ability"), "{}", error.message);
}

#[test]
fn abilities_alongside_action_effects_are_refused_for_review() {
    const CARD: &str = "CardFile(schema_version: 1, definition: CardDefinition(\
         id: \"test-card-a\", name: CardName(name: \"Test\", also_named: []), \
         inks: [Steel], cost: 3, inkable: true, \
         kind: Character(version: \"Card A\", strength: 2, willpower: 3, lore: 1), \
         classifications: [\"Storyborn\"], \
         text: \"WHEN THING When you play this character, draw a card.\", \
         effects: [Draw(player: You, count: Fixed(1))], \
         abilities: [Triggered(TriggeredAbility(trigger: ThisCardPlayed, \
         effect: Draw(player: You, count: Fixed(1))))], \
         ), printings: [Printing(set: 1, collector_number: \"001\", rarity: Common, \
         language: \"en\")])";
    let error = refused("cards/test-card-a.ron", CARD);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(error.message.contains("needs review"), "{}", error.message);
}

#[test]
fn an_activated_line_splits_at_the_em_dash_and_keeps_its_id() {
    const ITEM: &str = "CardFile(schema_version: 1, definition: CardDefinition(\
         id: \"test-lens\", name: CardName(name: \"Test Lens\", also_named: []), \
         inks: [Steel], cost: 2, inkable: true, \
         kind: Item, classifications: [], \
         text: \"REFRACT {E}, 1 {I} — Draw a card.\", \
         abilities: [Activated(ActivatedAbility(id: \"refract\", \
         cost: All([ExertSource, Ink(Fixed(1))]), \
         effect: Draw(player: You, count: Fixed(1))))], \
         ), printings: [Printing(set: 1, collector_number: \"001\", rarity: Common, \
         language: \"en\")])";
    let card = migrated("cards/test-lens.ron", ITEM);
    let [AbilityExpr::Activated(activated)] = &card.file.definition.abilities[..] else {
        panic!("activated ability expected: {:?}", card.file.definition.abilities);
    };
    assert_eq!(activated.name.as_deref(), Some("REFRACT"));
    assert_eq!(activated.text.as_deref(), Some("{E}, 1 {I} — Draw a card."));
    assert_eq!(activated.id.as_str(), "refract", "activated IDs are required and kept");
    assert_eq!(card.file.definition.text, "");
    assert!(card.conditions.is_empty() && !card.reordered);
}

#[test]
fn a_static_line_is_classified_static_and_placed() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "BIG BROTHER Your other characters get +1 {S}.",
        "Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, \
         modifier: Characteristic(\
         target: Query(CardQuery(zone: Play, owner: You, card_type: Character)), \
         characteristic: Strength, operation: Add, amount: Fixed(1))))",
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Static(static_ability)] = &card.file.definition.abilities[..] else {
        panic!("static ability expected: {:?}", card.file.definition.abilities);
    };
    assert_eq!(static_ability.name.as_deref(), Some("BIG BROTHER"));
    assert_eq!(static_ability.text.as_deref(), Some("Your other characters get +1 {S}."));
    assert!(!card.reordered);
}

#[test]
fn an_unencoded_placeholder_takes_its_printed_line() {
    const RULES: &str =
        "When you play this character, you may remove up to 2 damage from each of your characters.";
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        &format!("CARETAKER {RULES}"),
        &format!("Unencoded(name: \"CARETAKER\", kind: Triggered, text: \"{RULES}\")"),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Unencoded { name, text, .. }] = &card.file.definition.abilities[..] else {
        panic!("unencoded placeholder expected: {:?}", card.file.definition.abilities);
    };
    assert_eq!(name, "CARETAKER");
    assert_eq!(text, RULES);
    assert!(!card.reordered);
}

#[test]
fn two_placeholders_sharing_one_printed_line_are_refused() {
    let placeholder = "Unencoded(name: \"CARETAKER\", kind: Triggered, \
         text: \"When you play this character, draw a card.\")";
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "CARETAKER When you play this character, draw a card.",
        &format!("{placeholder}, {placeholder}"),
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(
        error.message.contains("placeholder \"CARETAKER\" has no printed line"),
        "{}",
        error.message
    );
}

#[test]
fn a_kind_count_mismatch_between_encoded_and_printed_lines_is_refused() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "PLAIN LINE Draw a card.",
        &triggered_ability("ThisCardPlayed", "Draw(player: You, count: Fixed(1))"),
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(
        error
            .message
            .contains("1 Triggered abilities are encoded but 0 Triggered lines are printed"),
        "{}",
        error.message
    );
}

#[test]
fn a_printed_line_that_contradicts_its_only_candidate_is_refused() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "QUEST GUY When you play this character, draw a card.",
        &triggered_ability(
            "CharacterQuested(card: Some(Source))",
            "Draw(player: You, count: Fixed(1))",
        ),
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(
        error.message.contains("the printed line \"QUEST GUY\" contradicts its only candidate"),
        "{}",
        error.message
    );
}

#[test]
fn more_than_four_abilities_of_one_kind_are_refused() {
    let names = ["FIRST DRAW", "SECOND DRAW", "THIRD DRAW", "FOURTH DRAW", "FIFTH DRAW"];
    let abilities = names
        .iter()
        .map(|_| triggered_ability("ThisCardPlayed", "Draw(player: You, count: Fixed(1))"))
        .collect::<Vec<_>>()
        .join(", ");
    let lines: Vec<String> = names
        .iter()
        .map(|name| format!("{name} When you play this character, draw a card."))
        .collect();
    let input = character_ron(1, "test-card-a", "Card A", "", &lines.join("\\n"), &abilities);
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(
        error.message.contains("too many abilities of one kind to assign printed names"),
        "{}",
        error.message
    );
}

#[test]
fn a_pre_named_ability_printed_under_another_name_is_refused() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "WELCOME When you play this character, draw a card.",
        "Triggered(TriggeredAbility(name: Some(\"GREETING\"), trigger: ThisCardPlayed, \
         effect: Draw(player: You, count: Fixed(1))))",
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(
        error.message.contains("ability named \"GREETING\" is printed as \"WELCOME\""),
        "{}",
        error.message
    );
}

#[test]
fn a_pre_named_ability_matching_its_printed_name_is_kept() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "WELCOME When you play this character, draw a card.",
        "Triggered(TriggeredAbility(name: Some(\"WELCOME\"), trigger: ThisCardPlayed, \
         effect: Draw(player: You, count: Fixed(1))))",
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    assert_eq!(triggered.name.as_deref(), Some("WELCOME"));
}

#[test]
fn an_explicit_id_matching_the_printed_name_is_dropped() {
    // "when_drawn" is the ID derived from the printed name "WHEN DRAWN", so
    // keeping it would be redundant.
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "WHEN DRAWN When you play this character, draw a card.",
        "Triggered(TriggeredAbility(id: Some(\"when_drawn\"), trigger: ThisCardPlayed, \
         effect: Draw(player: You, count: Fixed(1))))",
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    assert_eq!(triggered.id, None);
    assert_eq!(triggered.name.as_deref(), Some("WHEN DRAWN"));
}

#[test]
fn an_explicit_id_unlike_the_derived_id_is_kept() {
    // "whendrawn" squashes to the same shape as the derived "when_drawn", so
    // the printed line still fits; the ID itself is not the derived one.
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "WHEN DRAWN When you play this character, draw a card.",
        "Triggered(TriggeredAbility(id: Some(\"whendrawn\"), trigger: ThisCardPlayed, \
         effect: Draw(player: You, count: Fixed(1))))",
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    assert_eq!(
        triggered.id.as_ref().map(lorcana_core::expression::AbilityId::as_str),
        Some("whendrawn")
    );
    assert_eq!(triggered.name.as_deref(), Some("WHEN DRAWN"));
}

// --- condition mapping ------------------------------------------------------

#[test]
fn condition_pairs_map_to_each_timing() {
    let elsa = "Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character)))";
    let cases = [
        (format!("guard: Some({elsa}), "), ConditionTiming::AtTrigger),
        (format!("resolution_condition: Some({elsa}), "), ConditionTiming::AtResolution),
        (
            format!("guard: Some({elsa}), resolution_condition: Some({elsa}), "),
            ConditionTiming::Intervening,
        ),
    ];
    for (index, (pair, timing)) in cases.iter().enumerate() {
        let id = format!("test-card-{index}");
        let version = format!("Card {index}");
        let ability = format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, {pair}\
             effect: Draw(player: You, count: Fixed(1))))"
        );
        let input = character_ron(
            1,
            &id,
            &version,
            "",
            "WATCH When you play this character, draw a card.",
            &ability,
        );
        let path = format!("cards/{id}.ron");
        let file = legacy(&path, &input);
        let card = migrate_card_file(Path::new(&path), &file).expect("card migrates");
        assert_eq!(
            card.conditions,
            vec![ConditionMapping {
                card: id.clone(),
                ability: "WATCH".to_owned(),
                timing: *timing,
            }],
            "for {id}"
        );
        let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
            panic!("triggered ability expected for {id}");
        };
        assert_eq!(triggered.condition_timing, *timing, "for {id}");
        assert!(
            triggered.guard.is_none() && triggered.resolution_condition.is_none(),
            "the legacy pair is folded into `condition` for {id}"
        );
        assert!(triggered.condition.is_some(), "for {id}");
    }
}

#[test]
fn a_mixed_condition_and_guard_pair_is_refused() {
    let elsa = "Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character)))";
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "WATCH When you play this character, draw a card.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, \
             condition: Some({elsa}), guard: Some({elsa}), \
             effect: Draw(player: You, count: Fixed(1))))"
        ),
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MixedAbilityCondition);
    assert!(
        error.message.contains("ability \"WATCH\" sets `condition` and the legacy pair"),
        "{}",
        error.message
    );
}

// --- single-use selection inlining ------------------------------------------

#[test]
fn a_single_use_modifier_selection_is_inlined() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "STEADY When you play this character, choose an opposing character. The chosen \
         character doesn't ready at the start of their next turn.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             ApplyModifier(target: Binding(\"chosen\"), characteristic: CanReady, \
             amount: Resolved(Fixed(0)), operation: Set, \
             duration: DuringNextTurnOfTargetController)])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    assert!(
        matches!(&triggered.effect, EffectExpr::ApplyModifier { target: ObjectRef::Select(_), .. }),
        "the single-use selection is inlined: {:?}",
        triggered.effect
    );
}

#[test]
fn a_single_use_banish_selection_is_inlined() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "SWIFT BANISH When you play this character, banish a chosen opposing character.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             Banish(target: Referenced(Binding(\"chosen\")), bind: None)])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    let EffectExpr::Banish { target, bind } = &triggered.effect else {
        panic!("banish expected: {:?}", triggered.effect);
    };
    assert!(matches!(target, ObjectTarget::Select(_)), "{target:?}");
    assert_eq!(*bind, None);
}

#[test]
fn a_single_use_damage_selection_is_inlined() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "SPARK When you play this character, deal 2 damage to a chosen opposing character.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             DealDamage(target: Referenced(Binding(\"chosen\")), amount: Exactly(Fixed(2)), \
             source: None, bind: None)])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    let EffectExpr::DealDamage { target, amount, bind, source } = &triggered.effect else {
        panic!("damage expected: {:?}", triggered.effect);
    };
    assert!(matches!(target, ObjectTarget::Select(_)), "{target:?}");
    assert_eq!(*amount, AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))));
    assert_eq!(*bind, None);
    assert_eq!(*source, None);
}

#[test]
fn an_action_effects_single_use_selection_is_inlined() {
    const ACTION: &str = "CardFile(schema_version: 1, definition: CardDefinition(\
         id: \"test-bolt\", name: CardName(name: \"Test Bolt\", also_named: []), \
         inks: [Steel], cost: 3, inkable: false, \
         kind: Action(song: false), classifications: [], \
         text: \"Banish a chosen opposing character.\", \
         effects: [Sequence([\
         Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, \
         card_type: Character), quantity: Exactly(1)), bind: \"chosen\"), \
         Banish(target: Referenced(Binding(\"chosen\")), bind: None)])], \
         ), printings: [Printing(set: 1, collector_number: \"001\", rarity: Common, \
         language: \"en\")])";
    let card = migrated("cards/test-bolt.ron", ACTION);
    assert_eq!(card.file.definition.text, "Banish a chosen opposing character.");
    assert_eq!(card.file.definition.effects.len(), 1, "{:?}", card.file.definition.effects);
    let EffectExpr::Banish { target, bind } = &card.file.definition.effects[0] else {
        panic!("banish expected: {:?}", card.file.definition.effects);
    };
    assert!(matches!(target, ObjectTarget::Select(_)), "{target:?}");
    assert_eq!(*bind, None);
}

#[test]
fn a_selection_used_more_than_once_stays_bound() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "MULTITASK When you play this character, exert a chosen opposing character and \
         deal 1 damage to it.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             Exert(target: Binding(\"chosen\"), bind: None), \
             DealDamage(target: Referenced(Binding(\"chosen\")), amount: Exactly(Fixed(1)), \
             source: None, bind: None)])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    let EffectExpr::Sequence(items) = &triggered.effect else {
        panic!("sequence expected: {:?}", triggered.effect);
    };
    assert_eq!(items.len(), 3, "a reused binding is never inlined: {:?}", triggered.effect);
    assert!(matches!(&items[0], EffectExpr::Select { bind, .. } if bind.as_str() == "chosen"));
}

#[test]
fn a_select_bound_to_another_name_is_left_alone() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "PICKY When you play this character, draw a card.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             Select(selection: {OPPOSING_SELECTION}, bind: \"taken\"), \
             {DRAW_BOUND_TO_CHOSEN}])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    let EffectExpr::Sequence(items) = &triggered.effect else {
        panic!("sequence expected: {:?}", triggered.effect);
    };
    assert_eq!(items.len(), 3, "{:?}", triggered.effect);
    assert!(matches!(&items[0], EffectExpr::Select { bind, .. } if bind.as_str() == "chosen"));
    assert!(matches!(&items[1], EffectExpr::Select { bind, .. } if bind.as_str() == "taken"));
}

#[test]
fn an_inline_target_on_another_binding_is_left_alone() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "PICKY When you play this character, draw a card.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             ApplyModifier(target: Binding(\"taken\"), characteristic: CanReady, \
             amount: Resolved(Fixed(0)), operation: Set, \
             duration: DuringNextTurnOfTargetController), \
             {DRAW_BOUND_TO_CHOSEN}])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    let EffectExpr::Sequence(items) = &triggered.effect else {
        panic!("sequence expected: {:?}", triggered.effect);
    };
    assert_eq!(items.len(), 3, "{:?}", triggered.effect);
    let EffectExpr::ApplyModifier { target, .. } = &items[1] else {
        panic!("modifier expected: {:?}", triggered.effect);
    };
    assert!(
        matches!(target, ObjectRef::Binding(binding) if binding.as_str() == "taken"),
        "{target:?}"
    );
}

#[test]
fn a_damage_target_on_another_binding_is_left_alone() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "PICKY When you play this character, draw a card.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             DealDamage(target: Referenced(Binding(\"taken\")), amount: Exactly(Fixed(1)), \
             source: None, bind: None), \
             {DRAW_BOUND_TO_CHOSEN}])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    let EffectExpr::Sequence(items) = &triggered.effect else {
        panic!("sequence expected: {:?}", triggered.effect);
    };
    assert_eq!(items.len(), 3, "{:?}", triggered.effect);
    let EffectExpr::DealDamage { target, .. } = &items[1] else {
        panic!("damage expected: {:?}", triggered.effect);
    };
    let ObjectTarget::Referenced(referenced) = target else {
        panic!("referenced target expected: {target:?}");
    };
    assert!(
        matches!(referenced.as_ref(), ObjectRef::Binding(binding) if binding.as_str() == "taken"),
        "{referenced:?}"
    );
}

#[test]
fn an_already_inlined_damage_target_is_left_alone() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "PICKY When you play this character, draw a card.",
        &format!(
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([\
             Select(selection: {OPPOSING_SELECTION}, bind: \"chosen\"), \
             DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, \
             owner: You, card_type: Character), quantity: Exactly(1))), \
             amount: Exactly(Fixed(1)), source: None, bind: None), \
             {DRAW_BOUND_TO_CHOSEN}])))"
        ),
    );
    let card = migrated("cards/test-card-a.ron", &input);
    let [AbilityExpr::Triggered(triggered)] = &card.file.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    let EffectExpr::Sequence(items) = &triggered.effect else {
        panic!("sequence expected: {:?}", triggered.effect);
    };
    assert_eq!(items.len(), 3, "{:?}", triggered.effect);
    let EffectExpr::DealDamage { target, .. } = &items[1] else {
        panic!("damage expected: {:?}", triggered.effect);
    };
    assert!(matches!(target, ObjectTarget::Select(_)), "no re-inlining: {target:?}");
}

// --- corpus migration -------------------------------------------------------

#[test]
fn a_reordered_card_is_reported_and_the_manifest_is_bumped() {
    const MAURICE: &str = r#"CardFile(schema_version: 1, definition: CardDefinition(
        id: "maurice-world-famous-inventor", name: CardName(name: "Maurice", also_named: []),
        inks: [Sapphire], cost: 6, inkable: true,
        kind: Character(version: "World-Famous Inventor", strength: 2, willpower: 7, lore: 2),
        classifications: ["Storyborn"],
        text: "GIVE IT A TRY Whenever this character quests, you pay 2 {I} less for the next item you play this turn.\nIT WORKS! Whenever you play an item, you may draw a card.",
        abilities: [
            Triggered(TriggeredAbility(trigger: CardPlayed(kind: Item, player: You), effect: Optional(effect: Draw(player: You, count: Fixed(1)), bind_outcome: None))),
            Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: CreatePaymentReduction(amount: Fixed(2), kind: Some(Item), duration: ThisTurn))),
        ],
    ), printings: [Printing(set: 1, collector_number: "142", rarity: Rare, language: "en")])"#;
    let path = PathBuf::from("cards/maurice-world-famous-inventor.ron");
    let file = parse_legacy_card_file(&path, MAURICE).expect("v1 parses");
    let migration =
        migrate_corpus(&[(path.clone(), file)], &[set_one_manifest()]).expect("corpus migrates");
    assert_eq!(migration.reordered, vec!["maurice-world-famous-inventor".to_owned()]);
    assert!(migration.conditions.is_empty(), "no legacy condition pairs to map");
    let (manifest_path, manifest) = &migration.manifests[0];
    assert_eq!(manifest_path, &PathBuf::from("cards/sets/set-1.ron"));
    assert_eq!(manifest.schema_version, SchemaVersion::CURRENT);
    assert_eq!(migration.files[0].0, path);
    assert_eq!(migration.files[0].1.schema_version, SchemaVersion::CURRENT);
    let (printings_path, printings) = &migration.printings[0];
    assert_eq!(printings_path, &PathBuf::from("cards/sets/set-1-printings.ron"));
    assert_eq!(printings.printings.len(), 1);
    assert_eq!(printings.printings[0].definition.as_str(), "maurice-world-famous-inventor");
    assert_eq!(printings.printings[0].collector_number, "142");
}

#[test]
fn an_explicit_ability_id_still_resolves_after_migration() {
    // The corpus equality gate proves every ID the input was addressable by
    // still resolves: this ability's explicit ID is redundant with the ID
    // derived from its printed name and migrates to the name alone.
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "ON PLAY DRAW When you play this character, draw a card.",
        "Triggered(TriggeredAbility(id: Some(\"on_play_draw\"), trigger: ThisCardPlayed, \
         effect: Draw(player: You, count: Fixed(1))))",
    );
    let migration =
        migrate_corpus(&[corpus_entry("cards/test-card-a.ron", &input)], &[set_one_manifest()])
            .expect("corpus migrates");
    let [AbilityExpr::Triggered(triggered)] = &migration.files[0].1.definition.abilities[..] else {
        panic!("triggered ability expected");
    };
    assert_eq!(triggered.id, None);
    assert_eq!(triggered.name.as_deref(), Some("ON PLAY DRAW"));
    assert_eq!(migration.reordered, [] as [String; 0]);
}

#[test]
fn errors_from_every_offending_card_are_aggregated() {
    let divergent = |id: &str, version: &str| {
        character_ron(
            1,
            id,
            version,
            "",
            "WATCH When you play this character, draw a card.",
            "Triggered(TriggeredAbility(trigger: ThisCardPlayed, \
             guard: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, \
             card_type: Character)))), \
             resolution_condition: Some(Predicate(CardExists(CardQuery(zone: Play, \
             owner: Opponent, card_type: Character)))), \
             effect: Draw(player: You, count: Fixed(1))))",
        )
    };
    let files = [
        corpus_entry("cards/test-card-a.ron", &divergent("test-card-a", "Card A")),
        // A distinct collector number: the registry refuses a duplicated
        // (set, collector) pair before the migration even runs.
        corpus_entry(
            "cards/test-card-b.ron",
            &divergent("test-card-b", "Card B").replace("\"001\"", "\"002\""),
        ),
    ];
    let errors = migrate_corpus(&files, &[set_one_manifest()]).expect_err("both cards are refused");
    assert_eq!(errors.len(), 2);
    assert!(
        errors.iter().all(|error| error.code == DiagnosticCode::DivergentAbilityCondition),
        "{errors:?}"
    );
    assert!(errors.iter().any(|error| error.message.starts_with("test-card-a:")));
    assert!(errors.iter().any(|error| error.message.starts_with("test-card-b:")));
}

#[test]
fn a_replacement_ability_is_refused_for_review() {
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "REDIRECT Whenever this character would be dealt damage, deal it to another chosen \
         character instead.",
        "Replacement(ReplacementAbility(applies_to: Predicate(CardExists(CardQuery(zone: Play, \
         owner: You, card_type: Character))), effect: Unencoded(text: \"review\"), \
         duration: IndefiniteWhileSourceInPlay))",
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(
        error.message.contains("replacement-ability text placement needs review"),
        "{}",
        error.message
    );
}

#[test]
fn wording_that_cannot_decide_between_two_abilities_is_refused_for_review() {
    // Neither trigger family is one the wording table knows, so no printed
    // name assignment demonstrably fits and the card needs a human.
    let ability = triggered_ability("StartOfTurn", "Draw(player: You, count: Fixed(1))");
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "MORNING CALL At the start of your turn, draw a card.\n\
         EVENING CALL At the start of your turn, draw a card.",
        &format!("{ability}, {ability}"),
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(error.message.contains("cannot tell which printed line",), "{}", error.message);
    assert!(error.message.contains("belongs to which ability"), "{}", error.message);
}

#[test]
fn several_fitting_name_assignments_are_refused_for_review() {
    // Both triggers read the same family and both lines carry that wording,
    // so more than one assignment demonstrably fits.
    let ability = triggered_ability("ThisCardPlayed", "Draw(player: You, count: Fixed(1))");
    let input = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "FIRST PICK When you play this character, draw a card.\n\
         SECOND PICK When you play this character, draw a card.",
        &format!("{ability}, {ability}"),
    );
    let error = refused("cards/test-card-a.ron", &input);
    assert_eq!(error.code, DiagnosticCode::MigrationMismatch);
    assert!(error.message.contains("several printed-name assignments fit"), "{}", error.message);
}

#[test]
fn the_equality_gate_compares_every_ability_kind() {
    // One card per remaining ability kind: the corpus gate normalizes
    // activated, static, and placeholder abilities the same way it
    // normalizes triggered ones.
    const ITEM: &str = "CardFile(schema_version: 1, definition: CardDefinition(\
         id: \"test-lens\", name: CardName(name: \"Test Lens\", also_named: []), \
         inks: [Steel], cost: 2, inkable: true, \
         kind: Item, classifications: [], \
         text: \"REFRACT {E}, 1 {I} — Draw a card.\", \
         abilities: [Activated(ActivatedAbility(id: \"refract\", \
         cost: All([ExertSource, Ink(Fixed(1))]), \
         effect: Draw(player: You, count: Fixed(1))))], \
         ), printings: [Printing(set: 1, collector_number: \"004\", rarity: Common, \
         language: \"en\")])";
    const RULES: &str = "When you play this character, you may remove up to 2 damage from \
         each of your characters.";
    let static_card = character_ron(
        1,
        "test-card-a",
        "Card A",
        "",
        "BIG BROTHER Your other characters get +1 {S}.",
        "Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, \
         modifier: Characteristic(\
         target: Query(CardQuery(zone: Play, owner: You, card_type: Character)), \
         characteristic: Strength, operation: Add, amount: Fixed(1))))",
    );
    let placeholder = character_ron(
        1,
        "test-card-b",
        "Card B",
        "",
        &format!("CARETAKER {RULES}"),
        &format!("Unencoded(name: \"CARETAKER\", kind: Triggered, text: \"{RULES}\")"),
    );
    let migration = migrate_corpus(
        &[
            corpus_entry("cards/test-lens.ron", ITEM),
            corpus_entry("cards/test-card-a.ron", &static_card),
            // A distinct collector number per card: the registry refuses a
            // duplicated (set, collector) pair before the migration runs.
            corpus_entry("cards/test-card-b.ron", &placeholder.replace("\"001\"", "\"005\"")),
        ],
        &[set_one_manifest()],
    )
    .expect("corpus migrates");
    assert_eq!(migration.files.len(), 3);
    assert_eq!(migration.reordered, [] as [String; 0]);
    for (_, file) in &migration.files {
        assert_eq!(file.schema_version, SchemaVersion::CURRENT);
        assert_eq!(file.definition.text, "", "printed text moved onto the abilities");
    }
}
