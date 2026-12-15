//! Behavior tests for newly encoded Set 1 cards using the real catalog data.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::values::EventKind;
use lorcana_core::schema::CardDefinitionId;
use lorcana_core::state::{PlayerId, Visibility, Zone};
use lorcana_core::turn::{RejectionKind, TurnCommand};
use support::{BehaviorScenario, ChoiceScript, ObjectArrangement};

fn p1() -> PlayerId {
    PlayerId::new(1)
}

fn p2() -> PlayerId {
    PlayerId::new(2)
}

/// The ink cost p1 would pay to play the labeled card from hand right now.
fn quoted_cost(scenario: &BehaviorScenario, label: &str, definition_id: &str) -> i32 {
    let card = scenario.card(label);
    let id: CardDefinitionId = definition_id.parse().expect("definition id");
    let state = scenario.machine().state();
    let definition = state.definitions.get(&id).expect("definition");
    state.quoted_cost(p1(), card, definition).expect("quote")
}

#[test]
fn jasper_puppynapping_blocks_the_targets_next_quest_only() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("target", p2(), "maui-demigod")
        .arrange_object("target", ObjectArrangement::new().ready().dry())
        .card_in_hand("jasper", p1(), "jasper-common-crook")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 3)
        .begin_behavior()
        .play_card("jasper")
        .end_turn(p1())
        .end_turn(p2())
        .script([ChoiceScript::bag_from_source("jasper"), ChoiceScript::cards(&["target"])])
        .quest("jasper");

    // The window opens with the target's next turn (CR 6.1.13).
    scenario.end_turn(p1());
    let quest = TurnCommand::Quest { object: scenario.object("target") };
    let rejection = scenario.expect_command_rejected(quest);
    assert!(
        matches!(rejection.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the chosen character cannot quest during its next turn: {rejection:?}"
    );

    // The window closes once that turn is over.
    scenario.end_turn(p2()).end_turn(p1());
    scenario.quest("target").expect_lore(p2(), 3);
}

#[test]
fn frying_pan_clang_blocks_the_targets_next_challenge_only() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("target", p1(), "donald-duck-musketeer")
        .card_in_play("defender", p2(), "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 2)
        .begin_behavior()
        .play_card("pan")
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("pan", "clang");

    // CLANG! banishes the item as its cost (CR 4.7).
    scenario.expect_in_zone("pan", Zone::Discard, p1());

    // The window opens with the target's next turn.
    scenario.end_turn(p1()).end_turn(p2());
    let challenge = TurnCommand::Challenge {
        challenger: scenario.object("target"),
        defender: scenario.object("defender"),
    };
    let rejection = scenario.expect_command_rejected(challenge);
    assert!(
        matches!(rejection.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the chosen character cannot challenge during its next turn: {rejection:?}"
    );

    // The window closes once that turn is over.
    scenario.end_turn(p1());
    scenario.arrange_object("defender", ObjectArrangement::new().exerted());
    scenario.end_turn(p2());
    scenario
        .challenge("target", "defender")
        .expect_behavior_event(
            support::EventExpectation::new()
                .kind(EventKind::CharacterBanishedInChallenge)
                .affected(&["defender"])
                .banished_by("target"),
        )
        .expect_object_state("target", false, false, 3);
}

#[test]
fn mickey_artful_rogue_misdirection_blocks_the_targets_next_quest_only() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("target", p2(), "maui-demigod")
        .arrange_object("target", ObjectArrangement::new().ready().dry())
        .card_in_hand("mickey", p1(), "mickey-mouse-artful-rogue")
        .card_in_hand("action", p1(), "friends-on-the-other-side")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 10)
        .begin_behavior()
        .play_card("mickey")
        .script([ChoiceScript::bag_from_source("mickey"), ChoiceScript::cards(&["target"])])
        .play_card("action");

    // The trigger fires on the action and opens with the target's next turn.
    scenario.end_turn(p1());
    let quest = TurnCommand::Quest { object: scenario.object("target") };
    let rejection = scenario.expect_command_rejected(quest);
    assert!(
        matches!(rejection.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the chosen character cannot quest during its next turn: {rejection:?}"
    );

    // The window closes once that turn is over.
    scenario.end_turn(p2()).end_turn(p1());
    scenario.quest("target").expect_lore(p2(), 3);
}

