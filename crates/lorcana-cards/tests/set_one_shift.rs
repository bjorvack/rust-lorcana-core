//! Shift-play coverage for encoded Set 1 cards using the real catalog data.
//!
//! Shift plays are not expressible through `BehaviorScenario::play_card`
//! (which submits `option: None`), so every test here drives the shift play
//! through bespoke `TurnCommand::PlayCard { option, shift_target }` access
//! and then pumps resolution through the shared scenario harness.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::values::EventKind;
use lorcana_core::state::{CardInstanceId, PlayerId, Zone};
use lorcana_core::turn::TurnCommand;
use support::{BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement};

/// Shifts `card` (in hand) onto the stack object of `label` and resolves the
/// play plus its scripted trigger choices.
fn shift_play(scenario: &mut BehaviorScenario, card: CardInstanceId, label: &str) {
    let target = scenario.object(label);
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard { card, option: Some(1), shift_target: Some(target) })
        .expect("shift play should be legal");
    scenario.pump().expect("shift resolution");
}

fn hand_count(scenario: &BehaviorScenario, player: PlayerId) -> usize {
    scenario.machine().state().zones.cards_in_zone(Zone::Hand, player).expect("hand").len()
}

fn top_instance(scenario: &BehaviorScenario, label: &str) -> CardInstanceId {
    let object = scenario.object(label);
    scenario
        .machine()
        .state()
        .objects
        .get(&object)
        .expect("stack object")
        .top_instance()
        .expect("stack has a top card")
}

#[test]
fn tinker_bell_giant_fairy_shift_deals_one_damage_to_each_opposing_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("bell", p1, "tinker-bell-most-helpful")
        .card_in_play("victim", p2, "maui-demigod")
        .card_in_play("victim2", p2, "maui-hero-to-all")
        .card_in_hand("giant", p1, "tinker-bell-giant-fairy")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .script([ChoiceScript::bag_from_source("giant")])
        .begin_behavior();
    let giant = scenario.card("giant");
    shift_play(&mut scenario, giant, "bell");

    // The shift covered the Tinker Bell stack and ROCK THE BOAT dealt 1
    // damage to every opposing character (CR 8.10, CR 6.2).
    assert_eq!(top_instance(&scenario, "bell"), giant, "the shift covered the stack");
    scenario.expect_object_state("victim", true, false, 1);
    scenario.expect_object_state("victim2", true, false, 1);
}

#[test]
fn aladdin_heroic_outlaw_shift_daring_exploit_moves_lore_both_ways() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("street", p1, "aladdin-street-rat")
        .card_in_play("defender", p2, "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_hand("outlaw", p1, "aladdin-heroic-outlaw")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .lore(p2, 2)
        .begin_behavior();
    let outlaw = scenario.card("outlaw");
    shift_play(&mut scenario, outlaw, "street");

    // The shifted Aladdin challenges and banishes the exerted defender;
    // DARING EXPLOIT then grants 2 lore to its controller and removes 2
    // from each opponent (CR 4.6.4.2, CR 6.2, CR 8.10).
    scenario.script([ChoiceScript::bag_from_source("outlaw")]);
    scenario.challenge("street", "defender");
    scenario.expect_lore(p1, 2).expect_lore(p2, 0);
    scenario.expect_in_zone("defender", Zone::Discard, p2).expect_behavior_event(
        EventExpectation::new()
            .kind(EventKind::CharacterBanishedInChallenge)
            .affected(&["defender"]),
    );
}

#[test]
fn scar_shameless_firebrand_shift_readies_cheap_characters_but_blocks_their_quest() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("firebrand", p1, "scar-fiery-usurper")
        .card_in_play("cheap", p1, "abu-mischievous-monkey")
        .card_in_play("expensive", p1, "maui-demigod")
        .arrange_object("cheap", ObjectArrangement::new().exerted().dry())
        .arrange_object("expensive", ObjectArrangement::new().exerted().dry())
        .card_in_hand("scar", p1, "scar-shameless-firebrand")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .script([ChoiceScript::bag_from_source("scar")])
        .begin_behavior();
    let scar = scenario.card("scar");
    shift_play(&mut scenario, scar, "firebrand");

    // ROUSING SPEECH readied only the cost-3-or-less character and blocked
    // its questing for the rest of the turn; the expensive character stayed
    // exerted (CR 6.2).
    scenario.expect_object_state("cheap", true, false, 0);
    scenario.expect_object_state("expensive", false, false, 0);
    let cheap = scenario.object("cheap");
    scenario.expect_command_rejected(TurnCommand::Quest { object: cheap });
}

#[test]
fn elsa_spirit_of_winter_shift_exerts_two_and_blocks_their_next_ready() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("snow", p1, "elsa-snow-queen")
        .card_in_play("victim", p2, "maui-demigod")
        .card_in_play("victim2", p2, "maui-hero-to-all")
        .card_in_hand("elsa", p1, "elsa-spirit-of-winter")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .script([
            ChoiceScript::bag_from_source("elsa"),
            ChoiceScript::cards(&["victim", "victim2"]),
        ])
        .begin_behavior();
    let elsa = scenario.card("elsa");
    shift_play(&mut scenario, elsa, "snow");

    // DEEP FREEZE exerted both chosen characters and they stay exerted
    // through their controller's next ready step (CR 6.2, CR 3.2.1.1 with
    // the ready-prevention check).
    scenario.expect_object_state("victim", false, false, 0);
    scenario.expect_object_state("victim2", false, false, 0);
    scenario.end_turn(p1);
    scenario.expect_object_state("victim", false, false, 0);
    scenario.expect_object_state("victim2", false, false, 0);
    scenario.end_turn(p2);
    scenario.end_turn(p1);
    // The guarded turn has passed: p2's following ready step readies them.
    scenario.expect_object_state("victim", true, false, 0);
    scenario.expect_object_state("victim2", true, false, 0);
}

#[test]
fn stitch_rock_star_shift_draws_when_a_cheap_character_is_played() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("stitch", p1, "stitch-new-dog")
        .card_in_hand("rock", p1, "stitch-rock-star")
        .card_in_hand("cheap", p1, "archimedes-highly-educated-owl")
        .card_in_hand("pricey", p1, "abu-mischievous-monkey")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 8)
        .begin_behavior();
    let rock = scenario.card("rock");
    shift_play(&mut scenario, rock, "stitch");

    // Playing the cost-1 Archimedes after the shift offers ADORING FANS;
    // accepting exerts the drying played character and draws a card
    // (CR 6.2, CR 5.4).
    scenario.script([ChoiceScript::bag_from_source("rock"), ChoiceScript::accept()]);
    let before = hand_count(&scenario, p1);
    scenario.play_card("cheap");
    scenario.expect_object_state("cheap", false, true, 0);
    assert_eq!(hand_count(&scenario, p1), before, "playing cost one card and drawing one");

    // The cost-3 Abu does not meet the cost-2-or-less filter: no trigger
    // is offered, nothing is exerted, and no card is drawn.
    let before = hand_count(&scenario, p1);
    scenario.play_card("pricey");
    scenario.expect_object_state("pricey", true, true, 0);
    assert_eq!(hand_count(&scenario, p1), before - 1, "the Abu left the hand without a draw");
}
