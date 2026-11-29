//! Selftests for the reusable catalog-backed behavior harness.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::values::EventKind;
use lorcana_core::state::{PlayerId, Zone};
use support::{BehaviorScenario, EventExpectation, ObjectArrangement};

fn p1() -> PlayerId {
    PlayerId::new(1)
}

fn p2() -> PlayerId {
    PlayerId::new(2)
}

#[test]
fn equivalent_arrangements_have_equivalent_semantic_state() {
    let mut first = BehaviorScenario::new();
    first
        .card_in_play("jafar", p1(), "jafar-keeper-of-secrets")
        .arrange_object("jafar", ObjectArrangement::new().ready().dry().damage(2))
        .lore(p2(), 3)
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 2);
    let mut second = BehaviorScenario::new();
    second
        .card_in_play("jafar", p1(), "jafar-keeper-of-secrets")
        .arrange_object("jafar", ObjectArrangement::new().ready().dry().damage(2))
        .lore(p2(), 3)
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 2);

    for scenario in [&first, &second] {
        scenario
            .expect_zone_count(Zone::Hand, p1(), 0)
            .expect_zone_count(Zone::Hand, p2(), 0)
            .expect_zone_count(Zone::Inkwell, p1(), 2)
            .expect_lore(p2(), 3)
            .expect_object_state("jafar", true, false, 2);
    }
}

#[test]
#[should_panic(expected = "unknown card definition not-a-real-card")]
fn arranging_an_unknown_card_fails_loudly() {
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_hand("missing", p1(), "not-a-real-card");
}

#[test]
#[should_panic(expected = "duplicate arrangement label ally")]
fn arranging_duplicate_labels_fails_loudly() {
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_play("ally", p1(), "abu-mischievous-monkey").card_in_play(
        "ally",
        p1(),
        "abu-mischievous-monkey",
    );
}

#[test]
fn behavior_event_watermark_excludes_arrangement_commands() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("first", p1(), "abu-mischievous-monkey")
        .arrange_object("first", ObjectArrangement::new().ready().dry())
        .end_turn(p1())
        .card_in_play("second", p2(), "abu-mischievous-monkey")
        .arrange_object("second", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .quest("second");

    scenario
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CharacterQuested))
        .expect_event_order(&[EventKind::ObjectExerted, EventKind::CharacterQuested]);
    assert!(
        !scenario.behavior_events().iter().any(|event| event.kind == EventKind::EndOfTurnStarted),
        "arrangement command events must stay before the watermark"
    );
}

use lorcana_core::turn::{RejectionKind, TurnCommand, UnsupportedAction};
use support::ChoiceScript;

fn ursula_waiting_for_bag() -> BehaviorScenario {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ursula", p1(), "ursula-power-hungry")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 7)
        .lore(p2(), 1)
        .begin_behavior();
    let card = scenario.card("ursula");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard { card, option: None, shift_target: None })
        .expect("play ursula");
    scenario
}

#[test]
fn an_unscripted_pending_choice_fails_the_pump() {
    let mut scenario = ursula_waiting_for_bag();
    let error = scenario.pump().expect_err("the bag choice is not scripted");
    assert!(error.contains("unscripted pending choice"), "{error}");
}

#[test]
fn a_wrong_kind_choice_script_fails_the_pump() {
    let mut scenario = ursula_waiting_for_bag();
    scenario.script([ChoiceScript::accept()]);
    let error = scenario.pump().expect_err("an optional answer cannot satisfy a bag choice");
    assert!(error.contains("does not match pending choice"), "{error}");
}

#[test]
fn an_unused_choice_script_fails_the_pump() {
    let mut scenario = BehaviorScenario::new();
    scenario.script([ChoiceScript::accept()]);
    let error = scenario.pump().expect_err("there is no pending choice to consume the script");
    assert!(error.contains("unused choice scripts"), "{error}");
}

#[test]
fn unsupported_actions_fail_loudly_without_passing_vacuously() {
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_play("character", p1(), "abu-mischievous-monkey").card_in_play(
        "location",
        p1(),
        "abu-mischievous-monkey",
    );
    let character = scenario.object("character");
    let location = scenario.object("location");

    let rejection = scenario
        .expect_command_rejected(TurnCommand::MoveCharacterToLocation { character, location });
    assert_eq!(
        rejection.kind,
        RejectionKind::Unsupported { action: UnsupportedAction::CharacterMovement }
    );
}

#[test]
fn bespoke_machine_access_remains_available_for_complex_interactions() {
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_play("ally", p1(), "abu-mischievous-monkey");
    let object = scenario.object("ally");

    scenario
        .machine_mut()
        .state_mut()
        .move_object(object, Zone::Discard, p1(), lorcana_core::state::Visibility::FaceUp)
        .expect("bespoke arrangement move");
    scenario.expect_in_zone("ally", Zone::Discard, p1());
}