#[test]
fn mickey_wayward_sorcerer_discounts_brooms_only_while_in_play() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mickey", p1(), "mickey-mouse-wayward-sorcerer")
        .card_in_hand("broom", p1(), "magic-broom-bucket-brigade")
        .card_in_hand("other", p1(), "aladdin-cornered-swordsman");

    assert_eq!(
        quoted_cost(&scenario, "broom", "magic-broom-bucket-brigade"),
        1,
        "Broom characters cost 1 less while Mickey is in play"
    );
    assert_eq!(
        quoted_cost(&scenario, "other", "aladdin-cornered-swordsman"),
        2,
        "non-Broom cards keep their full price"
    );

    let mickey = scenario.object("mickey");
    scenario
        .machine_mut()
        .state_mut()
        .move_object(mickey, Zone::Discard, p1(), Visibility::FaceUp)
        .expect("banish mickey");
    assert_eq!(
        quoted_cost(&scenario, "broom", "magic-broom-bucket-brigade"),
        2,
        "the discount ends when its source leaves play"
    );
}

#[test]
fn mickey_wayward_sorcerer_returns_a_banished_broom_to_hand() {
    // CEASELESS WORKER: when one of your Broom characters is banished in a
    // challenge, you may return that card to your hand (CR 4.6.9).
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mickey", p1(), "mickey-mouse-wayward-sorcerer")
        .card_in_play("broom", p1(), "magic-broom-bucket-brigade")
        .arrange_object("broom", ObjectArrangement::new().exerted().dry())
        .card_in_play("attacker", p2(), "maui-demigod")
        .active_player(p2())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("mickey"), ChoiceScript::accept()])
        .challenge("attacker", "broom")
        .pump()
        .expect("the banish trigger resolves");

    scenario.expect_in_zone("broom", Zone::Hand, p1());
}

#[test]
fn mickey_wayward_sorcerer_ignores_non_broom_banishments() {
    // CEASELESS WORKER names Broom characters; other banishments of your
    // characters must not trigger it.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mickey", p1(), "mickey-mouse-wayward-sorcerer")
        .card_in_play("victim", p1(), "abu-mischievous-monkey")
        .arrange_object("victim", ObjectArrangement::new().exerted().dry())
        .card_in_play("attacker", p2(), "maui-demigod")
        .active_player(p2())
        .begin_behavior()
        .challenge("attacker", "victim")
        .pump()
        .expect("the challenge resolves without a trigger");

    scenario.expect_not_in_zone("victim", Zone::Hand, p1());
}

#[test]
fn lefou_loyal_discount_requires_gaston_in_play() {
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_hand("lefou", p1(), "lefou-bumbler").card_in_hand(
        "other",
        p1(),
        "aladdin-cornered-swordsman",
    );

    assert_eq!(
        quoted_cost(&scenario, "lefou", "lefou-bumbler"),
        2,
        "without Gaston, LeFou costs full price"
    );

    scenario.card_in_play("gaston", p1(), "gaston-arrogant-hunter");
    assert_eq!(
        quoted_cost(&scenario, "lefou", "lefou-bumbler"),
        1,
        "a character named Gaston turns the discount on"
    );
    assert_eq!(
        quoted_cost(&scenario, "other", "aladdin-cornered-swordsman"),
        2,
        "the reduction is self-referential and never discounts another card"
    );

    let gaston = scenario.object("gaston");
    scenario
        .machine_mut()
        .state_mut()
        .move_object(gaston, Zone::Discard, p1(), Visibility::FaceUp)
        .expect("banish gaston");
    assert_eq!(
        quoted_cost(&scenario, "lefou", "lefou-bumbler"),
        2,
        "losing Gaston turns the discount off again"
    );
}

