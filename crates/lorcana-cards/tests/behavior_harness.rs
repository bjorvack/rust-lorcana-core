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

use lorcana_core::turn::{RejectionKind, TurnCommand};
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
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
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

    // Both instances are characters, so the move target is not a location
    // and the engine rejects the action loudly instead of doing nothing.
    let rejection = scenario
        .expect_command_rejected(TurnCommand::MoveCharacterToLocation { character, location });
    assert!(matches!(rejection.kind, RejectionKind::InvalidObject { .. }));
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

// ----------------------------------------------------------------------
// Task 2.1–2.3: positive scripting and the public behavior drivers
// ----------------------------------------------------------------------

#[test]
fn an_activated_ability_driver_scripts_its_card_choice() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("elsa", p1(), "elsa-snow-queen")
        .card_in_play("target", p2(), "abu-mischievous-monkey")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("elsa", "freeze");

    scenario.expect_object_state("target", false, false, 0);
    scenario.expect_object_state("elsa", false, false, 0);
    scenario.expect_behavior_event(
        EventExpectation::new().kind(EventKind::ObjectExerted).affected(&["target"]),
    );
}

#[test]
fn a_play_driver_scripts_look_reveal_and_ordering_choices() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ariel", p1(), "ariel-spectacular-singer")
        .card_in_deck("bottom-first", p1(), "abu-mischievous-monkey")
        .card_in_deck("middle", p1(), "abu-mischievous-monkey")
        .card_in_deck("bottom-last", p1(), "abu-mischievous-monkey")
        .card_in_deck("song", p1(), "friends-on-the-other-side")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("ariel"),
            ChoiceScript::cards(&["song"]),
            ChoiceScript::ordering(&["bottom-first", "middle", "bottom-last"]),
        ])
        .play_card("ariel");

    scenario
        .expect_in_zone("song", Zone::Hand, p1())
        .expect_in_zone("bottom-first", Zone::Deck, p1())
        .expect_in_zone("middle", Zone::Deck, p1())
        .expect_in_zone("bottom-last", Zone::Deck, p1())
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardRevealed).affected(&["song"]),
        );

    // The ordered cards landed on the bottom in the submitted order.
    let deck =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1()).expect("deck").to_vec();
    assert_eq!(
        &deck[..3],
        &[scenario.card("bottom-first"), scenario.card("middle"), scenario.card("bottom-last")],
        "the ordering answer set the bottom order"
    );
}

#[test]
fn a_challenge_driver_proves_positive_and_rejection_paths() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("attacker", p1(), "abu-mischievous-monkey")
        .card_in_play("defender", p2(), "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted().dry())
        .begin_behavior();

    scenario.challenge("attacker", "defender");
    scenario.expect_behavior_event(
        EventExpectation::new()
            .kind(EventKind::CharacterBanishedInChallenge)
            .source("defender")
            .affected(&["defender"])
            .banished_by("attacker")
            .with_victim_role(lorcana_core::state::events::ChallengeRole::Defender),
    );
    assert!(
        scenario.machine().state().object_for_instance(scenario.card("defender")).is_none(),
        "the banished defender left play"
    );

    // The exerted attacker cannot challenge again: a rejection path through
    // the same public seam, leaving the state unchanged.
    let attacker = scenario.object("attacker");
    let other = scenario.object("defender");
    let rejection = scenario
        .expect_command_rejected(TurnCommand::Challenge { challenger: attacker, defender: other });
    assert!(
        matches!(
            rejection.kind,
            RejectionKind::CharacterNotAvailable { .. }
                | RejectionKind::IllegalTarget { .. }
                | RejectionKind::InvalidObject { .. }
        ),
        "expected a legality rejection, got {rejection:?}"
    );
}

#[test]
fn a_played_card_event_carries_its_payment_provenance() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ally", p1(), "abu-mischievous-monkey")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 3)
        .begin_behavior()
        .play_card("ally");

    scenario.expect_behavior_event(
        EventExpectation::new()
            .kind(EventKind::PaymentApplied)
            .paid_for(lorcana_core::expression::values::PaymentPurpose::PlayCard),
    );
    scenario.expect_in_play("ally", p1());
}

// ----------------------------------------------------------------------
// Task 2.2/3.1/3.2: pump failure modes and semantic assertion precision
// ----------------------------------------------------------------------

#[test]
fn a_bag_script_with_no_matching_source_fails_the_pump() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("bystander", p1(), "abu-mischievous-monkey")
        .card_in_hand("ursula", p1(), "ursula-power-hungry")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 7)
        .lore(p2(), 1)
        .begin_behavior();
    let card = scenario.card("ursula");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play ursula");
    scenario.script([ChoiceScript::bag_from_source("bystander")]);

    let error = scenario.pump().expect_err("the bag entry does not belong to the bystander");
    assert!(error.contains("matched 0 entries"), "{error}");
}

#[test]
#[should_panic(expected = "unexpected object state for damaged")]
fn semantic_assertions_distinguish_meaningful_differences() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("damaged", p1(), "abu-mischievous-monkey")
        .arrange_object("damaged", ObjectArrangement::new().damage(1));

    // One damage is a semantic difference the assertions must surface even
    // though every internal identity differs between scenarios.
    scenario.expect_object_state("damaged", true, false, 2);
}

#[test]
fn event_assertions_ignore_identity_noise_but_match_provenance() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("attacker", p1(), "abu-mischievous-monkey")
        .card_in_play("defender", p2(), "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .challenge("attacker", "defender");

    // Participant identity (labels), the banisher, and the victim's role
    // match through provenance; internal ids and event ids are irrelevant.
    scenario.expect_behavior_event(
        EventExpectation::new()
            .kind(EventKind::CharacterBanishedInChallenge)
            .affected(&["defender"])
            .banished_by("attacker")
            .with_victim_role(lorcana_core::state::events::ChallengeRole::Defender),
    );
    // The same matcher with the wrong banisher must not match.
    assert!(!scenario.behavior_events().iter().any(|event| {
        event.kind == EventKind::CharacterBanishedInChallenge
            && event.affected_cards.contains(&scenario.card("defender"))
            && event.challenge.map(|mark| mark.banisher) == Some(scenario.object("defender"))
    }));
}