#[test]
fn let_it_go_inks_the_chosen_character_facedown_and_exerted() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2(), "maui-demigod")
        .card_in_hand("song", p1(), "let-it-go")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("song");

    let card = scenario.card("victim");
    let state = scenario.machine().state();
    let location = state.instances.get(&card).and_then(|i| i.location).expect("moved");
    assert_eq!(
        (location.zone, location.owner),
        (Zone::Inkwell, p2()),
        "the character goes to its own player's inkwell"
    );
    assert!(state.resources.exerted_ink.contains(&card), "the inked character entered exerted");
    assert_eq!(
        state.instances.get(&card).expect("instance").visibility,
        Visibility::FaceDown,
        "the inked character is facedown"
    );
    assert!(state.object_for_instance(card).is_none(), "the character left play");
}

#[test]
fn one_jump_ahead_inks_the_deck_top_facedown_without_revealing() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_deck("under", p1(), "sudden-chill")
        .card_in_deck("top", p1(), "healing-glow")
        .card_in_hand("song", p1(), "one-jump-ahead")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 2);

    let deck =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1()).expect("deck").to_vec();
    assert_eq!(
        &deck[deck.len() - 2..],
        &[scenario.card("under"), scenario.card("top")],
        "the last arranged deck card sits on top"
    );

    scenario.begin_behavior().script([ChoiceScript::cards(&["top"])]).play_card("song");

    let card = scenario.card("top");
    let state = scenario.machine().state();
    let location = state.instances.get(&card).and_then(|i| i.location).expect("moved");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1()));
    assert!(state.resources.exerted_ink.contains(&card), "the inked card entered exerted");
    assert_eq!(state.instances.get(&card).expect("instance").visibility, Visibility::FaceDown);
    scenario.expect_in_zone("under", Zone::Deck, p1());
    assert!(
        !scenario.behavior_events().iter().any(|event| event.kind == EventKind::CardRevealed),
        "inking the deck top never reveals it"
    );
}

#[test]
fn mickey_detective_inks_the_deck_top_facedown_without_revealing() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_deck("top", p1(), "healing-glow")
        .card_in_hand("detective", p1(), "mickey-mouse-detective")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 3);

    let deck =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1()).expect("deck").to_vec();
    assert_eq!(deck.last().copied(), Some(scenario.card("top")), "the arranged card is on top");

    scenario
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("detective"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["top"]),
        ])
        .play_card("detective");

    let card = scenario.card("top");
    let state = scenario.machine().state();
    let location = state.instances.get(&card).and_then(|i| i.location).expect("moved");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1()));
    assert!(state.resources.exerted_ink.contains(&card), "the inked card entered exerted");
    assert_eq!(state.instances.get(&card).expect("instance").visibility, Visibility::FaceDown);
    scenario.expect_in_play("detective", p1());
    assert!(
        !scenario.behavior_events().iter().any(|event| event.kind == EventKind::CardRevealed),
        "inking the deck top never reveals it"
    );
}

#[test]
fn belle_tinker_reduces_the_next_item_this_turn() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("belle", p1(), "belle-inventive-engineer")
        .arrange_object("belle", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .card_in_hand("other", p1(), "aladdin-cornered-swordsman")
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("belle")])
        .quest("belle");

    assert_eq!(
        quoted_cost(&scenario, "pan", "frying-pan"),
        1,
        "the next item this turn costs 1 less after Belle quests"
    );
    assert_eq!(
        quoted_cost(&scenario, "other", "aladdin-cornered-swordsman"),
        2,
        "non-item cards keep their full price"
    );
}

#[test]
fn maurice_give_it_a_try_reduces_two_for_the_next_item_this_turn() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("maurice", p1(), "maurice-world-famous-inventor")
        .arrange_object("maurice", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .card_in_hand("other", p1(), "aladdin-cornered-swordsman")
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("maurice")])
        .quest("maurice");

    assert_eq!(
        quoted_cost(&scenario, "pan", "frying-pan"),
        0,
        "the next item this turn costs 2 less after Maurice quests"
    );
    assert_eq!(
        quoted_cost(&scenario, "other", "aladdin-cornered-swordsman"),
        2,
        "non-item cards keep their full price"
    );
}

#[test]
fn dr_facilier_returns_a_banished_ally_to_hand() {
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("facilier", p1(), "dr-facilier-agent-provocateur")
        .card_in_play("guard", p1(), "donald-duck-musketeer")
        .arrange_object("guard", ObjectArrangement::new().exerted().dry().damage(4))
        .card_in_play("attacker", p2(), "maui-demigod")
        .active_player(p2())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("facilier"), ChoiceScript::accept()])
        .challenge("attacker", "guard")
        .pump()
        .expect("the banish trigger resolves");

    // INTO THE SHADOWS returned the victim's card to its owner's hand while
    // the banisher stayed in play.
    scenario
        .expect_in_zone("guard", Zone::Hand, p1())
        .expect_in_play("attacker", p2())
        .expect_not_in_zone("attacker", Zone::Hand, p2())
        .expect_not_in_zone("guard", Zone::Hand, p2());
}

#[test]
fn marshmallow_durable_returns_to_hand_when_banished_in_a_challenge() {
    // DURABLE: the banished victim may return to its owner's hand
    // (CR 4.6.9, CR 7.1.6).
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("marshmallow", p1(), "marshmallow-persistent-guardian")
        .arrange_object("marshmallow", ObjectArrangement::new().exerted().dry())
        .card_in_play("attacker", p2(), "maui-demigod")
        .active_player(p2())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("marshmallow"), ChoiceScript::accept()])
        .challenge("attacker", "marshmallow");

    scenario.expect_in_zone("marshmallow", Zone::Hand, p1());
    assert!(
        scenario.machine().state().object_for_instance(scenario.card("marshmallow")).is_none(),
        "the banished character left play before returning"
    );
}

/// The shape of one recorded payment, for the reduction assertions below.
struct PaymentRecordView {
    declared_ink: u32,
    quoted_ink: u32,
    modifier_adjustment: i32,
    consumed_modifiers: usize,
}

/// The payment record of the labeled card's play, if any.
fn payment_record(scenario: &BehaviorScenario, label: &str) -> PaymentRecordView {
    let card = scenario.card(label);
    let history = &scenario.machine().state().payments.history;
    let record = history
        .iter()
        .find(|record| record.source_instance == Some(card))
        .unwrap_or_else(|| panic!("no payment record for {label}"));
    PaymentRecordView {
        declared_ink: record.declared_ink,
        quoted_ink: record.quoted_ink,
        modifier_adjustment: record.modifier_adjustment,
        consumed_modifiers: record.consumed_modifiers.len(),
    }
}

/// GIVE IT A TRY (maurice-world-famous-inventor): the floating reduction pays
/// for exactly one item — the next item pays in full — two quest triggers
/// stack onto the same next item (both consumed, floored at zero: the printed
/// "next item" wording does not forbid stacking, so the observed semantics
/// are pinned), and an unused reduction is gone the next turn (CR 4.3.6).
#[test]
fn maurice_reduction_is_consumed_stacks_and_expires() {
    // The first item consumes the reduction; the second pays in full.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("maurice", p1(), "maurice-world-famous-inventor")
        .arrange_object("maurice", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .card_in_hand("dingle", p1(), "dinglehopper")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("maurice")])
        .quest("maurice")
        .script([ChoiceScript::bag_from_source("maurice"), ChoiceScript::decline()])
        .play_card("pan")
        .script([ChoiceScript::bag_from_source("maurice"), ChoiceScript::decline()])
        .play_card("dingle");

    let pan = payment_record(&scenario, "pan");
    assert_eq!((pan.declared_ink, pan.quoted_ink), (2, 0), "the next item pays 2 less");
    assert_eq!(pan.consumed_modifiers, 1, "the reduction is consumed by the first item");
    let dingle = payment_record(&scenario, "dingle");
    assert_eq!((dingle.declared_ink, dingle.quoted_ink), (1, 1), "the second item pays full");
    assert_eq!(dingle.consumed_modifiers, 0, "nothing is left for the second item");

    // Two quest triggers stack onto the same next item.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("maurice", p1(), "maurice-world-famous-inventor")
        .arrange_object("maurice", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("maurice")])
        .quest("maurice");
    scenario
        .arrange_object("maurice", ObjectArrangement::new().ready().dry())
        .script([ChoiceScript::bag_from_source("maurice")])
        .quest("maurice")
        .script([ChoiceScript::bag_from_source("maurice"), ChoiceScript::decline()])
        .play_card("pan");

    let stacked = payment_record(&scenario, "pan");
    assert_eq!((stacked.declared_ink, stacked.quoted_ink), (2, 0), "stacked reductions floor at 0");
    assert_eq!(stacked.consumed_modifiers, 2, "both stacked reductions are consumed");
    assert_eq!(stacked.modifier_adjustment, -4, "both 2-ink reductions applied");

    // An unused reduction expires with the turn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("maurice", p1(), "maurice-world-famous-inventor")
        .arrange_object("maurice", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("maurice")])
        .quest("maurice")
        .end_turn(p1())
        .end_turn(p2())
        .script([ChoiceScript::bag_from_source("maurice"), ChoiceScript::decline()])
        .play_card("pan");

    let expired = payment_record(&scenario, "pan");
    assert_eq!((expired.declared_ink, expired.quoted_ink), (2, 2), "the reduction expired");
    assert_eq!(expired.consumed_modifiers, 0);
}

/// TINKER (belle-inventive-engineer): the 1-ink reduction pays for exactly
/// one item — the next item pays in full — two quest triggers stack onto the
/// same next item (both consumed, floored at zero: the printed "next item"
/// wording does not forbid stacking, so the observed semantics are pinned),
/// and an unused reduction is gone the next turn (CR 4.3.6).
#[test]
fn belle_tinker_reduction_is_consumed_stacks_and_expires() {
    // The first item consumes the reduction; the second pays in full.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("belle", p1(), "belle-inventive-engineer")
        .arrange_object("belle", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .card_in_hand("dingle", p1(), "dinglehopper")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("belle")])
        .quest("belle")
        .play_card("pan")
        .play_card("dingle");

    let pan = payment_record(&scenario, "pan");
    assert_eq!((pan.declared_ink, pan.quoted_ink), (2, 1), "the next item pays 1 less");
    assert_eq!(pan.consumed_modifiers, 1, "the reduction is consumed by the first item");
    let dingle = payment_record(&scenario, "dingle");
    assert_eq!((dingle.declared_ink, dingle.quoted_ink), (1, 1), "the second item pays full");
    assert_eq!(dingle.consumed_modifiers, 0, "nothing is left for the second item");

    // Two quest triggers stack onto the same next item.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("belle", p1(), "belle-inventive-engineer")
        .arrange_object("belle", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("belle")])
        .quest("belle");
    scenario
        .arrange_object("belle", ObjectArrangement::new().ready().dry())
        .script([ChoiceScript::bag_from_source("belle")])
        .quest("belle")
        .play_card("pan");

    let stacked = payment_record(&scenario, "pan");
    assert_eq!((stacked.declared_ink, stacked.quoted_ink), (2, 0), "stacked reductions floor at 0");
    assert_eq!(stacked.consumed_modifiers, 2, "both stacked reductions are consumed");
    assert_eq!(stacked.modifier_adjustment, -2, "both 1-ink reductions applied");

    // An unused reduction expires with the turn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("belle", p1(), "belle-inventive-engineer")
        .arrange_object("belle", ObjectArrangement::new().ready().dry())
        .card_in_hand("pan", p1(), "frying-pan")
        .cards_in_inkwell(p1(), "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("belle")])
        .quest("belle")
        .end_turn(p1())
        .end_turn(p2())
        .play_card("pan");

    let expired = payment_record(&scenario, "pan");
    assert_eq!((expired.declared_ink, expired.quoted_ink), (2, 2), "the reduction expired");
    assert_eq!(expired.consumed_modifiers, 0);
}
