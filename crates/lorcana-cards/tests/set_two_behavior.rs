//! Set 2 (Rise of the Floodborn) behavior tests over the committed corpus.
//!
//! The registry loads leniently so tests run while the set's encoding
//! campaign is under way: cards whose printed abilities are still
//! `Unencoded` placeholders are tolerated at build time, and each test
//! exercises the card it names through the shared support harness. The
//! set-1 modules stay strictly scoped to Set 1; when Set 2 completes, its
//! registry could build strictly here.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::ability::AbilityId;
use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::{Characteristic, Duration, EventKind, ValueExpr};
use lorcana_core::state::modifier::{AmountTiming, ApplicationMode, ModifierOperation};
use lorcana_core::state::{PlayerId, Zone};
use lorcana_core::turn::TurnCommand;
use support::{BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement};

#[test]
fn beast_tragic_hero_start_of_turn_draws_when_undamaged_and_boosts_when_damaged() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("beast", p1, "beast-tragic-hero")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);

    // Undamaged: IT'S BETTER THIS WAY draws a card at the start of the
    // controller's turn, on top of the turn draw, and the +4 {S} branch
    // never applies (CR 3.2.1.4). The trigger queues and resolves through
    // the start-of-turn bag pass, so it is scripted before p1's turn starts.
    scenario
        .script([ChoiceScript::bag_from_source("beast")])
        .end_turn(p2)
        .expect_zone_count(Zone::Hand, p1, 2)
        .expect_zone_count(Zone::Hand, p2, 1)
        .expect_characteristic("beast", Characteristic::Strength, 3);

    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("beast", p1, "beast-tragic-hero")
        .arrange_object("beast", ObjectArrangement::new().damage(1))
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);

    scenario
        .script([ChoiceScript::bag_from_source("beast")])
        .end_turn(p2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_characteristic("beast", Characteristic::Strength, 7);
}

#[test]
fn alice_growinggirl_grants_support_to_others_and_conditional_lore_at_ten_strength() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("alice", p1, "alice-growing-girl")
        .card_in_play("ally", p1, "cobra-bubbles-just-a-social-worker")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .active_player(p1);

    // GOOD ADVICE: Alice's other characters gain Support; she excludes
    // herself and the opponent's board gains nothing (CR 8.2.2).
    scenario
        .expect_keyword("ally", KeywordKind::Support, true)
        .expect_keyword("alice", KeywordKind::Support, false)
        .expect_keyword("opposing", KeywordKind::Support, false)
        .expect_characteristic("alice", Characteristic::Lore, 1);

    // WHAT DID I DO?: below 10 {S} the +4 {L} is off; at 10 {S} it applies
    // continuously.
    let alice = scenario.object("alice");
    scenario
        .machine_mut()
        .state_mut()
        .add_modifier(
            alice,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(9),
            AmountTiming::Continuous,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            None,
            p1,
        )
        .expect("arrange strength boost");
    scenario.expect_characteristic("alice", Characteristic::Strength, 10).expect_characteristic(
        "alice",
        Characteristic::Lore,
        5,
    );
}

#[test]
fn bashful_hopeless_romantic_quests_only_with_another_seven_dwarfs_in_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("bashful", p1, "bashful-hopeless-romantic")
        .card_in_play("opposing", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior();

    // OH, GOSH!: without another Seven Dwarfs character, Bashful cannot
    // quest.
    let bashful = scenario.object("bashful");
    scenario.expect_command_rejected(TurnCommand::Quest { object: bashful });

    // A friendly Seven Dwarfs character satisfies the condition and the
    // quest resolves for its printed lore.
    scenario.card_in_play("happy", p1, "happy-good-natured").quest("bashful").expect_lore(p1, 3);
}

#[test]
fn arthur_wizards_apprentice_returns_another_character_to_gain_lore() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("arthur", p1, "arthur-wizards-apprentice")
        .card_in_play("other", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("arthur"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["other"]),
        ])
        .quest("arthur");

    // STUDENT: returning another chosen character of yours to your hand pays
    // for the 2 lore, on top of the quest's own lore; the returned card
    // leaves play (CR 1.5.5).
    scenario
        .expect_lore(p1, 3)
        .expect_in_zone("other", Zone::Hand, p1)
        .expect_in_play("arthur", p1);
}

#[test]
fn arthur_wizards_apprentice_decline_gains_only_the_quest_lore() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("arthur", p1, "arthur-wizards-apprentice")
        .card_in_play("other", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("arthur"), ChoiceScript::decline()])
        .quest("arthur");

    // Declining the optional return skips the whole cost-then-benefit: only
    // the quest's printed lore, no movement.
    scenario.expect_lore(p1, 1).expect_in_play("other", p1);
}

#[test]
fn charge_grants_challenger_and_resist_until_the_turn_ends() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_hand("charge", p1, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["ally"])])
        .play_card("charge");

    // Chosen character gains Challenger +2 and Resist +2 this turn; both
    // grants land on the same chosen character (CR 6.6).
    scenario
        .expect_in_zone("charge", Zone::Discard, p1)
        .expect_keyword("ally", KeywordKind::Challenger, true)
        .expect_keyword("ally", KeywordKind::Resist, true);

    // "this turn": both grants expire at the turn boundary (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("ally", KeywordKind::Challenger, false).expect_keyword(
        "ally",
        KeywordKind::Resist,
        false,
    );
}

#[test]
fn croquet_mallet_banishes_itself_to_grant_rush_for_the_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mallet", p1, "croquet-mallet")
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("mallet", "hurtling_hedgehog");

    // HURTLING HEDGEHOG: banishing the item is the whole cost, and the
    // chosen character gains Rush for the turn (CR 8.9.1).
    scenario.expect_in_zone("mallet", Zone::Discard, p1).expect_keyword(
        "target",
        KeywordKind::Rush,
        true,
    );

    // "this turn": the grant expires at the turn boundary (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("target", KeywordKind::Rush, false);
}

#[test]
fn cruella_de_vil_fashionable_cruiser_gains_evasive_only_during_her_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("cruella", p1, "cruella-de-vil-fashionable-cruiser").active_player(p1);

    // NOW GET GOING: during her controller's turn Cruella has Evasive.
    scenario.expect_keyword("cruella", KeywordKind::Evasive, true);

    // The grant tracks the active player continuously (CR 6.4.2): off on
    // the opponent's turn, back on when her turn returns.
    scenario.end_turn(p1);
    scenario.expect_keyword("cruella", KeywordKind::Evasive, false);
    scenario.end_turn(p2);
    scenario.expect_keyword("cruella", KeywordKind::Evasive, true);
}

#[test]
fn daisy_duck_secret_agent_makes_each_opponent_discard_a_card_on_quest() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("daisy", p1, "daisy-duck-secret-agent")
        .card_in_hand("victim", p2, "piglet-very-small-animal")
        .card_in_hand("keeper", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("mine", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("daisy"), ChoiceScript::cards(&["victim"])])
        .quest("daisy");

    // THWART: the opposing player chooses which of their own cards to
    // discard; Daisy's controller's hand is untouched (CR 6.2).
    scenario
        .expect_lore(p1, 2)
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_in_zone("keeper", Zone::Hand, p2)
        .expect_in_zone("mine", Zone::Hand, p1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardDiscarded).affected(&["victim"]),
        );
}

#[test]
fn donald_duck_sleepwalker_gains_strength_when_an_action_is_played() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("donald", p1, "donald-duck-sleepwalker")
        .card_in_hand("charge", p1, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["donald"]), ChoiceScript::bag_from_source("donald")])
        .play_card("charge");

    // STARTLED AWAKE: playing the action boosts Donald on top of his
    // printed 0 {S} (CR 6.2 triggers queue from the play event).
    scenario.expect_characteristic("donald", Characteristic::Strength, 2);

    // "this turn": the boost expires at the end-of-turn checkpoint (CR 3.4).
    scenario.end_turn(p1);
    scenario.expect_characteristic("donald", Characteristic::Strength, 0);
}

#[test]
fn dragon_gem_returns_a_support_character_from_discard_to_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("gem", p1, "dragon-gem")
        .card_in_discard("support", p1, "happy-good-natured")
        .card_in_discard("plain", p1, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["support"])])
        .activate_ability("gem", "bring_back_to_life");

    // BRING BACK TO LIFE: {E}, 3 {I} — the Support filter reads printed
    // keywords in the discard (CR 6.4.2.3), so only Happy is a legal
    // candidate, and the item exerted to pay.
    scenario
        .expect_in_zone("support", Zone::Hand, p1)
        .expect_in_zone("plain", Zone::Discard, p1)
        .expect_object_state("gem", false, false, 0);
}

#[test]
fn fairy_godmother_pure_heart_exerts_a_chosen_character_on_cinderella() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("godmother", p1, "fairy-godmother-pure-heart")
        .card_in_hand("cindy", p1, "cinderella-ballroom-sensation")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("godmother"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .play_card("cindy");

    // JUST LEAVE IT TO ME: the name filter matches the printed name
    // "Cinderella" regardless of version, and accepting exerts any chosen
    // character — here the opponent's (CR 6.2, CR 8.15.2).
    scenario
        .expect_in_play("cindy", p1)
        .expect_object_state("victim", false, false, 0)
        .expect_object_state("cindy", true, true, 0);
}

#[test]
fn belle_hidden_archer_makes_the_challenger_discard_their_hand() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("belle", p1, "belle-hidden-archer")
        .card_in_play("attacker", p2, "eudora-accomplished-seamstress")
        .card_in_hand("doomed", p2, "piglet-very-small-animal")
        .card_in_hand("safe", p1, "tiana-diligent-waitress")
        .arrange_object("belle", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .script([ChoiceScript::bag_from_source("belle")])
        .challenge("attacker", "belle");

    // THORNY ARROWS: declaring the challenge against Belle discards the
    // challenging player's whole hand before damage resolves
    // (CR 4.6.4.5, CR 4.6.6); Belle's own hand is untouched.
    scenario
        .expect_in_zone("doomed", Zone::Discard, p2)
        .expect_zone_count(Zone::Hand, p2, 0)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardDiscarded).affected(&["doomed"]),
        );
}

#[test]
fn fang_crossbow_weakens_a_character_and_banishes_dragons() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // CAREFUL AIM: {E}, 2 {I} — chosen character gets -2 {S} this turn.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("crossbow", p1, "fang-crossbow")
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("crossbow", "careful_aim");
    scenario.expect_characteristic("target", Characteristic::Strength, 3);
    scenario.end_turn(p1);
    scenario.expect_characteristic("target", Characteristic::Strength, 5);

    // STAY BACK!: {E}, Banish this item — the Dragon classification
    // constrains the choice seam (CR 8.15.1): with no Dragon in play the
    // mandatory selection has no legal candidate, so nothing is banished
    // even though the item left play as the cost (CR 1.7.7).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("crossbow", p1, "fang-crossbow")
        .card_in_play("not_a_dragon", p2, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior()
        .activate_ability("crossbow", "stay_back");
    scenario.expect_in_zone("crossbow", Zone::Discard, p1).expect_in_play("not_a_dragon", p2);
}

#[test]
fn four_dozen_eggs_grants_resist_until_the_start_of_your_next_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mine", p1, "tiana-diligent-waitress")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .card_in_hand("eggs", p1, "four-dozen-eggs")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .play_card("eggs");

    // FOUR DOZEN EGGS: every one of the controller's characters gains
    // Resist +2; the opponent's board gains nothing (CR 6.6).
    scenario
        .expect_in_zone("eggs", Zone::Discard, p1)
        .expect_keyword("mine", KeywordKind::Resist, true)
        .expect_keyword("opposing", KeywordKind::Resist, false);

    // "Until the start of your next turn": the grant survives the
    // opponent's turn and expires when the controller's turn begins
    // (CR 3.2.1.3).
    scenario.end_turn(p1);
    scenario.expect_keyword("mine", KeywordKind::Resist, true);
    scenario.end_turn(p2);
    scenario.expect_keyword("mine", KeywordKind::Resist, false);
}

#[test]
fn gaston_intellectual_powerhouse_looks_at_top_three_and_may_take_one_into_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_deck("top1", p1, "charge")
        .card_in_deck("top2", p1, "hold-still")
        .card_in_deck("top3", p1, "improvise")
        .card_in_hand("gaston", p1, "gaston-intellectual-powerhouse")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1);
    // The deck holds exactly the three looked-at cards, so the look reads
    // a known set regardless of deck order.
    let kept = [scenario.card("top1"), scenario.card("top2"), scenario.card("top3")];
    support::strip_deck_except(&mut scenario, p1, &kept);

    // DEVELOPED BRAIN: taking one of the three moves it to the hand and
    // the rest to the bottom of the deck (CR 6.2).
    scenario
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("gaston"),
            ChoiceScript::cards(&["top1"]),
            ChoiceScript::ordering(&["top2", "top3"]),
        ])
        .play_card("gaston");
    scenario
        .expect_in_zone("top1", Zone::Hand, p1)
        .expect_in_zone("top2", Zone::Deck, p1)
        .expect_in_zone("top3", Zone::Deck, p1)
        .expect_zone_count(Zone::Deck, p1, 2)
        .expect_zone_count(Zone::Hand, p1, 1);

    // Declining the optional take leaves all three on the bottom (CR 6.2
    // "may" clause: zero is a legal answer to the up-to-one selection).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_deck("top1", p1, "charge")
        .card_in_deck("top2", p1, "hold-still")
        .card_in_deck("top3", p1, "improvise")
        .card_in_hand("gaston", p1, "gaston-intellectual-powerhouse")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1);
    let kept = [scenario.card("top1"), scenario.card("top2"), scenario.card("top3")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("gaston"),
            ChoiceScript::cards(&[]),
            ChoiceScript::ordering(&["top1", "top2", "top3"]),
        ])
        .play_card("gaston");
    scenario.expect_zone_count(Zone::Deck, p1, 3).expect_zone_count(Zone::Hand, p1, 0);
}

#[test]
fn gaston_scheming_suitor_gets_plus_three_strength_while_an_opponent_hand_is_empty() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // YES, I'M INTIMIDATING: the +3 {S} is off while the opponent still
    // holds a card (CR 8.2.2 conditions re-evaluate continuously).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("gaston", p1, "gaston-scheming-suitor")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .card_in_hand("victim", p2, "charge")
        .active_player(p1);
    scenario.expect_characteristic("gaston", Characteristic::Strength, 1);

    // With the opposing hand empty the condition holds and Gaston reads
    // 4 {S}; his own hand is irrelevant.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("gaston", p1, "gaston-scheming-suitor")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .card_in_hand("mine", p1, "charge")
        .active_player(p1);
    scenario.expect_characteristic("gaston", Characteristic::Strength, 4);
}

#[test]
fn heihei_persistent_presence_returns_to_hand_when_banished_in_a_challenge() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("heihei", p1, "heihei-persistent-presence")
        .arrange_object("heihei", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .script([ChoiceScript::bag_from_source("heihei")])
        .challenge("attacker", "heihei");

    // HE'S BACK!: banishment by challenge damage returns the card to its
    // owner's hand instead of resting in the discard (CR 1.8.1.4, CR 6.2).
    scenario.expect_in_zone("heihei", Zone::Hand, p1).expect_not_in_zone(
        "heihei",
        Zone::Discard,
        p1,
    );
}

#[test]
fn hold_still_removes_up_to_four_damage_from_a_chosen_character() {
    let p1 = PlayerId::new(1);

    // With 3 damage on the target, "up to 4" removes all of it (CR 8.9.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hurt", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .card_in_hand("song", p1, "hold-still")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .play_card("song");
    scenario.expect_object_state("hurt", true, false, 0);

    // More damage than the cap: only 4 of the 5 come off (CR 8.9.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hurt", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(5))
        .card_in_hand("song", p1, "hold-still")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .play_card("song");
    scenario.expect_object_state("hurt", true, false, 1);
}

#[test]
fn honest_john_not_that_honest_makes_each_opponent_lose_lore_on_a_floodborn_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("john", p1, "honest-john-not-that-honest")
        .card_in_hand("beast", p1, "beast-tragic-hero")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .lore(p2, 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("john")])
        .play_card("beast");

    // EASY STREET: playing the Floodborn Beast makes the opposing player
    // lose 1 lore (CR 6.2); the controller's own lore is untouched.
    scenario.expect_lore(p2, 1).expect_lore(p1, 0).expect_behavior_event(
        EventExpectation::new().kind(EventKind::LoreLost).affecting_players(&[p2]),
    );
}

#[test]
fn hypnotize_makes_each_opponent_discard_then_draws_a_card() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("song", p1, "hypnotize")
        .card_in_hand("victim", p2, "piglet-very-small-animal")
        .card_in_hand("keeper", p2, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("song");

    // Each opposing player chooses their own discard; the controller's
    // draw follows the discards (CR 6.2, CR 8.9.2 sequencing).
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_in_zone("keeper", Zone::Hand, p2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardDiscarded).affected(&["victim"]),
        )
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn go_the_distance_readies_a_damaged_character_and_denies_questing() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .arrange_object("target", ObjectArrangement::new().exerted().dry().damage(1))
        .card_in_hand("song", p1, "go-the-distance")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("song");

    // GO THE DISTANCE: the damaged character readies and the draw resolves,
    // but "can't quest for the rest of this turn" rejects the declaration
    // (CR 4.5.1.2, CR 8.9.2).
    let target = scenario.object("target");
    scenario.expect_object_state("target", true, false, 1);
    scenario.expect_command_rejected(TurnCommand::Quest { object: target });
    scenario.expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn bounce_returns_one_of_yours_to_hand_and_another_to_its_owners_hand() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mine", p1, "tiana-diligent-waitress")
        .card_in_play("theirs", p2, "piglet-very-small-animal")
        .card_in_hand("song", p1, "bounce")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["mine"]), ChoiceScript::cards(&["theirs"])])
        .play_card("song");

    // BOUNCE: the returned character of yours lands in your hand; the
    // second character returns to ITS player's hand, not the discard
    // (CR 8.9.2).
    scenario
        .expect_in_zone("mine", Zone::Hand, p1)
        .expect_in_zone("theirs", Zone::Hand, p2)
        .expect_not_in_zone("theirs", Zone::Discard, p2);
}

#[test]
fn improvise_boosts_a_chosen_character_and_draws() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .card_in_hand("song", p1, "improvise")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("song");

    // IMPROVISE: +1 {S} on top of the printed 1 {S} (CR 8.9.2).
    scenario.expect_characteristic("target", Characteristic::Strength, 2);

    // "This turn": the boost expires at the end-of-turn checkpoint (CR 3.4).
    scenario.end_turn(p1);
    scenario.expect_characteristic("target", Characteristic::Strength, 1);
}

#[test]
fn chief_bogo_respected_officer_damages_each_opposing_character_on_a_floodborn_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("bogo", p1, "chief-bogo-respected-officer")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .card_in_play("other", p2, "tiana-diligent-waitress")
        .card_in_hand("beast", p1, "beast-tragic-hero")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("bogo")])
        .play_card("beast");

    // INSUBORDINATION!: each opposing character takes 1 damage (CR 6.2);
    // the controller's own board takes none.
    scenario
        .expect_object_state("victim", true, false, 1)
        .expect_object_state("other", true, false, 1)
        .expect_object_state("bogo", true, false, 0);
}

#[test]
fn jafar_dreadnought_draws_when_banishing_in_a_challenge_during_his_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("jafar", p1, "jafar-dreadnought")
        .card_in_play("victim", p2, "tiana-diligent-waitress")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jafar"), ChoiceScript::accept()])
        .challenge("jafar", "victim");

    // NOW WHERE WERE WE?: banishing the defender in a challenge during
    // Jafar's own turn draws a card (CR 6.2, CR 4.6.4.5).
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CharacterBanishedInChallenge),
        )
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn jafar_royal_vizier_gains_evasive_only_during_his_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("vizier", p1, "jafar-royal-vizier").active_player(p1);

    // I DON'T TRUST HIM, SIRE: during his controller's turn the vizier has
    // Evasive (CR 8.7.1).
    scenario.expect_keyword("vizier", KeywordKind::Evasive, true);

    // On the opponent's turn the grant lapses, and it returns with p1's
    // next turn (CR 3.4).
    scenario.end_turn(p1);
    scenario.expect_keyword("vizier", KeywordKind::Evasive, false);
    scenario.end_turn(p2);
    scenario.expect_keyword("vizier", KeywordKind::Evasive, true);
}

#[test]
fn jasmine_heir_of_agrabah_removes_up_to_one_damage_on_play() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hurt", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .card_in_hand("jasmine", p1, "jasmine-heir-of-agrabah")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jasmine"), ChoiceScript::cards(&["hurt"])])
        .play_card("jasmine");

    // I'M A FAST LEARNER: "up to 1" removes only one of the two damage
    // markers (CR 8.9.2).
    scenario
        .expect_object_state("hurt", true, false, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageRemoved));
}

#[test]
fn jiminy_cricket_pinocchios_conscience_draws_only_with_pinocchio_in_play() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pinocchio", p1, "pinocchio-star-attraction")
        .card_in_hand("jiminy", p1, "jiminy-cricket-pinocchios-conscience")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jiminy"), ChoiceScript::accept()])
        .play_card("jiminy");

    // THAT STILL, SMALL VOICE: the intervening "if you have a character
    // named Pinocchio in play" holds, so the draw resolves (CR 6.2).
    scenario
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));

    // Without a Pinocchio the trigger never queues: playing Jiminy leaves
    // his controller with an empty hand (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("jiminy", p1, "jiminy-cricket-pinocchios-conscience")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .play_card("jiminy");
    scenario.expect_zone_count(Zone::Hand, p1, 0);
}

#[test]
fn kronk_junior_chipmunk_deals_two_damage_after_banishing_in_a_challenge() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("kronk", p1, "kronk-junior-chipmunk")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .card_in_play("bystander", p2, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("kronk"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["bystander"]),
        ])
        .challenge("kronk", "victim");

    // SCOUT LEADER: the challenge banishment lets Kronk's controller deal
    // 2 damage to any chosen character (CR 6.2, CR 4.6.4.5).
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_object_state("bystander", true, false, 2)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageDealt));
}

#[test]
fn kuzco_wanted_llama_draws_when_banished() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("kuzco", p1, "kuzco-wanted-llama")
        .arrange_object("kuzco", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .script([ChoiceScript::bag_from_source("kuzco"), ChoiceScript::accept()])
        .challenge("attacker", "kuzco");

    // OK, WHERE AM I?: any banishment of Kuzco — a challenge here — lets
    // his controller draw (CR 1.8.1.4, CR 6.2).
    scenario
        .expect_in_zone("kuzco", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn last_cannon_activates_to_grant_challenger_for_the_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("cannon", p1, "last-cannon")
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("cannon", "arm_yourself");

    // ARM YOURSELF: 1 {I} plus banishing the item is the whole cost, and
    // the chosen character gains Challenger +3 for the turn (CR 8.9.1).
    scenario.expect_in_zone("cannon", Zone::Discard, p1).expect_keyword(
        "target",
        KeywordKind::Challenger,
        true,
    );

    // "this turn": the grant expires at the turn boundary (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("target", KeywordKind::Challenger, false);
}

#[test]
fn lawrence_jealous_manservant_gets_plus_four_strength_only_while_undamaged() {
    let p1 = PlayerId::new(1);

    // Undamaged: PAYBACK applies on top of his printed 0 {S} (CR 8.1.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("lawrence", p1, "lawrence-jealous-manservant").active_player(p1);
    scenario.expect_characteristic("lawrence", Characteristic::Strength, 4);

    // Any damage turns the boost off (CR 8.1.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("lawrence", p1, "lawrence-jealous-manservant")
        .arrange_object("lawrence", ObjectArrangement::new().damage(1))
        .active_player(p1);
    scenario.expect_characteristic("lawrence", Characteristic::Strength, 0);
}

#[test]
fn legend_of_the_sword_in_the_stone_grants_challenger_for_the_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_hand("legend", p1, "legend-of-the-sword-in-the-stone")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["ally"])])
        .play_card("legend");

    // The chosen character gains Challenger +3 this turn (CR 6.6).
    scenario.expect_in_zone("legend", Zone::Discard, p1).expect_keyword(
        "ally",
        KeywordKind::Challenger,
        true,
    );

    // "this turn": the grant expires at the turn boundary (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("ally", KeywordKind::Challenger, false);
}

#[test]
fn let_the_storm_rage_on_deals_two_damage_and_draws() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("victim", p2, "tiana-diligent-waitress")
        .card_in_hand("storm", p1, "let-the-storm-rage-on")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("storm");

    // The song deals its 2 damage, then the controller draws (CR 6.2,
    // CR 8.9.2 sequencing).
    scenario
        .expect_object_state("victim", true, false, 2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageDealt))
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn li_shang_archery_instructor_grants_evasive_to_your_characters_on_quest() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("shang", p1, "li-shang-archery-instructor")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("shang")])
        .quest("shang");

    // ARCHERY LESSON: every one of his controller's characters — Shang
    // included — gains Evasive, but no opposing character does (CR 6.2).
    scenario
        .expect_lore(p1, 2)
        .expect_keyword("shang", KeywordKind::Evasive, true)
        .expect_keyword("ally", KeywordKind::Evasive, true)
        .expect_keyword("opposing", KeywordKind::Evasive, false);

    // "this turn": the grants expire at the turn boundary (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("ally", KeywordKind::Evasive, false);
}

#[test]
fn bucky_squirrel_squeak_tutor_shift_floodborn_play_discards_and_base_play_does_not() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // A base play of the same Floodborn character never satisfies the "if
    // you used Shift" filter, so SQUEAK never queues and the opponent's hand
    // is untouched (CR 6.2, CR 4.3.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("bucky", p1, "bucky-squirrel-squeak-tutor")
        .card_in_hand("shifted", p1, "beast-tragic-hero")
        .card_in_hand("victim", p2, "piglet-very-small-animal")
        .card_in_hand("keeper", p2, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .play_card("shifted");
    scenario
        .expect_in_play("shifted", p1)
        .expect_in_zone("victim", Zone::Hand, p2)
        .expect_zone_count(Zone::Hand, p2, 2);

    // The same Floodborn character played with Shift makes each opponent
    // choose and discard one of their own cards (CR 6.2, CR 8.10).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("bucky", p1, "bucky-squirrel-squeak-tutor")
        .card_in_play("ground", p1, "beast-forbidding-recluse")
        .card_in_hand("shifted", p1, "beast-tragic-hero")
        .card_in_hand("victim", p2, "piglet-very-small-animal")
        .card_in_hand("keeper", p2, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1);
    let target = scenario.object("ground");
    scenario
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("bucky"), ChoiceScript::cards(&["victim"])])
        .play_card_with("shifted", Some(1), Some(target));
    scenario
        .expect_in_play("shifted", p1)
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_in_zone("keeper", Zone::Hand, p2)
        .expect_zone_count(Zone::Hand, p2, 1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardDiscarded).affected(&["victim"]),
        );
}

#[test]
fn basil_great_mouse_detective_draws_two_on_a_shift_play_and_not_on_a_base_play() {
    let p1 = PlayerId::new(1);

    // A base play never queues THERE'S ALWAYS A CHANCE: no Shift, no draw
    // and no choice to decline (CR 6.2, CR 4.3.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ground", p1, "basil-of-baker-street")
        .card_in_hand("basil", p1, "basil-great-mouse-detective")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1)
        .begin_behavior()
        .play_card("basil");
    scenario.expect_in_play("basil", p1).expect_zone_count(Zone::Hand, p1, 0);

    // Shift play: accepting the option draws 2 cards (CR 8.10, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ground", p1, "basil-of-baker-street")
        .card_in_hand("basil", p1, "basil-great-mouse-detective")
        .card_in_deck("draw1", p1, "charge")
        .card_in_deck("draw2", p1, "hold-still")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1);
    let target = scenario.object("ground");
    scenario
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("basil"), ChoiceScript::accept()])
        .play_card_with("basil", Some(1), Some(target));
    scenario
        .expect_in_play("basil", p1)
        .expect_in_zone("draw1", Zone::Hand, p1)
        .expect_in_zone("draw2", Zone::Hand, p1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn christopher_robin_adventurer_ready_step_gains_lore_only_with_two_other_characters() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Christopher Robin must actually transition from exerted to ready in
    // the Ready step, so he starts exerted; with 2 other characters the
    // intervening condition holds and the trigger gains 2 lore
    // (CR 3.2.1.1, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("chris", p1, "christopher-robin-adventurer")
        .arrange_object("chris", ObjectArrangement::new().exerted())
        .card_in_play("friend1", p1, "tiana-diligent-waitress")
        .card_in_play("friend2", p1, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario
        .script([ChoiceScript::bag_from_source("chris")])
        .end_turn(p2)
        .expect_lore(p1, 2)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::LoreGained));

    // With only one other character the condition fails at trigger time, so
    // nothing queues and no lore is gained (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("chris", p1, "christopher-robin-adventurer")
        .arrange_object("chris", ObjectArrangement::new().exerted())
        .card_in_play("friend1", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .end_turn(p2)
        .expect_lore(p1, 0);
}

#[test]
fn pain_underworld_imp_gets_plus_two_lore_only_at_five_strength() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("pain", p1, "pain-underworld-imp").active_player(p1);

    // Below 5 {S} COMING, YOUR MOST LUGUBRIOUSNESS is off: his printed
    // 1 {L} stands.
    scenario.expect_characteristic("pain", Characteristic::Lore, 1);

    // At 5 {S} the +2 {L} applies continuously on top of the printed lore
    // (CR 8.2.2).
    let pain = scenario.object("pain");
    scenario
        .machine_mut()
        .state_mut()
        .add_modifier(
            pain,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(4),
            AmountTiming::Continuous,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            None,
            p1,
        )
        .expect("arrange strength boost");
    scenario.expect_characteristic("pain", Characteristic::Strength, 5).expect_characteristic(
        "pain",
        Characteristic::Lore,
        3,
    );
}

#[test]
fn flynn_rider_his_own_biggest_fan_loses_lore_for_cards_in_opponents_hands() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // ONE LAST, BIG SCORE: 4 {L} minus one per card in the opponents'
    // hands (CR 8.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("flynn", p1, "flynn-rider-his-own-biggest-fan")
        .card_in_hand("held1", p2, "charge")
        .card_in_hand("held2", p2, "hold-still")
        .active_player(p1);
    scenario.expect_characteristic("flynn", Characteristic::Lore, 2);

    // With the opposing hand empty the debuff lifts entirely; his own hand
    // is irrelevant (CR 8.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("flynn", p1, "flynn-rider-his-own-biggest-fan")
        .card_in_hand("mine", p1, "charge")
        .active_player(p1);
    scenario.expect_characteristic("flynn", Characteristic::Lore, 4);
}

#[test]
fn pack_tactics_gains_lore_for_each_damaged_opposing_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("dmg1", p2, "piglet-very-small-animal")
        .arrange_object("dmg1", ObjectArrangement::new().damage(1))
        .card_in_play("dmg2", p2, "tiana-diligent-waitress")
        .arrange_object("dmg2", ObjectArrangement::new().damage(2))
        .card_in_play("healthy", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_play("mydmg", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("mydmg", ObjectArrangement::new().damage(1))
        .card_in_hand("tactics", p1, "pack-tactics")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .play_card("tactics");

    // One lore per damaged opposing character: the two damaged opponents
    // count, the healthy one and the controller's own damaged character do
    // not (CR 8.9.2).
    scenario.expect_lore(p1, 2);
}

#[test]
fn painting_the_roses_red_weakens_two_chosen_characters_and_draws() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mine", p1, "tiana-diligent-waitress")
        .card_in_play("theirs", p2, "piglet-very-small-animal")
        .card_in_hand("song", p1, "painting-the-roses-red")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["mine", "theirs"])])
        .play_card("song");

    // Up to 2 chosen characters each get -1 {S} this turn, and the
    // controller draws (CR 6.2, CR 8.9.2).
    scenario
        .expect_characteristic("mine", Characteristic::Strength, 0)
        .expect_characteristic("theirs", Characteristic::Strength, 1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));

    // "this turn": the debuff expires at the turn boundary (CR 3.4).
    scenario.end_turn(p1);
    scenario.expect_characteristic("mine", Characteristic::Strength, 1);
}

#[test]
fn nothing_to_hide_reveals_each_opponents_hand_and_draws() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("victim1", p2, "piglet-very-small-animal")
        .card_in_hand("victim2", p2, "charge")
        .card_in_hand("song", p1, "nothing-to-hide")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .play_card("song");

    // Each opponent reveals their hand: the reveal is observable and the
    // cards stay in hand, and the draw follows (CR 6.2, CR 1.9).
    scenario
        .expect_in_zone("victim1", Zone::Hand, p2)
        .expect_in_zone("victim2", Zone::Hand, p2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardRevealed).affected(&["victim1", "victim2"]),
        )
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn falling_down_the_rabbit_hole_puts_each_players_chosen_character_into_their_inkwell() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mine", p1, "tiana-diligent-waitress")
        .card_in_play("theirs", p2, "piglet-very-small-animal")
        .card_in_hand("hole", p1, "falling-down-the-rabbit-hole")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["mine"]), ChoiceScript::cards(&["theirs"])])
        .play_card("hole");

    // Each player chooses one of their own characters, and each lands in
    // its owner's inkwell, facedown and exerted (CR 8.9.2, CR 7.5.6).
    scenario.expect_in_zone("mine", Zone::Inkwell, p1).expect_in_zone("theirs", Zone::Inkwell, p2);
}

#[test]
fn dr_facilier_fortune_teller_denies_questing_during_the_targets_next_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("facilier", p1, "dr-facilier-fortune-teller")
        .card_in_play("target", p2, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("facilier"), ChoiceScript::cards(&["target"])])
        .quest("facilier");

    // YOU'RE IN MY WORLD: the chosen opposing character cannot quest during
    // their next turn (CR 4.5.1.2, CR 6.2).
    scenario.end_turn(p1);
    let target = scenario.object("target");
    scenario.expect_command_rejected(TurnCommand::Quest { object: target });

    // The denial covers exactly that turn: questing works again the turn
    // after (CR 6.2).
    scenario.end_turn(p2).end_turn(p1).quest("target");
    scenario.expect_object_state("target", false, false, 0);
}

#[test]
fn panic_underworld_imp_boosts_the_chosen_character_and_four_when_named_pain() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // I CAN HANDLE IT: the chosen character is named Pain, so he gets
    // +4 {S} instead of +2 (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pain", p1, "pain-underworld-imp")
        .card_in_hand("panic", p1, "panic-underworld-imp")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("panic"), ChoiceScript::cards(&["pain"])])
        .play_card("panic");
    scenario.expect_in_play("panic", p1).expect_characteristic("pain", Characteristic::Strength, 5);

    // Any other chosen character gets +2 {S} this turn (CR 6.2, CR 3.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("stranger", p2, "piglet-very-small-animal")
        .card_in_hand("panic", p1, "panic-underworld-imp")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("panic"), ChoiceScript::cards(&["stranger"])])
        .play_card("panic");
    scenario.expect_characteristic("stranger", Characteristic::Strength, 4);
    scenario.end_turn(p1);
    scenario.expect_characteristic("stranger", Characteristic::Strength, 2);
}

#[test]
fn pawpsicle_may_draw_on_play_and_redwood_removes_up_to_two_damage() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hurt", p2, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .card_in_hand("pawp", p1, "pawpsicle")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("pawp"), ChoiceScript::accept()])
        .play_card("pawp");

    // JUMBO POP: accepting the option draws a card (CR 6.2).
    scenario
        .expect_in_play("pawp", p1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));

    // THAT'S REDWOOD: banishing the item pays the whole cost, and "up to 2"
    // removes only two of the three damage (CR 8.9.1, CR 8.9.2).
    scenario.script([ChoiceScript::cards(&["hurt"])]).activate_ability("pawp", "thats_redwood");
    scenario.expect_in_zone("pawp", Zone::Discard, p1).expect_object_state("hurt", true, false, 1);
}

#[test]
fn perplexing_signposts_banishes_itself_to_return_a_character_of_yours_to_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("signpost", p1, "perplexing-signposts")
        .card_in_play("mine", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["mine"])])
        .activate_ability("signpost", "to_wonderland");

    // TO WONDERLAND: banishing the item is the whole cost, and the chosen
    // character of yours returns to your hand (CR 8.9.1, CR 8.9.2).
    scenario.expect_in_zone("signpost", Zone::Discard, p1).expect_in_zone("mine", Zone::Hand, p1);
}

#[test]
fn nick_wilde_wily_fox_returns_a_pawpsicle_from_the_discard_on_play() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_discard("pawp", p1, "pawpsicle")
        .card_in_discard("other", p1, "charge")
        .card_in_hand("nick", p1, "nick-wilde-wily-fox")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("nick"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["pawp"]),
        ])
        .play_card("nick");

    // IT'S CALLED A HUSTLE: only the item named Pawpsicle is a legal
    // candidate, and accepting returns it to the hand (CR 6.2).
    scenario.expect_in_play("nick", p1).expect_in_zone("pawp", Zone::Hand, p1).expect_in_zone(
        "other",
        Zone::Discard,
        p1,
    );

    // Declining leaves the discard untouched (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_discard("pawp", p1, "pawpsicle")
        .card_in_hand("nick", p1, "nick-wilde-wily-fox")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("nick"), ChoiceScript::decline()])
        .play_card("nick");
    scenario.expect_in_play("nick", p1).expect_in_zone("pawp", Zone::Discard, p1);
}

#[test]
fn namaari_nemesis_banishes_herself_as_the_cost_and_a_chosen_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("namaari", p1, "namaari-nemesis")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .activate_ability("namaari", "this_shouldnt_take_long");

    // THIS SHOULDN'T TAKE LONG: banishing Namaari herself pays the whole
    // cost — the engine models "{E}, Banish this character" as BanishSource,
    // which removes her from play either way (CR 8.9.1) — and the chosen
    // character is banished by the effect (CR 1.8.1).
    scenario
        .expect_in_zone("namaari", Zone::Discard, p1)
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::Banished).affected(&["victim"]),
        );
}

#[test]
fn dopey_always_playful_boosts_other_seven_dwarfs_until_his_controllers_next_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("dopey", p1, "dopey-always-playful")
        .arrange_object("dopey", ObjectArrangement::new().exerted())
        .card_in_play("happy", p1, "happy-good-natured")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);

    // ODD ONE OUT: banishing Dopey in the opponent's challenge boosts the
    // other Seven Dwarfs — Happy, not the non-dwarf ally (CR 6.2).
    scenario.script([ChoiceScript::bag_from_source("dopey")]).challenge("attacker", "dopey");
    scenario
        .expect_in_zone("dopey", Zone::Discard, p1)
        .expect_characteristic("happy", Characteristic::Strength, 5)
        .expect_characteristic("ally", Characteristic::Strength, 1);

    // "Until the start of your next turn": granted on the opponent's turn,
    // the boost survives the turn boundary and expires only when Dopey's
    // controller's turn begins (CR 3.2.1.3).
    scenario.end_turn(p2);
    scenario.expect_characteristic("happy", Characteristic::Strength, 3);
}

#[test]
fn beast_relentless_readies_on_opposing_damage_and_may_be_declined() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // SECOND WIND: the opposing victim's challenge damage lets Beast's
    // controller ready him (CR 6.2, CR 4.6.6).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("beast", p1, "beast-relentless")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("beast"), ChoiceScript::accept()])
        .challenge("beast", "victim");
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_object_state("beast", true, false, 2);

    // Declining leaves him exerted (CR 6.2 "may" clause).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("beast", p1, "beast-relentless")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("beast"), ChoiceScript::decline()])
        .challenge("beast", "victim");
    scenario.expect_object_state("beast", false, false, 2);
}

#[test]
fn grand_pabbie_gains_two_lore_when_you_remove_damage() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pabbie", p1, "grand-pabbie-oldest-and-wisest")
        .card_in_play("hurt", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .card_in_hand("song", p1, "hold-still")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"]), ChoiceScript::bag_from_source("pabbie")])
        .play_card("song");

    // ANCIENT INSIGHT: removing damage from one of your characters gains 2
    // lore, on top of the heal itself (CR 6.2, CR 5.2.4).
    scenario
        .expect_lore(p1, 2)
        .expect_object_state("hurt", true, false, 0)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageRemoved));
}

#[test]
fn enchantress_gets_plus_two_strength_only_while_her_challenge_is_in_progress() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // TRUE FORM: the boost applies while the challenge window is open, so
    // her reply damage reads 3 {S} during the damage step (CR 4.6.6,
    // CR 8.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("enchantress", p1, "enchantress-unexpected-judge")
        .arrange_object("enchantress", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .challenge("attacker", "enchantress");
    scenario.expect_object_state("attacker", false, false, 3);

    // Outside a challenge the static is off: her printed 1 {S} stands.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("enchantress", p1, "enchantress-unexpected-judge")
        .card_in_play("attacker", p2, "piglet-very-small-animal")
        .active_player(p1);
    scenario.expect_characteristic("enchantress", Characteristic::Strength, 1);
}

#[test]
fn fairy_godmother_mystic_armorer_grants_challenger_and_banish_return_for_the_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("godmother", p1, "fairy-godmother-mystic-armorer")
        .card_in_play("knight", p1, "tiana-diligent-waitress")
        .card_in_play("defender", p2, "cobra-bubbles-just-a-social-worker")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("godmother")])
        .quest("godmother");

    // FORGET THE COACH, HERE'S A SWORD: both grants land on her characters
    // (CR 6.2, CR 6.1.13).
    scenario
        .expect_lore(p1, 2)
        .expect_keyword("knight", KeywordKind::Challenger, true)
        .expect_keyword("godmother", KeywordKind::Challenger, true);

    // The granted banish trigger fires for the banished bearer: the
    // Challenger +3 boosts her challenge damage to 4, the reply banishes
    // her, and she returns to her hand instead of the discard (CR 6.2,
    // CR 1.8.1.4).
    scenario.script([ChoiceScript::bag_from_source("knight")]).challenge("knight", "defender");
    scenario
        .expect_object_state("defender", false, false, 4)
        .expect_in_zone("knight", Zone::Hand, p1)
        .expect_not_in_zone("knight", Zone::Discard, p1);

    // "this turn": both grants expire at the turn boundary (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("knight", KeywordKind::Challenger, false);
}

#[test]
fn fairy_godmother_mystic_armorer_grant_expires_before_the_opponents_challenge() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("godmother", p1, "fairy-godmother-mystic-armorer")
        .card_in_play("knight", p1, "tiana-diligent-waitress")
        .arrange_object("knight", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("godmother")])
        .quest("godmother")
        .end_turn(p1);

    // The grant's ThisTurn duration ends with the questing turn, so the
    // knight's granted banish return is gone when the opponent's challenge
    // banishes her: she rests in the discard (CR 3.4, CR 6.1.13).
    scenario.challenge("attacker", "knight");
    scenario.expect_in_zone("knight", Zone::Discard, p1).expect_not_in_zone(
        "knight",
        Zone::Hand,
        p1,
    );
}

#[test]
fn grand_duke_boosts_only_prince_princess_king_and_queen_characters() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("duke", p1, "grand-duke-advisor-to-the-king")
        .card_in_play("prince", p1, "beast-tragic-hero")
        .card_in_play("princess", p1, "tiana-diligent-waitress")
        .card_in_play("king", p1, "benja-guardian-of-the-dragon-gem")
        .card_in_play("queen", p1, "elsa-gloves-off")
        .card_in_play("commoner", p1, "piglet-very-small-animal")
        .card_in_play("opposing", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1);

    // YES, YOUR MAJESTY: one named static covers all four royal
    // classifications and nothing else (CR 8.2.2).
    scenario
        .expect_characteristic("prince", Characteristic::Strength, 4)
        .expect_characteristic("princess", Characteristic::Strength, 2)
        .expect_characteristic("king", Characteristic::Strength, 3)
        .expect_characteristic("queen", Characteristic::Strength, 4)
        .expect_characteristic("commoner", Characteristic::Strength, 2)
        .expect_characteristic("opposing", Characteristic::Strength, 5)
        .expect_characteristic("duke", Characteristic::Strength, 2);
}

#[test]
fn bibbidi_bobbidi_boo_returns_a_character_and_plays_a_same_cost_character_free() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("returned", p1, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "bibbidi-bobbidi-boo")
        .card_in_hand("cheap", p1, "piglet-very-small-animal")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .card_in_play("opposing", p2, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["returned"]), ChoiceScript::cards(&["cheap"])])
        .play_card("song");

    // The returned character pays for the play: the cost-3 character enters
    // play free under the returned cost-7 ceiling (CR 4.3.5.3, CR 1.5.5.3).
    scenario
        .expect_in_zone("song", Zone::Discard, p1)
        .expect_in_zone("returned", Zone::Hand, p1)
        .expect_in_play("cheap", p1);

    // The ceiling refuses a costlier candidate: choosing one is a loud play
    // restriction violation and nothing enters play (CR 1.5.5.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("returned", p1, "tiana-diligent-waitress")
        .card_in_hand("song", p1, "bibbidi-bobbidi-boo")
        .card_in_hand("pricey", p1, "piglet-very-small-animal")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1);
    let song = scenario.card("song");
    let returned = scenario.card("returned");
    let pricey = scenario.card("pricey");
    scenario.begin_behavior();
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: song,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("song play is legal");
    scenario.machine_mut().submit_cards(&[returned]).expect("return chosen");
    let error = scenario
        .machine_mut()
        .submit_cards(&[pricey])
        .expect_err("the costlier play must be refused");
    assert!(matches!(
        error,
        lorcana_core::turn::TurnError::Resolution(
            lorcana_core::resolution::ResolutionError::PlayRestrictionViolation { .. }
        )
    ));
    scenario.expect_in_zone("returned", Zone::Hand, p1).expect_in_zone("pricey", Zone::Hand, p1);
}

#[test]
fn gumbo_pot_exerts_itself_to_remove_one_damage_from_up_to_two_characters() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pot", p1, "gumbo-pot")
        .card_in_play("hurt1", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt1", ObjectArrangement::new().damage(3))
        .card_in_play("hurt2", p1, "tiana-diligent-waitress")
        .arrange_object("hurt2", ObjectArrangement::new().damage(2))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt1", "hurt2"])])
        .activate_ability("pot", "best_ive_ever_tasted");

    // THE BEST I'VE EVER TASTED: exerting the pot pays the whole cost, and
    // each of the two chosen characters loses exactly 1 damage (CR 8.9.1,
    // CR 8.9.2).
    scenario
        .expect_object_state("pot", false, false, 0)
        .expect_object_state("hurt1", true, false, 2)
        .expect_object_state("hurt2", true, false, 1);

    // "Up to 2" allows choosing none: the cost is still paid (CR 8.9.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pot", p1, "gumbo-pot")
        .card_in_play("hurt1", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt1", ObjectArrangement::new().damage(3))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&[])])
        .activate_ability("pot", "best_ive_ever_tasted");
    scenario
        .expect_object_state("pot", false, false, 0)
        .expect_object_state("hurt1", true, false, 3);
}

#[test]
fn hiram_flaversham_banishes_an_item_to_draw_two_on_play_and_on_quest() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("item1", p1, "pawpsicle")
        .card_in_play("item2", p1, "gumbo-pot")
        .card_in_hand("hiram", p1, "hiram-flaversham-toymaker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("hiram"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["item1"]),
        ])
        .play_card("hiram");

    // ARTIFICER on play: banishing one of your items draws 2 (CR 6.2).
    scenario
        .expect_in_play("hiram", p1)
        .expect_in_zone("item1", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 2);

    // The same ability triggers again when he quests; a new character must
    // cross the turn boundary before questing (CR 3.2.2.2).
    scenario
        .end_turn(p1)
        .end_turn(p2)
        .script([
            ChoiceScript::bag_from_source("hiram"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["item2"]),
        ])
        .quest("hiram");
    scenario
        .expect_in_zone("item2", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 5)
        .expect_object_state("hiram", false, false, 0);
}

#[test]
fn pete_bad_guy_stacks_action_strength_until_his_lore_threshold() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pete", p1, "pete-bad-guy")
        .card_in_hand("act1", p1, "improvise")
        .card_in_hand("act2", p1, "improvise")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["pete"]), ChoiceScript::bag_from_source("pete")])
        .play_card("act1")
        .script([ChoiceScript::cards(&["pete"]), ChoiceScript::bag_from_source("pete")])
        .play_card("act2");

    // TAKE THAT! twice plus the two boosts reach 9 {S}, so WHO'S NEXT?
    // applies +2 {L} on top of his printed 2 (CR 6.2, CR 8.2.2).
    scenario.expect_characteristic("pete", Characteristic::Strength, 9).expect_characteristic(
        "pete",
        Characteristic::Lore,
        4,
    );

    // "This turn": the boosts expire and the threshold static lifts with
    // them; the player's lore total is untouched (CR 3.4).
    scenario.end_turn(p1);
    scenario.expect_characteristic("pete", Characteristic::Strength, 3).expect_characteristic(
        "pete",
        Characteristic::Lore,
        2,
    );
}

#[test]
fn peter_pans_dagger_boosts_only_your_evasive_characters() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("dagger", p1, "peter-pans-dagger")
        .card_in_play("flyer", p1, "ray-easygoing-firefly")
        .card_in_play("grounded", p1, "tiana-diligent-waitress")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .active_player(p1);

    // Your Evasive characters get +1 {S}; the non-Evasive ally, the
    // opponent's board, and the item itself do not (CR 8.2.2).
    scenario
        .expect_characteristic("flyer", Characteristic::Strength, 4)
        .expect_characteristic("grounded", Characteristic::Strength, 1)
        .expect_characteristic("opposing", Characteristic::Strength, 2);

    // Without the item the boost is gone entirely.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("flyer", p1, "ray-easygoing-firefly").active_player(p1);
    scenario.expect_characteristic("flyer", Characteristic::Strength, 3);
}

#[test]
fn peter_pans_shadow_grants_evasive_to_your_other_rush_characters() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("shadow", p1, "peter-pans-shadow-not-sewn-on")
        .card_in_play("rusher", p1, "mulan-soldier-in-training")
        .card_in_play("grounded", p1, "tiana-diligent-waitress")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .active_player(p1);

    // TIPTOE: the other Rush character gains Evasive; the non-Rush ally and
    // the opponent's board gain nothing (CR 8.2.2, CR 8.1.2).
    scenario
        .expect_keyword("rusher", KeywordKind::Evasive, true)
        .expect_keyword("grounded", KeywordKind::Evasive, false)
        .expect_keyword("opposing", KeywordKind::Evasive, false)
        .expect_keyword("shadow", KeywordKind::Evasive, true);

    // The grant exists only while the shadow is in play (CR 8.1.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("rusher", p1, "mulan-soldier-in-training").active_player(p1);
    scenario.expect_keyword("rusher", KeywordKind::Evasive, false);
}

#[test]
fn pinocchio_on_the_run_returns_a_low_cost_card_to_its_owners_hand() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mine", p1, "gumbo-pot")
        .card_in_play("theirs", p2, "piglet-very-small-animal")
        .card_in_play("pricey", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("pinocchio", p1, "pinocchio-on-the-run")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("pinocchio"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["theirs"]),
        ])
        .play_card("pinocchio");

    // LISTEN TO YOUR CONSCIENCE: the cost-3 opposing character is a legal
    // candidate and returns to ITS player's hand; the cost-7 character is
    // outside the ceiling (CR 6.2, CR 7.2).
    scenario
        .expect_in_play("pinocchio", p1)
        .expect_in_zone("theirs", Zone::Hand, p2)
        .expect_in_play("pricey", p2)
        .expect_in_play("mine", p1);

    // Declining leaves every card in play (CR 6.2 "may" clause).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("theirs", p2, "piglet-very-small-animal")
        .card_in_hand("pinocchio", p1, "pinocchio-on-the-run")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("pinocchio"), ChoiceScript::decline()])
        .play_card("pinocchio");
    scenario.expect_in_play("theirs", p2);
}

#[test]
fn pinocchio_talkative_puppet_may_exert_a_chosen_opposing_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .card_in_hand("pinocchio", p1, "pinocchio-talkative-puppet")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("pinocchio"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .play_card("pinocchio");

    // TELLING LIES: accepting exerts the chosen opposing character on top
    // of the play itself (CR 6.2).
    scenario.expect_in_play("pinocchio", p1).expect_object_state("victim", false, false, 0);

    // Declining leaves the opposing character ready (CR 6.2 "may" clause).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .card_in_hand("pinocchio", p1, "pinocchio-talkative-puppet")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("pinocchio"), ChoiceScript::decline()])
        .play_card("pinocchio");
    scenario.expect_object_state("victim", true, false, 0);
}

#[test]
fn queen_of_hearts_quick_tempered_deals_one_damage_to_a_damaged_opposing_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hurt", p2, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_play("healthy", p2, "piglet-very-small-animal")
        .card_in_hand("queen", p1, "queen-of-hearts-quick-tempered")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("queen"), ChoiceScript::cards(&["hurt"])])
        .play_card("queen");

    // ROYAL RAGE: the damaged opposing character takes the extra damage;
    // the healthy one is not a candidate (CR 6.2, CR 8.9.2).
    scenario
        .expect_in_play("queen", p1)
        .expect_object_state("hurt", true, false, 2)
        .expect_object_state("healthy", true, false, 0)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageDealt));

    // With no damaged opposing character the selection has no candidate, so
    // nothing is dealt (CR 1.7.7).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("healthy", p2, "piglet-very-small-animal")
        .card_in_hand("queen", p1, "queen-of-hearts-quick-tempered")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("queen")])
        .play_card("queen");
    scenario.expect_in_play("queen", p1).expect_object_state("healthy", true, false, 0);
}

#[test]
fn rapunzel_gifted_artist_draws_when_removing_damage_from_her_characters() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("rapunzel", p1, "rapunzel-gifted-artist")
        .card_in_play("hurt", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .card_in_hand("song", p1, "hold-still")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::cards(&["hurt"]),
            ChoiceScript::bag_from_source("rapunzel"),
            ChoiceScript::accept(),
        ])
        .play_card("song");

    // LET YOUR POWER SHINE: accepting the option draws a card after the
    // heal (CR 6.2, CR 5.2.4).
    scenario
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_object_state("hurt", true, false, 0)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));

    // Declining leaves the hand empty (CR 6.2 "may" clause).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("rapunzel", p1, "rapunzel-gifted-artist")
        .card_in_play("hurt", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .card_in_hand("song", p1, "hold-still")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::cards(&["hurt"]),
            ChoiceScript::bag_from_source("rapunzel"),
            ChoiceScript::decline(),
        ])
        .play_card("song");
    scenario.expect_zone_count(Zone::Hand, p1, 0);
}

#[test]
fn merlin_crab_grants_challenger_on_play_and_on_leaving_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_play("ally2", p1, "piglet-very-small-animal")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("crab", p1, "merlin-crab")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("crab"), ChoiceScript::cards(&["ally"])])
        .play_card("crab");

    // READY OR NOT!, first occurrence: the play trigger boosts the chosen
    // character (CR 6.2, CR 8.9.1).
    scenario.expect_in_play("crab", p1).expect_keyword("ally", KeywordKind::Challenger, true);

    // Second occurrence: leaving play queues the same ability again and the
    // other character is boosted (CR 7.1, CR 1.8.2).
    scenario
        .end_turn(p1)
        .arrange_object("crab", ObjectArrangement::new().exerted())
        .script([ChoiceScript::FirstBag, ChoiceScript::cards(&["ally2"])])
        .challenge("attacker", "crab");
    scenario
        .expect_in_zone("crab", Zone::Discard, p1)
        .expect_keyword("ally2", KeywordKind::Challenger, true)
        .expect_keyword("ally", KeywordKind::Challenger, false);
}

#[test]
fn merlin_goat_gains_lore_on_play_and_on_leaving_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("goat", p1, "merlin-goat")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("goat")])
        .play_card("goat");
    scenario.expect_lore(p1, 1);

    scenario
        .end_turn(p1)
        .arrange_object("goat", ObjectArrangement::new().exerted())
        .script([ChoiceScript::FirstBag])
        .challenge("attacker", "goat");
    scenario.expect_in_zone("goat", Zone::Discard, p1).expect_lore(p1, 2);
}

#[test]
fn merlin_rabbit_may_draw_on_play_and_on_leaving_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("rabbit", p1, "merlin-rabbit")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("rabbit"), ChoiceScript::accept()])
        .play_card("rabbit");
    // Accepting on play: the hand is back to one card after the play spent
    // it and the draw replaced it (CR 6.2, CR 5.2.4).
    scenario.expect_zone_count(Zone::Hand, p1, 1);

    // Declining on the leave-play occurrence draws nothing (CR 6.2 "may").
    scenario
        .end_turn(p1)
        .arrange_object("rabbit", ObjectArrangement::new().exerted())
        .script([ChoiceScript::FirstBag, ChoiceScript::decline()])
        .challenge("attacker", "rabbit");
    scenario.expect_in_zone("rabbit", Zone::Discard, p1).expect_zone_count(Zone::Hand, p1, 1);
}

#[test]
fn merlin_squirrel_looks_at_the_top_card_on_play_and_on_leaving_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_deck("lowcard", p1, "charge")
        .card_in_deck("topcard", p1, "hold-still")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("squirrel", p1, "merlin-squirrel")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1);
    let kept = [scenario.card("lowcard"), scenario.card("topcard")];
    support::strip_deck_except(&mut scenario, p1, &kept);

    // First occurrence: keep the looked-at card on top (CR 6.2, CR 7.1).
    scenario
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("squirrel"), ChoiceScript::Mode(0)])
        .play_card("squirrel");
    scenario.expect_zone_count(Zone::Deck, p1, 2).expect_in_play("squirrel", p1);

    // Second occurrence: the chosen mode moves the looked-at card to the
    // bottom this time (CR 7.1).
    scenario
        .end_turn(p1)
        .arrange_object("squirrel", ObjectArrangement::new().exerted())
        .script([ChoiceScript::FirstBag, ChoiceScript::Mode(1)])
        .challenge("attacker", "squirrel");
    scenario.expect_in_zone("squirrel", Zone::Discard, p1).expect_zone_count(Zone::Deck, p1, 2);
}

#[test]
fn merlin_shapeshifter_gets_plus_one_lore_when_another_character_returns_to_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("shifter", p1, "merlin-shapeshifter")
        .card_in_play("arthur", p1, "arthur-wizards-apprentice")
        .card_in_play("other", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("arthur"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["other"]),
            ChoiceScript::bag_from_source("shifter"),
        ])
        .quest("arthur");

    // BATTLE OF WITS: the returned character's departure boosts the
    // Shapeshifter's lore for the turn (CR 6.2, CR 7.1).
    scenario.expect_in_zone("other", Zone::Hand, p1).expect_characteristic(
        "shifter",
        Characteristic::Lore,
        2,
    );

    // The Shapeshifter's own return is not "one of your other characters":
    // no trigger queues (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("shifter", p1, "merlin-shapeshifter")
        .card_in_play("arthur", p1, "arthur-wizards-apprentice")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("arthur"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["shifter"]),
        ])
        .quest("arthur");
    scenario.expect_in_zone("shifter", Zone::Hand, p1);
}

#[test]
fn madam_mim_rival_of_merlin_plays_a_free_rush_character_and_banishes_it_at_end_of_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mim", p1, "madam-mim-rival-of-merlin")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_hand("ally", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["ally"])])
        .activate_ability("mim", "gruesome_and_grim");

    // GRUESOME AND GRIM: the played character is in play with Rush and may
    // challenge the turn it is played despite drying (CR 6.1.11, CR 4.6.4).
    scenario
        .expect_in_play("ally", p1)
        .expect_keyword("ally", KeywordKind::Rush, true)
        .expect_object_state("mim", false, false, 0);
    scenario.challenge("ally", "defender");
    scenario.expect_in_play("ally", p1).expect_object_state("defender", false, false, 1);

    // The floating end-of-turn trigger banishes exactly the bound character,
    // not Mim herself (CR 3.4.1.1).
    scenario.script([ChoiceScript::FirstBag]).end_turn(p1);
    scenario.expect_in_zone("ally", Zone::Discard, p1).expect_in_play("mim", p1);

    // Without activating the ability nothing is played or banished.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mim", p1, "madam-mim-rival-of-merlin")
        .card_in_hand("ally", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario.expect_in_zone("ally", Zone::Hand, p1).expect_in_play("mim", p1);
}

#[test]
fn gruesome_and_grim_plays_a_free_rush_character_and_banishes_it_at_end_of_turn() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("ally", p1, "tiana-diligent-waitress")
        .card_in_hand("song", p1, "gruesome-and-grim")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["ally"])])
        .play_card("song");

    // The song played the hand character free with Rush and resolved to the
    // discard (CR 4.3.3.2, CR 6.1.11).
    scenario.expect_in_zone("song", Zone::Discard, p1).expect_in_play("ally", p1).expect_keyword(
        "ally",
        KeywordKind::Rush,
        true,
    );

    // The end-of-turn trigger banishes the played character.
    scenario.script([ChoiceScript::FirstBag]).end_turn(p1);
    scenario.expect_in_zone("ally", Zone::Discard, p1);
}

#[test]
fn mufasa_betrayed_leader_plays_a_revealed_character_free_and_exerted_or_returns_it() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    // Deck top is a character: banished Mufasa reveals and plays it for free,
    // entering play exerted (CR 6.2, CR 4.3.5).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mufasa", p1, "mufasa-betrayed-leader")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_deck("top", p1, "tiana-diligent-waitress")
        .active_player(p1);
    let kept = [scenario.card("top")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .arrange_object("mufasa", ObjectArrangement::new().exerted())
        .begin_behavior()
        .end_turn(p1)
        .script([
            ChoiceScript::bag_from_source("mufasa"),
            ChoiceScript::accept(),
            ChoiceScript::accept(),
        ])
        .challenge("attacker", "mufasa");
    scenario
        .expect_in_zone("mufasa", Zone::Discard, p1)
        .expect_in_play("top", p1)
        .expect_object_state("top", false, true, 0)
        .expect_zone_count(Zone::Deck, p1, 0);

    // A non-character reveal is put back on the top of the deck.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mufasa", p1, "mufasa-betrayed-leader")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_deck("top", p1, "charge")
        .active_player(p1);
    let kept = [scenario.card("top")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .arrange_object("mufasa", ObjectArrangement::new().exerted())
        .begin_behavior()
        .end_turn(p1)
        .script([ChoiceScript::bag_from_source("mufasa"), ChoiceScript::accept()])
        .challenge("attacker", "mufasa");
    scenario.expect_in_zone("top", Zone::Deck, p1).expect_zone_count(Zone::Deck, p1, 1);

    // Declining the reveal leaves the deck untouched.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mufasa", p1, "mufasa-betrayed-leader")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_deck("top", p1, "charge")
        .active_player(p1);
    let kept = [scenario.card("top")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .arrange_object("mufasa", ObjectArrangement::new().exerted())
        .begin_behavior()
        .end_turn(p1)
        .script([ChoiceScript::bag_from_source("mufasa"), ChoiceScript::decline()])
        .challenge("attacker", "mufasa");
    scenario.expect_in_zone("top", Zone::Deck, p1).expect_zone_count(Zone::Deck, p1, 1);
}

#[test]
fn mulan_reflecting_plays_a_revealed_song_free_on_quest_or_returns_it() {
    let p1 = PlayerId::new(1);
    // Questing Mulan reveals a song and plays it for free; its effect
    // resolves as nested action work (CR 4.3.5, CR 4.3.3.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mulan", p1, "mulan-reflecting")
        .card_in_play("hurt", p1, "tiana-diligent-waitress")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_deck("filler", p1, "improvise")
        .card_in_deck("top", p1, "go-the-distance")
        .active_player(p1);
    let kept = [scenario.card("filler"), scenario.card("top")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("mulan"),
            ChoiceScript::accept(),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["hurt"]),
        ])
        .quest("mulan");
    scenario
        .expect_in_zone("top", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_object_state("hurt", true, false, 1);

    // A revealed non-song is put back on the top of the deck.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mulan", p1, "mulan-reflecting")
        .card_in_deck("top", p1, "charge")
        .active_player(p1);
    let kept = [scenario.card("top")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("mulan"), ChoiceScript::accept()])
        .quest("mulan");
    scenario.expect_in_zone("top", Zone::Deck, p1).expect_zone_count(Zone::Deck, p1, 1);
}

#[test]
fn cogsworth_talking_clock_grants_exert_gain_lore_to_reckless_bearers_only() {
    use lorcana_core::expression::ability::AbilityId;
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("cogsworth", p1, "cogsworth-talking-clock")
        .card_in_play("bearer", p1, "felicia-always-hungry")
        .card_in_play("plain", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .activate_ability("bearer", "exert_gain_1_lore");

    // WAIT A MINUTE: the Reckless bearer activates the granted ability,
    // exerting itself for the lore (CR 6.1.13, CR 6.2).
    scenario.expect_lore(p1, 1).expect_object_state("bearer", false, false, 0);

    // A character without Reckless is not covered by the grant (CR 6.1.13).
    scenario.expect_command_rejected(TurnCommand::ActivateAbility {
        object: scenario.object("plain"),
        ability: AbilityId::new("exert_gain_1_lore").expect("ability id"),
    });
}

#[test]
fn beast_selfless_protector_redirects_effect_and_challenge_damage_to_itself() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    // Effect damage: the storm's 2 damage aimed at another character lands
    // on Beast instead (CR 6.5, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("beast", p1, "beast-selfless-protector")
        .card_in_play("other", p1, "tiana-diligent-waitress")
        .card_in_hand("storm", p1, "let-the-storm-rage-on")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["other"])])
        .play_card("storm");
    scenario
        .expect_object_state("beast", true, false, 2)
        .expect_object_state("other", true, false, 0);

    // Challenge damage from an opponent's attacker is rewritten the same
    // way: the victim takes nothing and Beast takes the counters (CR 6.5,
    // CR 4.6.6).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("beast", p1, "beast-selfless-protector")
        .card_in_play("victim", p1, "piglet-very-small-animal")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .challenge("attacker", "victim");
    scenario
        .expect_in_play("victim", p1)
        .expect_object_state("victim", false, false, 0)
        .expect_object_state("beast", true, false, 5);
}

#[test]
fn queen_of_hearts_sensing_weakness_may_draw_when_your_character_challenges() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "queen-of-hearts-sensing-weakness")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("queen"), ChoiceScript::accept()])
        .challenge("ally", "defender");

    // LET THE GAME BEGIN: accepting draws a card (CR 6.2, CR 4.6.1).
    scenario.expect_zone_count(Zone::Hand, p1, 1);

    // Declining draws nothing.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "queen-of-hearts-sensing-weakness")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("queen"), ChoiceScript::decline()])
        .challenge("ally", "defender");
    scenario.expect_zone_count(Zone::Hand, p1, 0);

    // An opponent's character challenging never queues the trigger (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "queen-of-hearts-sensing-weakness")
        .card_in_play("victim", p1, "tiana-diligent-waitress")
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .challenge("attacker", "victim");
    scenario.expect_zone_count(Zone::Hand, p1, 0);
}

#[test]
fn dinner_bell_draws_for_damage_and_banishes_the_chosen_character() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("bell", p1, "dinner-bell")
        .card_in_play("hurt", p1, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .activate_ability("bell", "you_know_what_happens");

    // YOU KNOW WHAT HAPPENS: two damage means two drawn cards, then the
    // chosen character is banished (CR 6.2, CR 5.2.4, CR 1.8.1).
    scenario
        .expect_zone_count(Zone::Hand, p1, 2)
        .expect_in_zone("hurt", Zone::Discard, p1)
        .expect_object_state("bell", false, false, 0);

    // Zero damage draws nothing and still banishes (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("bell", p1, "dinner-bell")
        .card_in_play("healthy", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["healthy"])])
        .activate_ability("bell", "you_know_what_happens");
    scenario.expect_zone_count(Zone::Hand, p1, 0).expect_in_zone("healthy", Zone::Discard, p1);
}

#[test]
fn donald_duck_not_again_gets_plus_one_lore_per_damage_on_him() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("donald", p1, "donald-duck-not-again")
        .arrange_object("donald", ObjectArrangement::new().damage(2))
        .active_player(p1)
        .begin_behavior();

    // PHOOEY!: two damage markers read as +2 {L} (CR 8.2.2).
    scenario.expect_characteristic("donald", Characteristic::Lore, 3);

    // Without damage the printed lore stands.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("donald", p1, "donald-duck-not-again").active_player(p1).begin_behavior();
    scenario.expect_characteristic("donald", Characteristic::Lore, 1);
}

#[test]
fn noi_orphaned_thief_gains_resist_and_ward_only_with_an_item_in_play() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("noi", p1, "noi-orphaned-thief")
        .card_in_play("item", p1, "gumbo-pot")
        .active_player(p1)
        .begin_behavior();

    // HIDE AND SEEK: with an item in play both keywords apply from the one
    // static ability (CR 8.2.2, CR 8.1.2, CR 8.8.2).
    scenario.expect_keyword("noi", KeywordKind::Resist, true).expect_keyword(
        "noi",
        KeywordKind::Ward,
        true,
    );

    // Without an item neither keyword applies.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("noi", p1, "noi-orphaned-thief").active_player(p1).begin_behavior();
    scenario.expect_keyword("noi", KeywordKind::Resist, false).expect_keyword(
        "noi",
        KeywordKind::Ward,
        false,
    );
}

#[test]
fn donald_duck_perfect_gentleman_lets_each_player_choose_their_own_draw() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("donald", p1, "donald-duck-perfect-gentleman")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .script([
            ChoiceScript::bag_from_source("donald"),
            ChoiceScript::accept(),
            ChoiceScript::decline(),
        ])
        .end_turn(p2);

    // ALLOW ME: on p1's turn p1 accepts the draw and p2 declines theirs; the
    // turn draw already happened for each player (CR 3.2.1, CR 6.2).
    scenario.expect_zone_count(Zone::Hand, p1, 2).expect_zone_count(Zone::Hand, p2, 1);

    // The answers are independent: p1 declines, p2 accepts.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("donald", p1, "donald-duck-perfect-gentleman")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .script([
            ChoiceScript::bag_from_source("donald"),
            ChoiceScript::decline(),
            ChoiceScript::accept(),
        ])
        .end_turn(p2);
    scenario.expect_zone_count(Zone::Hand, p1, 1).expect_zone_count(Zone::Hand, p2, 2);
}

#[test]
fn minnie_mouse_wide_eyed_diver_counts_only_action_plays_for_the_second_action() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("minnie", p1, "minnie-mouse-wide-eyed-diver")
        .card_in_hand("ally", p1, "tiana-diligent-waitress")
        .card_in_hand("first", p1, "hold-still")
        .card_in_hand("second", p1, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .play_card("ally")
        .script([ChoiceScript::cards(&["minnie"])])
        .play_card("first");

    // The character play and the first action never satisfy the count of
    // two (CR 6.2, CR 4.3.2.2).
    scenario.expect_characteristic("minnie", Characteristic::Lore, 1);

    // The second action play queues the boost (CR 6.2).
    scenario
        .script([ChoiceScript::cards(&["minnie"]), ChoiceScript::bag_from_source("minnie")])
        .play_card("second");
    scenario.expect_characteristic("minnie", Characteristic::Lore, 3);

    // Two character plays never queue the trigger (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("minnie", p1, "minnie-mouse-wide-eyed-diver")
        .card_in_hand("ally", p1, "tiana-diligent-waitress")
        .card_in_hand("ally2", p1, "piglet-very-small-animal")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .play_card("ally")
        .play_card("ally2");
    scenario.expect_characteristic("minnie", Characteristic::Lore, 1);
}

#[test]
fn judy_hopps_optimistic_officer_banishes_a_chosen_item_and_its_owner_draws() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("item", p2, "gumbo-pot")
        .card_in_hand("judy", p1, "judy-hopps-optimistic-officer")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("judy"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["item"]),
        ])
        .play_card("judy");

    // DON'T CALL ME CUTE: banishing the opponent's item draws for the item's
    // player, not Judy's (CR 6.2, CR 7.1).
    scenario
        .expect_in_zone("item", Zone::Discard, p2)
        .expect_zone_count(Zone::Hand, p2, 1)
        .expect_zone_count(Zone::Hand, p1, 0);

    // Declining leaves the item alone and nobody draws (CR 6.2 "may").
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("item", p2, "gumbo-pot")
        .card_in_hand("judy", p1, "judy-hopps-optimistic-officer")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("judy"), ChoiceScript::decline()])
        .play_card("judy");
    scenario.expect_in_play("item", p2).expect_zone_count(Zone::Hand, p2, 0).expect_zone_count(
        Zone::Hand,
        p1,
        0,
    );
}

#[test]
fn cinderella_stouthearted_challenges_ready_characters_after_a_song_until_turn_end() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("cinderella", p1, "cinderella-stouthearted")
        .card_in_play("hurt", p1, "tiana-diligent-waitress")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .card_in_play("defender2", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "go-the-distance")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"]), ChoiceScript::bag_from_source("cinderella")])
        .play_card("song");

    // THE SINGING SWORD: under the grant Cinderella may challenge the ready
    // defender (CR 4.6.4.2, CR 6.2).
    scenario.challenge("cinderella", "defender");
    scenario.expect_in_zone("defender", Zone::Discard, p2);

    // The grant lasts this turn only: next turn the ready defender is
    // illegal again (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("cinderella"),
        defender: scenario.object("defender2"),
    });
}

#[test]
fn im_stuck_exerted_target_cannot_ready_at_its_controllers_next_ready_step() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tiana", p1, "tiana-diligent-waitress")
        .card_in_play("piglet", p1, "piglet-very-small-animal")
        .arrange_object("tiana", ObjectArrangement::new().exerted())
        .arrange_object("piglet", ObjectArrangement::new().exerted())
        .card_in_hand("stuck", p1, "im-stuck")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["tiana"])])
        .play_card("stuck");

    // I'M STUCK!: the targeted exerted character cannot ready at the start
    // of its controller's next turn (CR 3.2.1.1, CR 6.2), while the other
    // exerted character readies normally.
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_object_state("tiana", false, false, 0);
    scenario.expect_object_state("piglet", true, false, 0);
}

#[test]
fn james_role_model_enters_the_inkwell_exerted_when_banished() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Accepting puts the banished card into its owner's inkwell facedown
    // and exerted (CR 6.2, CR 7.5.6).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("james", p1, "james-role-model")
        .arrange_object("james", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario.script([ChoiceScript::bag_from_source("james"), ChoiceScript::accept()]);
    scenario.challenge("attacker", "james");
    {
        let card = scenario.card("james");
        let state = scenario.machine().state();
        let location =
            state.instances.get(&card).and_then(|instance| instance.location).expect("moved");
        assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1));
        assert!(state.resources.exerted_ink.contains(&card), "the returned ink entered exerted");
    }

    // Declining leaves the banished card in the discard.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("james", p1, "james-role-model")
        .arrange_object("james", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario.script([ChoiceScript::bag_from_source("james"), ChoiceScript::decline()]);
    scenario.challenge("attacker", "james");
    scenario.expect_in_zone("james", Zone::Discard, p1);
}

#[test]
fn king_louie_jungle_vip_removes_up_to_two_damage_when_another_character_is_banished() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Accepting removes up to 2 damage from King Louie (CR 6.2, CR 8.9.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("louie", p1, "king-louie-jungle-vip")
        .arrange_object("louie", ObjectArrangement::new().damage(3))
        .card_in_play("victim", p1, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario.script([ChoiceScript::bag_from_source("louie"), ChoiceScript::accept()]);
    scenario.challenge("attacker", "victim");
    scenario.expect_object_state("louie", true, false, 1);

    // Declining leaves his damage untouched.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("louie", p1, "king-louie-jungle-vip")
        .arrange_object("louie", ObjectArrangement::new().damage(3))
        .card_in_play("victim", p1, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario.script([ChoiceScript::bag_from_source("louie"), ChoiceScript::decline()]);
    scenario.challenge("attacker", "victim");
    scenario.expect_object_state("louie", true, false, 3);
}

#[test]
fn lady_tremaine_imperious_queen_makes_each_opponent_banish_one_of_their_characters() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("tremaine", p1, "lady-tremaine-imperious-queen")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .card_in_play("keeper", p2, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("tremaine"), ChoiceScript::cards(&["victim"])])
        .play_card("tremaine");

    // POWER TO RULE AT LAST: the opponent chooses which of their own
    // characters is banished; only that one leaves play (CR 6.1, CR 6.2).
    scenario.expect_in_zone("victim", Zone::Discard, p2).expect_in_play("keeper", p2);

    // With no opposing characters in play the selection has no candidates
    // and nothing is banished (CR 1.7.7).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("tremaine", p1, "lady-tremaine-imperious-queen")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("tremaine")])
        .play_card("tremaine");
    scenario.expect_in_play("tremaine", p1);
}

#[test]
fn lucifer_cunning_cat_lets_each_opponent_discard_two_cards_or_one_action() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("lucifer", p1, "lucifer-cunning-cat")
        .card_in_hand("char1", p2, "piglet-very-small-animal")
        .card_in_hand("char2", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("action", p2, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("lucifer"),
            ChoiceScript::Mode(0),
            ChoiceScript::cards(&["char1", "char2"]),
        ])
        .play_card("lucifer");

    // MOUSE CATCHER: the two-card mode discards exactly two (CR 6.1, CR 6.2).
    scenario
        .expect_in_zone("char1", Zone::Discard, p2)
        .expect_in_zone("char2", Zone::Discard, p2)
        .expect_in_zone("action", Zone::Hand, p2);

    // The action mode discards exactly one action card.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("lucifer", p1, "lucifer-cunning-cat")
        .card_in_hand("char1", p2, "piglet-very-small-animal")
        .card_in_hand("char2", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("action", p2, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("lucifer"),
            ChoiceScript::Mode(1),
            ChoiceScript::cards(&["action"]),
        ])
        .play_card("lucifer");
    scenario
        .expect_in_zone("action", Zone::Discard, p2)
        .expect_in_zone("char1", Zone::Hand, p2)
        .expect_in_zone("char2", Zone::Hand, p2);
}

#[test]
fn madam_mim_snake_banishes_herself_or_returns_another_of_yours_to_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("mim", p1, "madam-mim-snake")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("mim"), ChoiceScript::Mode(0)])
        .play_card("mim");

    // JUST YOU WAIT: the banish mode banishes Mim herself (CR 6.1).
    scenario.expect_in_zone("mim", Zone::Discard, p1).expect_in_play("ally", p1);

    // The return mode keeps Mim in play and bounces another of hers.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("mim", p1, "madam-mim-snake")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("mim"),
            ChoiceScript::Mode(1),
            ChoiceScript::cards(&["ally"]),
        ])
        .play_card("mim");
    scenario.expect_in_play("mim", p1).expect_in_zone("ally", Zone::Hand, p1);
}

#[test]
fn madam_mim_fox_banishes_herself_or_returns_another_of_yours_to_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("mim", p1, "madam-mim-fox")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("mim"), ChoiceScript::Mode(0)])
        .play_card("mim");

    // CHASING THE RABBIT: the banish mode banishes Mim herself (CR 6.1).
    scenario.expect_in_zone("mim", Zone::Discard, p1).expect_in_play("ally", p1);

    // The return mode keeps Mim in play and bounces another of hers.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("mim", p1, "madam-mim-fox")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("mim"),
            ChoiceScript::Mode(1),
            ChoiceScript::cards(&["ally"]),
        ])
        .play_card("mim");
    scenario.expect_in_play("mim", p1).expect_in_zone("ally", Zone::Hand, p1);
}

#[test]
fn madam_mim_purple_dragon_banishes_herself_or_returns_two_others_to_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("mim", p1, "madam-mim-purple-dragon")
        .card_in_play("ally1", p1, "tiana-diligent-waitress")
        .card_in_play("ally2", p1, "piglet-very-small-animal")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 7)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("mim"),
            ChoiceScript::Mode(1),
            ChoiceScript::cards(&["ally1", "ally2"]),
        ])
        .play_card("mim");

    // I WIN, I WIN!: the return mode bounces exactly two other characters
    // and keeps Mim in play (CR 6.1).
    scenario.expect_in_play("mim", p1).expect_in_zone("ally1", Zone::Hand, p1).expect_in_zone(
        "ally2",
        Zone::Hand,
        p1,
    );

    // The banish mode banishes Mim herself.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("mim", p1, "madam-mim-purple-dragon")
        .card_in_play("ally1", p1, "tiana-diligent-waitress")
        .card_in_play("ally2", p1, "piglet-very-small-animal")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 7)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("mim"), ChoiceScript::Mode(0)])
        .play_card("mim");
    scenario.expect_in_zone("mim", Zone::Discard, p1).expect_in_play("ally1", p1);
}

#[test]
fn mickey_mouse_friendly_face_reduces_the_next_character_play_by_three() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mickey", p1, "mickey-mouse-friendly-face")
        .card_in_hand("daisy", p1, "daisy-duck-secret-agent")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("mickey")])
        .quest("mickey")
        .play_card("daisy");

    // GLAD YOU'RE HERE!: the 4-cost character costs 4 - 3 = 1 ink after
    // Mickey quests (CR 4.3.6, CR 6.2).
    assert_eq!(
        scenario.machine().state().resources.exerted_ink.len(),
        1,
        "only 1 {{I}} was paid for the reduced play"
    );

    // Without the quest the full printed cost is paid.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mickey", p1, "mickey-mouse-friendly-face")
        .card_in_hand("daisy", p1, "daisy-duck-secret-agent")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .play_card("daisy");
    assert_eq!(
        scenario.machine().state().resources.exerted_ink.len(),
        4,
        "an unreduced play pays the printed cost"
    );
}

#[test]
fn mother_gothel_withered_and_wicked_enters_play_with_three_damage() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("gothel", p1, "mother-gothel-withered-and-wicked")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("gothel")])
        .play_card("gothel");

    // WHAT HAVE YOU DONE?!: she enters play with 3 damage already on her
    // (CR 6.2); she is otherwise a fresh ready character drying this turn.
    scenario.expect_object_state("gothel", true, true, 3);
}

#[test]
fn mrs_judson_housekeeper_inks_the_top_card_when_a_floodborn_character_is_played() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("judson", p1, "mrs-judson-housekeeper")
        .card_in_hand("floodborn", p1, "mulan-reflecting")
        .card_in_deck("deck1", p1, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1);
    let kept = [scenario.card("deck1")];
    support::strip_deck_except(&mut scenario, p1, &kept);

    // TIDY UP: accepting puts the top card of the deck into the inkwell
    // facedown and exerted (CR 6.2, CR 7.5.6).
    scenario
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("judson"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["deck1"]),
        ])
        .play_card("floodborn");
    {
        let card = scenario.card("deck1");
        let state = scenario.machine().state();
        let location =
            state.instances.get(&card).and_then(|instance| instance.location).expect("moved");
        assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1));
        assert!(state.resources.exerted_ink.contains(&card), "the inked card entered exerted");
    }

    // Declining leaves the deck untouched.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("judson", p1, "mrs-judson-housekeeper")
        .card_in_hand("floodborn", p1, "mulan-reflecting")
        .card_in_deck("deck1", p1, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1);
    let kept = [scenario.card("deck1")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("judson"), ChoiceScript::decline()])
        .play_card("floodborn");
    scenario.expect_in_zone("deck1", Zone::Deck, p1);
}

#[test]
fn namaari_morning_mist_challenges_ready_characters_while_she_stays_in_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tiana", p1, "tiana-diligent-waitress")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .card_in_hand("namaari", p1, "namaari-morning-mist")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior();

    // Without the ability a ready character is not a legal defender
    // (CR 4.6.4.2).
    scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("tiana"),
        defender: scenario.object("defender"),
    });

    // BLADES: after Namaari is played she may challenge the ready defender
    // (CR 4.6.4.2, CR 6.2).
    scenario.script([ChoiceScript::bag_from_source("namaari")]).play_card("namaari");
    scenario.end_turn(p1).end_turn(p2);
    scenario.challenge("namaari", "defender");

    // The grant belongs to Namaari alone; the other character still
    // cannot challenge a ready defender.
    scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("tiana"),
        defender: scenario.object("defender"),
    });
}

#[test]
fn nana_darling_family_pet_removes_all_damage_from_a_chosen_character_on_a_floodborn_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("nana", p1, "nana-darling-family-pet")
        .card_in_play("hurt", p2, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .card_in_hand("floodborn", p1, "mulan-reflecting")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("nana"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["hurt"]),
        ])
        .play_card("floodborn");

    // NURSEMAID: all three damage is removed from the chosen character
    // (CR 6.2, CR 8.9.2).
    scenario.expect_object_state("hurt", true, false, 0);

    // Declining leaves the damage in place.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("nana", p1, "nana-darling-family-pet")
        .card_in_play("hurt", p2, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .card_in_hand("floodborn", p1, "mulan-reflecting")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("nana"), ChoiceScript::decline()])
        .play_card("floodborn");
    scenario.expect_object_state("hurt", true, false, 3);
}

#[test]
fn pick_a_fight_lets_the_chosen_character_challenge_ready_characters_this_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tiana", p1, "tiana-diligent-waitress")
        .card_in_play("other", p1, "happy-good-natured")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .card_in_hand("fight", p1, "pick-a-fight")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior();

    // Before the action a ready character is not a legal defender
    // (CR 4.6.4.2).
    scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("tiana"),
        defender: scenario.object("defender"),
    });

    // PICK A FIGHT: the chosen character may challenge the ready defender
    // for the rest of the turn (CR 4.6.4.2, CR 6.2).
    scenario
        .script([ChoiceScript::cards(&["tiana"])])
        .play_card("fight")
        .challenge("tiana", "defender");

    // The grant belongs to the chosen character alone.
    scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("other"),
        defender: scenario.object("defender"),
    });
}

#[test]
fn launch_banishes_a_chosen_item_of_yours_to_deal_five_damage() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("mallet", p1, "croquet-mallet")
        .card_in_play("victim", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("launch", p1, "launch")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["mallet"]), ChoiceScript::cards(&["victim"])])
        .play_card("launch");

    // LAUNCH: the chosen item is banished and the chosen character takes
    // 5 damage (CR 6.2, CR 8.9.1).
    scenario
        .expect_in_zone("mallet", Zone::Discard, p1)
        .expect_object_state("victim", true, false, 5);

    // With no item of yours in play the banish cost is unpayable and the
    // damage never happens (CR 6.2 PayThen).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("victim", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("launch", p1, "launch")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .play_card("launch");
    scenario.expect_object_state("victim", true, false, 0);
}

#[test]
fn prince_john_greediest_of_all_draws_one_card_per_discarded_card() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("princejohn", p1, "prince-john-greediest-of-all")
        .card_in_hand("lucifer", p1, "lucifer-cunning-cat")
        .card_in_hand("char1", p2, "piglet-very-small-animal")
        .card_in_hand("char2", p2, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("lucifer"),
            ChoiceScript::Mode(0),
            ChoiceScript::cards(&["char1", "char2"]),
            ChoiceScript::FirstBag,
            ChoiceScript::accept(),
            ChoiceScript::FirstBag,
            ChoiceScript::decline(),
        ])
        .play_card("lucifer");

    // I SENTENCE YOU: each discarded card records its own event, so the two
    // discards offer two independent single draws; accepting one draws
    // exactly one (CR 6.2).
    scenario
        .expect_in_zone("char1", Zone::Discard, p2)
        .expect_in_zone("char2", Zone::Discard, p2)
        .expect_zone_count(Zone::Hand, p1, 1);

    // Declining both leaves Prince John's hand untouched.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("princejohn", p1, "prince-john-greediest-of-all")
        .card_in_hand("lucifer", p1, "lucifer-cunning-cat")
        .card_in_hand("char1", p2, "piglet-very-small-animal")
        .card_in_hand("char2", p2, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("lucifer"),
            ChoiceScript::Mode(0),
            ChoiceScript::cards(&["char1", "char2"]),
            ChoiceScript::FirstBag,
            ChoiceScript::decline(),
            ChoiceScript::FirstBag,
            ChoiceScript::decline(),
        ])
        .play_card("lucifer");
    scenario.expect_zone_count(Zone::Hand, p1, 0);
}

#[test]
fn lady_tremaine_overbearing_matriarch_only_richer_opponents_lose_lore() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // An opponent with more lore loses exactly 1 (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("tremaine", p1, "lady-tremaine-overbearing-matriarch")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .lore(p1, 3)
        .lore(p2, 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("tremaine")])
        .play_card("tremaine");
    scenario.expect_lore(p1, 3).expect_lore(p2, 3);

    // An opponent at or below your lore total loses nothing.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("tremaine", p1, "lady-tremaine-overbearing-matriarch")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .lore(p1, 3)
        .lore(p2, 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("tremaine")])
        .play_card("tremaine");
    scenario.expect_lore(p1, 3).expect_lore(p2, 3);
}

#[test]
fn maurices_workshop_ignores_its_own_play_and_gates_the_draw_behind_the_pay() {
    let p1 = PlayerId::new(1);

    // Playing the workshop itself never queues its trigger: no choice is
    // scripted, so a queued trigger would fail the pump (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("workshop", p1, "maurices-workshop")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .play_card("workshop");
    scenario.expect_zone_count(Zone::Hand, p1, 0);

    // Another item's play queues the trigger; declining draws nothing.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("workshop", p1, "maurices-workshop")
        .card_in_hand("item", p1, "gumbo-pot")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("workshop"), ChoiceScript::decline()])
        .play_card("item");
    scenario.expect_zone_count(Zone::Hand, p1, 0);

    // Accepting pays 1 {I} and draws exactly one card.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("workshop", p1, "maurices-workshop")
        .card_in_hand("item", p1, "gumbo-pot")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("workshop"), ChoiceScript::accept()])
        .play_card("item");
    scenario.expect_zone_count(Zone::Hand, p1, 1);
}

#[test]
fn last_stand_banishes_only_a_character_challenged_this_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // The challenged defender is the only candidate; the unchallenged
    // keeper is not offered (CR 4.6.4, CR 6.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("attacker", p1, "tiana-diligent-waitress")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_play("keeper", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("stand", p1, "last-stand")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .challenge("attacker", "defender")
        .script([ChoiceScript::cards(&["defender"])])
        .play_card("stand");
    scenario.expect_in_zone("defender", Zone::Discard, p2).expect_in_play("keeper", p2);

    // The participation record clears at the turn boundary, so the next
    // turn the same defender is no longer a candidate (CR 4.6.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("attacker", p1, "tiana-diligent-waitress")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_hand("stand", p1, "last-stand")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .challenge("attacker", "defender")
        .end_turn(p1)
        .end_turn(p2)
        .play_card("stand");
    scenario.expect_in_play("defender", p2);
}

#[test]
fn queen_of_hearts_capricious_monarch_readies_when_an_opposing_character_is_banished() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // An opposing banishment offers the ready; accepting readies the
    // exerted Queen (CR 6.2, CR 7.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "queen-of-hearts-capricious-monarch")
        .arrange_object("queen", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p1, "cobra-bubbles-just-a-social-worker")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("queen"), ChoiceScript::accept()]);
    scenario.challenge("attacker", "victim");
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_object_state("queen", true, false, 0);

    // Declining leaves her exerted.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "queen-of-hearts-capricious-monarch")
        .arrange_object("queen", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p1, "cobra-bubbles-just-a-social-worker")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("queen"), ChoiceScript::decline()]);
    scenario.challenge("attacker", "victim");
    scenario.expect_object_state("queen", false, false, 0);

    // A banished character of her own side never triggers the ability.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "queen-of-hearts-capricious-monarch")
        .arrange_object("queen", ObjectArrangement::new().exerted())
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .arrange_object("ally", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario.challenge("attacker", "ally");
    scenario
        .expect_in_zone("ally", Zone::Discard, p1)
        .expect_object_state("queen", false, false, 0);
}

#[test]
fn ratigan_very_large_mouse_exerts_a_low_strength_opponent_and_readies_without_questing() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // The opposing pick exerts a 3 {S} or less character; the own pick
    // readies and cannot quest for the rest of the turn (CR 6.2, CR 4.5.1.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .arrange_object("ally", ObjectArrangement::new().exerted())
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .card_in_hand("ratigan", p1, "ratigan-very-large-mouse")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("ratigan"),
            ChoiceScript::cards(&["victim"]),
            ChoiceScript::cards(&["ally"]),
        ])
        .play_card("ratigan");
    scenario.expect_object_state("victim", false, false, 0);
    scenario.expect_object_state("ally", true, false, 0);
    scenario.expect_command_rejected(TurnCommand::Quest { object: scenario.object("ally") });

    // The can't-quest modifier expires with the turn; the readied character
    // quests normally next turn (CR 3.4).
    scenario.end_turn(p1).end_turn(p2).quest("ally");
    scenario.expect_object_state("ally", false, false, 0);

    // No opposing character at 3 {S} or less leaves the exert pick with no
    // candidates; the ready pick still resolves (CR 1.7.7).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .arrange_object("ally", ObjectArrangement::new().exerted())
        .card_in_play("strong", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("ratigan", p1, "ratigan-very-large-mouse")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("ratigan"), ChoiceScript::cards(&["ally"])])
        .play_card("ratigan");
    scenario.expect_object_state("strong", true, false, 0);
    scenario.expect_object_state("ally", true, false, 0);
    scenario.expect_command_rejected(TurnCommand::Quest { object: scenario.object("ally") });
}

#[test]
fn raya_headstrong_readies_after_a_challenge_banish_and_cannot_quest_this_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Accepting readies Raya after her challenge banish; the can't-quest
    // modifier holds for the rest of the turn (CR 4.6.7, CR 4.5.1.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("raya", p1, "raya-headstrong")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted().damage(2))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("raya"), ChoiceScript::accept()]);
    scenario.challenge("raya", "victim");
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_object_state("raya", true, false, 2);
    scenario.expect_command_rejected(TurnCommand::Quest { object: scenario.object("raya") });

    // Declining leaves her exerted from the challenge.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("raya", p1, "raya-headstrong")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted().damage(2))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("raya"), ChoiceScript::decline()]);
    scenario.challenge("raya", "victim");
    scenario.expect_object_state("raya", false, false, 2);
}

#[test]
fn scar_vicious_cheater_readies_after_a_challenge_banish_and_cannot_quest_this_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // DADDY ISN'T HERE TO SAVE YOU shares Raya's shape on Scar's own
    // printed text (CR 4.6.7, CR 4.5.1.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("scar", p1, "scar-vicious-cheater")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted().damage(2))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("scar"), ChoiceScript::accept()]);
    scenario.challenge("scar", "victim");
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_object_state("scar", true, false, 2);
    scenario.expect_command_rejected(TurnCommand::Quest { object: scenario.object("scar") });

    // Declining leaves him exerted from the challenge.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("scar", p1, "scar-vicious-cheater")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted().damage(2))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("scar"), ChoiceScript::decline()]);
    scenario.challenge("scar", "victim");
    scenario.expect_object_state("scar", false, false, 2);
}

#[test]
fn shere_khan_menacing_predator_gains_lore_when_your_characters_challenge() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Any character of yours challenging gains exactly 1 lore at the
    // declaration (CR 4.6.4, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("khan", p1, "shere-khan-menacing-predator")
        .card_in_play("attacker", p1, "tiana-diligent-waitress")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("khan")]);
    scenario.challenge("attacker", "victim");
    scenario.expect_lore(p1, 1);

    // Questing is not challenging: the quest's own lore is the only gain.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("khan", p1, "shere-khan-menacing-predator")
        .card_in_play("attacker", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .quest("attacker");
    scenario.expect_lore(p1, 1);
}

#[test]
fn sisu_divine_water_dragon_looks_at_two_and_may_take_one_to_hand() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("sisu", p1, "sisu-divine-water-dragon")
        .card_in_deck("top1", p1, "charge")
        .card_in_deck("top2", p1, "hold-still")
        .active_player(p1);
    let kept = [scenario.card("top1"), scenario.card("top2")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("sisu"),
            ChoiceScript::ordering(&["top1", "top2"]),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["top1"]),
        ])
        .quest("sisu");

    // I TRUST YOU: the chosen card reaches the hand and the rest returns to
    // the deck's bottom (CR 4.5, CR 6.2).
    scenario
        .expect_in_zone("top1", Zone::Hand, p1)
        .expect_in_zone("top2", Zone::Deck, p1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_zone_count(Zone::Deck, p1, 1);

    // Declining leaves both cards on the deck's bottom.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("sisu", p1, "sisu-divine-water-dragon")
        .card_in_deck("top1", p1, "charge")
        .card_in_deck("top2", p1, "hold-still")
        .active_player(p1);
    let kept = [scenario.card("top1"), scenario.card("top2")];
    support::strip_deck_except(&mut scenario, p1, &kept);
    scenario
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("sisu"),
            ChoiceScript::ordering(&["top1", "top2"]),
            ChoiceScript::decline(),
        ])
        .quest("sisu");
    scenario
        .expect_in_zone("top1", Zone::Deck, p1)
        .expect_in_zone("top2", Zone::Deck, p1)
        .expect_zone_count(Zone::Hand, p1, 0)
        .expect_zone_count(Zone::Deck, p1, 2);
}

#[test]
fn sardine_can_grants_ward_to_exerted_characters_only() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // The exerted ally carries the granted Ward; the ready ally and the
    // opponent's character do not (CR 8.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("can", p1, "sardine-can")
        .card_in_play("exerted", p1, "tiana-diligent-waitress")
        .arrange_object("exerted", ObjectArrangement::new().exerted())
        .card_in_play("ready", p1, "piglet-very-small-animal")
        .card_in_play("opposing", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior();
    scenario
        .expect_keyword("exerted", KeywordKind::Ward, true)
        .expect_keyword("ready", KeywordKind::Ward, false)
        .expect_keyword("opposing", KeywordKind::Ward, false);

    // Readying the ally at the next ready step ends the grant (CR 3.2.1.1).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("exerted", KeywordKind::Ward, false);
}

#[test]
fn sleepys_flute_gains_lore_only_when_a_song_was_played_this_turn() {
    let p1 = PlayerId::new(1);

    // Without a song this turn the activation resolves with no gain.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("flute", p1, "sleepys-flute")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .activate_ability("flute", "a_silly_song");
    scenario.expect_lore(p1, 0);

    // On a turn where a song was played the condition holds and the flute
    // gains exactly 1 lore (CR 5.4, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("flute", p1, "sleepys-flute")
        .card_in_play("hurt", p1, "tiana-diligent-waitress")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_hand("song", p1, "go-the-distance")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .play_card("song")
        .activate_ability("flute", "a_silly_song");
    scenario.expect_lore(p1, 1);
}

#[test]
fn sneezy_very_allergic_gives_minus_one_strength_when_a_seven_dwarfs_is_played() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Accepting gives the chosen character -1 {S} for the turn.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("sneezy", p1, "sneezy-very-allergic")
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("dwarf", p1, "bashful-hopeless-romantic")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("sneezy"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["target"]),
        ])
        .play_card("dwarf");
    scenario.expect_characteristic("target", Characteristic::Strength, 4);

    // The strength loss expires at the turn's end (CR 3.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("target", Characteristic::Strength, 5);

    // Declining changes nothing.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("sneezy", p1, "sneezy-very-allergic")
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("dwarf", p1, "bashful-hopeless-romantic")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("sneezy"), ChoiceScript::decline()])
        .play_card("dwarf");
    scenario.expect_characteristic("target", Characteristic::Strength, 5);

    // A non-Seven-Dwarfs play never queues the trigger.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("sneezy", p1, "sneezy-very-allergic")
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("other", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .play_card("other");
    scenario.expect_characteristic("target", Characteristic::Strength, 5);
}

#[test]
fn raya_leader_of_heart_takes_no_damage_only_when_challenging_a_damaged_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // CHAMPION OF KUMANDRA: challenging a damaged character deals her no
    // damage; the defender still takes hers (CR 6.5, CR 4.6.6).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("raya", p1, "raya-leader-of-heart")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted().damage(1))
        .active_player(p1)
        .begin_behavior()
        .challenge("raya", "defender");
    scenario
        .expect_in_zone("defender", Zone::Discard, p2)
        .expect_object_state("raya", false, false, 0);

    // An undamaged defender deals her damage normally (CR 4.6.6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("raya", p1, "raya-leader-of-heart")
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .challenge("raya", "defender");
    scenario.expect_object_state("raya", false, false, 2);
}

#[test]
fn sleepy_nodding_off_enters_play_exerted() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("sleepy", p1, "sleepy-nodding-off")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .play_card("sleepy");

    // YAWN!: the character enters play exerted (and drying, like any
    // played character) (CR 4.3.3, CR 1.7.5).
    scenario.expect_object_state("sleepy", false, true, 0);
    let sleepy = scenario.object("sleepy");
    scenario.expect_command_rejected(TurnCommand::Quest { object: sleepy });
}

#[test]
fn snow_white_lost_in_the_forest_may_remove_up_to_two_damage_when_played() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Accepting removes up to 2 damage from the chosen character (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("snow", p1, "snow-white-lost-in-the-forest")
        .card_in_play("hurt", p2, "piglet-very-small-animal")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("snow"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["hurt"]),
        ])
        .play_card("snow");
    scenario.expect_object_state("hurt", true, false, 1);

    // Declining leaves the damage alone (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("snow", p1, "snow-white-lost-in-the-forest")
        .card_in_play("hurt", p2, "piglet-very-small-animal")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("snow"), ChoiceScript::decline()])
        .play_card("snow");
    scenario.expect_object_state("hurt", true, false, 3);
}

#[test]
fn snow_white_unexpected_houseguest_reduces_seven_dwarfs_play_costs_by_one() {
    let p1 = PlayerId::new(1);

    // HOW DO YOU DO?: a 4-cost Seven Dwarfs character plays for 3 ink,
    // one less than its printed cost (CR 6.4.2.3, CR 1.5.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("houseguest", p1, "snow-white-unexpected-houseguest")
        .card_in_hand("dwarf", p1, "bashful-hopeless-romantic")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .play_card("dwarf");
    scenario.expect_in_play("dwarf", p1);

    // A non-Dwarf pays its full printed cost: 6 ink cannot play a 7-cost
    // character (CR 1.5.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("houseguest", p1, "snow-white-unexpected-houseguest")
        .card_in_hand("other", p1, "cobra-bubbles-just-a-social-worker")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1)
        .begin_behavior();
    let other = scenario.card("other");
    scenario.expect_command_rejected(TurnCommand::PlayCard {
        card: other,
        option: None,
        shift_target: None,
        enter_exerted: false,
    });
}

#[test]
fn snow_white_well_wisher_may_return_a_character_from_discard_on_quest() {
    let p1 = PlayerId::new(1);

    // WISHES COME TRUE: accepting returns a character card from the
    // discard to the hand (CR 6.2, CR 4.5).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("well", p1, "snow-white-well-wisher")
        .card_in_discard("friend", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("well"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["friend"]),
        ])
        .quest("well");
    scenario.expect_in_zone("friend", Zone::Hand, p1);

    // Declining leaves the discard alone (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("well", p1, "snow-white-well-wisher")
        .card_in_discard("friend", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("well"), ChoiceScript::decline()])
        .quest("well");
    scenario.expect_in_zone("friend", Zone::Discard, p1).expect_zone_count(Zone::Hand, p1, 0);
}

#[test]
fn strength_of_a_raging_fire_deals_damage_equal_to_characters_in_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Three characters in play means 3 damage (CR 6.7.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally1", p1, "piglet-very-small-animal")
        .card_in_play("ally2", p1, "tiana-diligent-waitress")
        .card_in_play("ally3", p1, "alice-growing-girl")
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "strength-of-a-raging-fire")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("song");
    scenario.expect_object_state("target", true, false, 3);

    // No characters in play deals no damage to the chosen character (CR 1.2.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "strength-of-a-raging-fire")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("song");
    scenario.expect_object_state("target", true, false, 0);
}

#[test]
fn teeth_and_ambitions_deals_two_to_yours_then_two_to_another() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Both damages land: yours first, then another chosen character
    // (CR 6.7.2.2, CR 1.9.4.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("fuel", p1, "piglet-very-small-animal")
        .card_in_play("victim", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "teeth-and-ambitions")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["fuel"]), ChoiceScript::cards(&["victim"])])
        .play_card("song");
    scenario
        .expect_object_state("fuel", true, false, 2)
        .expect_object_state("victim", true, false, 2);

    // Without a character of yours there is no cost to pay and no second
    // damage (CR 1.2.3, CR 8.3 cost wording).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("victim", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "teeth-and-ambitions")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .play_card("song");
    scenario.expect_object_state("victim", true, false, 0);
}

#[test]
fn the_huntsman_reluctant_enforcer_may_draw_then_discard_on_quest() {
    let p1 = PlayerId::new(1);

    // CHANGE OF HEART: accepting draws one, then discards the chosen card
    // (CR 6.2, CR 1.12.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("huntsman", p1, "the-huntsman-reluctant-enforcer")
        .card_in_hand("spare", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("huntsman"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["spare"]),
        ])
        .quest("huntsman");
    scenario.expect_in_zone("spare", Zone::Discard, p1).expect_zone_count(Zone::Hand, p1, 1);

    // Declining neither draws nor discards (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("huntsman", p1, "the-huntsman-reluctant-enforcer")
        .card_in_hand("spare", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("huntsman"), ChoiceScript::decline()])
        .quest("huntsman");
    scenario
        .expect_in_zone("spare", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_zone_count(Zone::Discard, p1, 0);
}

#[test]
fn the_most_diabolical_scheme_banishes_your_villain_to_banish_a_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Your chosen Villain is banished as the price; the chosen character
    // follows (CR 6.7.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("fuel", p1, "scar-vicious-cheater")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .card_in_hand("song", p1, "the-most-diabolical-scheme")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["fuel"]), ChoiceScript::cards(&["victim"])])
        .play_card("song");
    scenario.expect_in_zone("fuel", Zone::Discard, p1).expect_in_zone("victim", Zone::Discard, p2);

    // Without a Villain of yours neither banish happens (CR 1.2.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hero", p1, "tiana-diligent-waitress")
        .card_in_play("victim", p2, "piglet-very-small-animal")
        .card_in_hand("song", p1, "the-most-diabolical-scheme")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .play_card("song");
    scenario.expect_in_play("victim", p2).expect_in_play("hero", p1);
}

#[test]
fn the_queen_commanding_presence_swings_four_strength_on_quest() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // WHO IS THE FAIREST?: -4 {S} to the chosen opposing character and
    // +4 {S} to the chosen character, both only this turn (CR 6.2, CR 6.6).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "the-queen-commanding-presence")
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_play("booster", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("queen"),
            ChoiceScript::cards(&["target"]),
            ChoiceScript::cards(&["booster"]),
        ])
        .quest("queen");
    scenario.expect_characteristic("target", Characteristic::Strength, 1).expect_characteristic(
        "booster",
        Characteristic::Strength,
        5,
    );

    // Both swings end with the turn (CR 3.4.1.2).
    scenario.end_turn(p1);
    scenario.expect_characteristic("target", Characteristic::Strength, 5).expect_characteristic(
        "booster",
        Characteristic::Strength,
        1,
    );
}

#[test]
fn the_sorcerers_spellbook_gains_one_lore_for_exert_and_one_ink() {
    let p1 = PlayerId::new(1);

    // KNOWLEDGE {E}, 1 {I}: pays the ink and gains 1 lore (CR 4.4, CR 6.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("spellbook", p1, "the-sorcerers-spellbook")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .activate_ability("spellbook", "gain_1_lore");
    scenario.expect_lore(p1, 1);

    // Without ink the cost cannot be paid (CR 1.5.3, CR 4.4.3.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("spellbook", p1, "the-sorcerers-spellbook")
        .active_player(p1)
        .begin_behavior();
    let spellbook = scenario.object("spellbook");
    scenario.expect_command_rejected(TurnCommand::ActivateAbility {
        object: spellbook,
        ability: AbilityId::new("gain_1_lore").expect("valid ability id"),
    });
}

#[test]
fn tigger_one_of_a_kind_gets_plus_two_strength_when_you_play_an_action() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // ENERGETIC: an action play boosts Tigger by 2 for the turn (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tigger", p1, "tigger-one-of-a-kind")
        .card_in_play("hurt", p2, "piglet-very-small-animal")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_hand("action", p1, "what-did-you-call-me")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"]), ChoiceScript::bag_from_source("tigger")])
        .play_card("action");
    scenario.expect_characteristic("tigger", Characteristic::Strength, 5);

    // The boost ends with the turn (CR 3.4.1.2).
    scenario.end_turn(p1);
    scenario.expect_characteristic("tigger", Characteristic::Strength, 3);

    // Playing a character is not an action and never boosts (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tigger", p1, "tigger-one-of-a-kind")
        .card_in_hand("friend", p1, "bashful-hopeless-romantic")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .play_card("friend");
    scenario.expect_characteristic("tigger", Characteristic::Strength, 3);
}

#[test]
fn what_did_you_call_me_gives_plus_three_strength_to_a_damaged_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hurt", p2, "piglet-very-small-animal")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_hand("song", p1, "what-did-you-call-me")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .play_card("song");

    // Chosen damaged character gets +3 {S} this turn (CR 6.7.2, CR 3.4.1.2).
    scenario.expect_characteristic("hurt", Characteristic::Strength, 5);
    scenario.end_turn(p1);
    scenario.expect_characteristic("hurt", Characteristic::Strength, 2);
}

#[test]
fn winnie_the_pooh_having_a_think_may_ink_a_card_from_hand_on_quest() {
    let p1 = PlayerId::new(1);

    // HUNNY POT: accepting puts a hand card into the inkwell facedown
    // (CR 6.2, CR 7.5.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pooh", p1, "winnie-the-pooh-having-a-think")
        .card_in_hand("card", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("pooh"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["card"]),
        ])
        .quest("pooh");
    scenario.expect_in_zone("card", Zone::Inkwell, p1).expect_zone_count(Zone::Hand, p1, 0);

    // Declining keeps the hand (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("pooh", p1, "winnie-the-pooh-having-a-think")
        .card_in_hand("card", p1, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("pooh"), ChoiceScript::decline()])
        .quest("pooh");
    scenario.expect_in_zone("card", Zone::Hand, p1).expect_zone_count(Zone::Inkwell, p1, 0);
}

#[test]
fn worlds_greatest_criminal_mind_banishes_only_characters_with_five_strength_or_more() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // A 5 {S} character is a legal choice and is banished (CR 6.7.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("giant", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "worlds-greatest-criminal-mind")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["giant"])])
        .play_card("song");
    scenario.expect_in_zone("giant", Zone::Discard, p2);

    // A 1 {S} board offers no legal choice and nothing is banished
    // (CR 1.2.3, CR 6.1.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("weak", p2, "tiana-diligent-waitress")
        .card_in_hand("song", p1, "worlds-greatest-criminal-mind")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .play_card("song");
    scenario.expect_in_play("weak", p2);
}

#[test]
fn you_can_fly_grants_evasive_until_the_start_of_your_next_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("target", p2, "piglet-very-small-animal")
        .arrange_object("target", ObjectArrangement::new().exerted())
        .card_in_play("challenger", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "you-can-fly")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("song");

    // The chosen character gains Evasive, so a non-Evasive character
    // cannot challenge them (CR 8.6.1, CR 6.7.2).
    scenario.expect_keyword("target", KeywordKind::Evasive, true);
    scenario.end_turn(p1);
    let challenger = scenario.object("challenger");
    let target = scenario.object("target");
    scenario.expect_command_rejected(TurnCommand::Challenge { challenger, defender: target });

    // The grant ends at the start of your next turn; the challenge then
    // resolves (CR 3.2.1.3, CR 6.7.2).
    scenario.end_turn(p2).end_turn(p1).end_turn(p2);
    scenario.expect_keyword("target", KeywordKind::Evasive, false);
}

#[test]
fn yzma_scary_beyond_all_reason_shuffles_a_discard_character_and_its_owner_draws_two() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // CRUEL IRONY: the chosen character card leaves the discard, its
    // player's deck is shuffled, and that player draws 2 (CR 6.2, CR 7.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("yzma", p1, "yzma-scary-beyond-all-reason")
        .card_in_discard("friend", p2, "piglet-very-small-animal")
        .card_in_deck("filler1", p2, "improvise")
        .card_in_deck("filler2", p2, "go-the-distance")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1);
    let kept = [scenario.card("filler1"), scenario.card("filler2")];
    support::strip_deck_except(&mut scenario, p2, &kept);
    scenario
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("yzma"), ChoiceScript::cards(&["friend"])])
        .play_card("yzma");
    scenario
        .expect_not_in_zone("friend", Zone::Discard, p2)
        .expect_zone_count(Zone::Hand, p2, 2)
        .expect_zone_count(Zone::Deck, p2, 1);

    // With no character card in any discard nothing is shuffled and no
    // one draws (CR 1.2.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("yzma", p1, "yzma-scary-beyond-all-reason")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("yzma")])
        .play_card("yzma");
    scenario.expect_zone_count(Zone::Hand, p2, 0).expect_zone_count(Zone::Deck, p2, 40);
}

#[test]
fn zero_to_hero_reduces_the_next_characters_cost_by_characters_in_play() {
    let p1 = PlayerId::new(1);

    // Two characters in play: the next character played this turn costs
    // 2 less (CR 6.7.2, CR 1.5.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally1", p1, "piglet-very-small-animal")
        .card_in_play("ally2", p1, "tiana-diligent-waitress")
        .card_in_hand("dwarf", p1, "bashful-hopeless-romantic")
        .card_in_hand("other", p1, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "zero-to-hero")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 9)
        .active_player(p1)
        .begin_behavior()
        .play_card("song")
        .play_card("dwarf");
    // Bashful (cost 4) paid the reduced 2; cobra (cost 7) now finds only
    // five ready ink and the consumed reduction is gone (CR 1.5.4).
    let other = scenario.card("other");
    scenario.expect_command_rejected(TurnCommand::PlayCard {
        card: other,
        option: None,
        shift_target: None,
        enter_exerted: false,
    });

    // Without the song first, a 4-cost character needs all 4 ink
    // (CR 1.5.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("ally1", p1, "piglet-very-small-animal")
        .card_in_play("ally2", p1, "tiana-diligent-waitress")
        .card_in_hand("dwarf", p1, "bashful-hopeless-romantic")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior();
    let dwarf = scenario.card("dwarf");
    scenario.expect_command_rejected(TurnCommand::PlayCard {
        card: dwarf,
        option: None,
        shift_target: None,
        enter_exerted: false,
    });
}

#[test]
fn sword_in_the_stone_boosts_one_strength_per_point_of_damage_for_the_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // The unnamed ability activates directly from the item (no grant): 2
    // damage means +3 {S} — the flat +1 plus +1 per damage (CR 4.4, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("sword", p1, "sword-in-the-stone")
        .card_in_play("hurt", p2, "cobra-bubbles-just-a-social-worker")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .activate_ability("sword", "sharpen");
    scenario
        .expect_characteristic("hurt", Characteristic::Strength, 8)
        .expect_object_state("sword", false, false, 0);

    // The boost is a this-turn modifier: it expires with the turn (CR 6.2).
    scenario.end_turn(p1);
    scenario.expect_characteristic("hurt", Characteristic::Strength, 5);

    // An undamaged target still gets the flat +1 {S} (CR 4.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("sword", p1, "sword-in-the-stone")
        .card_in_play("hale", p2, "piglet-very-small-animal")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hale"])])
        .activate_ability("sword", "sharpen");
    scenario.expect_characteristic("hale", Characteristic::Strength, 3);
}

#[test]
fn the_queen_disguised_peddler_gains_lore_equal_to_the_discarded_characters_lore() {
    let p1 = PlayerId::new(1);

    // A PERFECT DISGUISE: the cost's paid character answers the lore read;
    // a 2 {L} discard gains exactly 2 (CR 1.5.4's named payments).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "the-queen-disguised-peddler")
        .card_in_hand("rich", p1, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior()
        .activate_ability("queen", "a_perfect_disguise");
    scenario
        .expect_lore(p1, 2)
        .expect_in_zone("rich", Zone::Discard, p1)
        .expect_object_state("queen", false, false, 0);

    // A 0 {L} discard gains exactly 0 — the read still answers, not an
    // absence (CR 1.5.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("queen", p1, "the-queen-disguised-peddler")
        .card_in_hand("flat", p1, "the-queen-disguised-peddler")
        .active_player(p1)
        .begin_behavior()
        .activate_ability("queen", "a_perfect_disguise");
    scenario
        .expect_lore(p1, 0)
        .expect_in_zone("flat", Zone::Discard, p1)
        .expect_object_state("queen", false, false, 0);
}

#[test]
fn tiana_celebrating_princess_blocks_opponent_actions_only_while_exerted_with_an_empty_hand() {
    use lorcana_core::turn::RejectionKind;

    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // WHAT YOU GIVE IS WHAT YOU GET: exerted Tiana with an empty hand
    // denies the opponent's actions (CR 1.2.2's supersession example).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tiana", p1, "tiana-celebrating-princess")
        .arrange_object("tiana", ObjectArrangement::new().exerted())
        .card_in_hand("tactics", p2, "pack-tactics")
        .card_in_hand("recruit", p2, "piglet-very-small-animal")
        .cards_in_inkwell(p2, "eudora-accomplished-seamstress", 7)
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    let tactics = scenario.card("tactics");
    let rejection = scenario.expect_command_rejected(TurnCommand::PlayCard {
        card: tactics,
        option: None,
        shift_target: None,
        enter_exerted: false,
    });
    assert!(
        matches!(rejection.kind, RejectionKind::PlayPrevented),
        "the denied action is rejected as prevented: {rejection:?}"
    );

    // The denial's kind scope is exact: the opponent's characters still
    // play under the same blocked state (CR 1.2.2).
    scenario.play_card("recruit");

    // Ready Tiana lifts the denial; the action resolves and gains nothing
    // (no damaged opposing characters).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tiana", p1, "tiana-celebrating-princess")
        .card_in_hand("tactics", p2, "pack-tactics")
        .cards_in_inkwell(p2, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .play_card("tactics");
    scenario.expect_in_zone("tactics", Zone::Discard, p2).expect_lore(p2, 0);

    // A card in the controller's hand lifts the "no cards in your hand"
    // half of the condition.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tiana", p1, "tiana-celebrating-princess")
        .arrange_object("tiana", ObjectArrangement::new().exerted())
        .card_in_hand("spare", p1, "piglet-very-small-animal")
        .card_in_hand("tactics", p2, "pack-tactics")
        .cards_in_inkwell(p2, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .play_card("tactics");
    scenario.expect_in_zone("tactics", Zone::Discard, p2).expect_lore(p2, 0);

    // The denial ends with Tiana: banishing her releases the action
    // (CR 6.1's continuous-modifier lifetime, CR 4.6.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("tiana", p1, "tiana-celebrating-princess")
        .arrange_object("tiana", ObjectArrangement::new().exerted().damage(2))
        .card_in_play("bruiser", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("tactics", p2, "pack-tactics")
        .cards_in_inkwell(p2, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    let tactics = scenario.card("tactics");
    let rejection = scenario.expect_command_rejected(TurnCommand::PlayCard {
        card: tactics,
        option: None,
        shift_target: None,
        enter_exerted: false,
    });
    assert!(matches!(rejection.kind, RejectionKind::PlayPrevented));
    scenario.challenge("bruiser", "tiana");
    scenario.expect_in_zone("tiana", Zone::Discard, p1);
    scenario.play_card("tactics");
    scenario.expect_in_zone("tactics", Zone::Discard, p2).expect_lore(p2, 0);
}

#[test]
fn weight_set_draws_behind_the_optional_pay_when_a_four_strength_character_is_played() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // TRAINING: Arthur's printed 4 {S} meets the threshold; accepting pays
    // 1 {I} and draws exactly one (CR 6.2, CR 4.1.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("weight", p1, "weight-set")
        .card_in_hand("strong", p1, "arthur-trained-swordsman")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("weight"), ChoiceScript::accept()])
        .play_card("strong");
    scenario.expect_zone_count(Zone::Hand, p1, 1);

    // Declining draws nothing and pays nothing: exactly the play's 4 {I}
    // of the 5 are gone (CR 6.2's "may").
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("weight", p1, "weight-set")
        .card_in_hand("strong", p1, "arthur-trained-swordsman")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 5)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("weight"), ChoiceScript::decline()])
        .play_card("strong");
    scenario.expect_zone_count(Zone::Hand, p1, 0);
    assert_eq!(
        scenario.machine().state().available_ink(p1).expect("ink"),
        1,
        "a declined optional pays no ink"
    );

    // A 3 {S} play never queues the trigger: no choice is scripted, so a
    // wrongly queued trigger would fail the pump (CR 6.2's filter).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("weight", p1, "weight-set")
        .card_in_hand("weak", p1, "beast-tragic-hero")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 6)
        .active_player(p1)
        .begin_behavior()
        .play_card("weak");
    scenario.expect_zone_count(Zone::Hand, p1, 0);

    // The opponent's 4 {S}+ play is outside the You scope: p2's board
    // changes, p1 draws nothing (CR 6.2's player scope).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("weight", p1, "weight-set")
        .card_in_hand("strong", p2, "arthur-trained-swordsman")
        .cards_in_inkwell(p2, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1)
        .play_card("strong");
    scenario.expect_zone_count(Zone::Hand, p1, 0).expect_zone_count(Zone::Hand, p2, 1);
}

// ----------------------------------------------------------------------
// Representative sweeps: vanilla and keyword-only characters whose printed
// behavior is play, quest, and their keyword, exercised so every remaining
// Encoded card's definition ID appears in a referenced test body.
// ----------------------------------------------------------------------

/// Every keyword-free Set 2 character plays with its printed statistics,
/// dries through the play turn, and quests across the turn boundary for its
/// printed lore (CR 4.3, CR 4.5).
#[test]
fn vanilla_representatives_play_quest_and_exert_across_the_turn_boundary() {
    // (definition, strength, willpower, lore, ink cost)
    let representatives = [
        ("arthur-trained-swordsman", 4, 3, 2, 4),
        ("baloo-fun-loving-bear", 4, 3, 1, 3),
        ("basil-perceptive-investigator", 3, 4, 2, 4),
        ("boun-precocious-entrepreneur", 2, 3, 1, 2),
        ("card-soldiers-full-deck", 5, 5, 2, 5),
        ("caterpillar-calm-and-collected", 1, 3, 3, 3),
        ("cheshire-cat-always-grinning", 3, 2, 1, 2),
        ("chip-the-teacup-gentle-soul", 2, 2, 1, 1),
        ("cobra-bubbles-just-a-social-worker", 5, 9, 2, 7),
        ("donald-duck-deep-sea-diver", 6, 5, 1, 5),
        ("eli-la-bouff-big-daddy", 2, 5, 2, 4),
        ("eudora-accomplished-seamstress", 1, 9, 2, 5),
        ("fairy-godmother-here-to-help", 3, 7, 2, 5),
        ("flynn-rider-confident-vagabond", 1, 3, 1, 1),
        ("goofy-knight-for-a-day", 10, 10, 4, 9),
        ("hercules-hero-in-training", 2, 3, 1, 2),
        ("little-john-loyal-friend", 6, 6, 2, 6),
        ("lumiere-hotheaded-candelabra", 7, 7, 2, 7),
        ("minnie-mouse-zipping-around", 3, 2, 1, 2),
        ("owl-logical-lecturer", 2, 2, 1, 1),
        ("pacha-village-leader", 4, 8, 2, 6),
        ("piglet-very-small-animal", 2, 4, 2, 3),
        ("pinocchio-star-attraction", 1, 1, 3, 2),
        ("prince-charming-heir-to-the-throne", 3, 3, 3, 4),
        ("prince-naveen-penniless-royal", 4, 3, 1, 3),
        ("rabbit-reluctant-host", 4, 6, 2, 5),
        ("raya-warrior-of-kumandra", 5, 3, 1, 4),
        ("the-queen-regal-monarch", 2, 2, 1, 1),
        ("tiana-diligent-waitress", 1, 3, 1, 1),
        ("tiana-true-princess", 5, 3, 3, 5),
        ("virana-fang-chief", 5, 5, 2, 5),
        ("winnie-the-pooh-hunny-wizard", 5, 5, 2, 5),
        ("yzma-without-beauty-sleep", 3, 4, 1, 3),
    ];
    for (definition, strength, willpower, lore, cost) in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::for_set(2);
        scenario
            .card_in_hand("rep", p1, definition)
            .cards_in_inkwell(p1, "eudora-accomplished-seamstress", cost)
            .begin_behavior()
            .play_card("rep");

        // A played character dries and cannot quest until the next turn
        // (CR 4.3.7); its printed statistics stand.
        scenario
            .expect_in_play("rep", p1)
            .expect_characteristic("rep", Characteristic::Strength, strength)
            .expect_characteristic("rep", Characteristic::Willpower, willpower)
            .expect_characteristic("rep", Characteristic::Lore, lore)
            .expect_object_state("rep", true, true, 0);

        scenario.end_turn(p1).end_turn(p2);
        scenario
            .quest("rep")
            .expect_lore(p1, u32::try_from(lore).expect("printed lore"))
            .expect_object_state("rep", false, false, 0);
    }
}

/// Vanilla representatives fight: challenging an exerted defender deals the
/// attacker's printed strength, banishes the defender when it meets their
/// willpower, and otherwise sticks as damage (CR 4.6.6).
#[test]
fn vanilla_representatives_challenge_and_banish_exerted_defenders() {
    // (attacker, attacker strength, defender, defender willpower, defender
    // strength)
    let banishing = [
        ("arthur-trained-swordsman", 4, "tiana-diligent-waitress", 3, 1),
        ("donald-duck-deep-sea-diver", 6, "piglet-very-small-animal", 4, 2),
        ("goofy-knight-for-a-day", 10, "eli-la-bouff-big-daddy", 5, 2),
        ("lumiere-hotheaded-candelabra", 7, "rabbit-reluctant-host", 6, 4),
    ];
    for (attacker, strength, defender, willpower, defender_strength) in banishing {
        assert!(strength >= willpower, "the printed strength banishes the defender");
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::for_set(2);
        scenario
            .card_in_play("attacker", p1, attacker)
            .arrange_object("attacker", ObjectArrangement::new().ready().dry())
            .card_in_play("defender", p2, defender)
            .arrange_object("defender", ObjectArrangement::new().exerted())
            .active_player(p1)
            .begin_behavior()
            .challenge("attacker", "defender");
        scenario.expect_in_zone("defender", Zone::Discard, p2).expect_object_state(
            "attacker",
            false,
            false,
            defender_strength,
        );
    }

    // Below the willpower the damage sticks on: Caterpillar's 1 strength
    // cannot banish Chip's 2 willpower and Chip's 2 cannot banish
    // Caterpillar's 3, so both survive exerted with their taken damage
    // (CR 4.6.6.1).
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("attacker", p1, "caterpillar-calm-and-collected")
        .arrange_object("attacker", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "chip-the-teacup-gentle-soul")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .challenge("attacker", "defender");
    scenario
        .expect_object_state("defender", false, false, 1)
        .expect_object_state("attacker", false, false, 2);

    // Chip's 2 strength cannot banish Baloo's 3 willpower, and Baloo's 4
    // banishes Chip back (CR 4.6.6).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("attacker", p1, "chip-the-teacup-gentle-soul")
        .arrange_object("attacker", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "baloo-fun-loving-bear")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .challenge("attacker", "defender");
    scenario.expect_object_state("defender", false, false, 2).expect_in_zone(
        "attacker",
        Zone::Discard,
        p1,
    );
}

/// Evasive characters cannot be challenged except by characters with
/// Evasive (CR 8.6.1); each representative turns away a plain challenger
/// while the Blue Fairy's own Evasive gets through.
#[test]
fn evasive_representatives_cannot_be_challenged_without_evasive() {
    let representatives = [
        "cheshire-cat-from-the-shadows",
        "dr-facilier-savvy-opportunist",
        "fidget-ratigans-henchman",
        "minnie-mouse-stylish-surfer",
        "ratigan-criminal-mastermind",
        "ray-easygoing-firefly",
    ];
    for definition in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::for_set(2);
        scenario
            .card_in_play("rep", p2, definition)
            .arrange_object("rep", ObjectArrangement::new().exerted())
            .card_in_play("plain", p1, "tiana-diligent-waitress")
            .arrange_object("plain", ObjectArrangement::new().ready().dry())
            .card_in_play("evasive", p1, "blue-fairy-rewarding-good-deeds")
            .arrange_object("evasive", ObjectArrangement::new().ready().dry())
            .active_player(p1)
            .begin_behavior();

        scenario.expect_keyword("rep", KeywordKind::Evasive, true);
        let plain = scenario.object("plain");
        let rep = scenario.object("rep");
        scenario
            .expect_command_rejected(TurnCommand::Challenge { challenger: plain, defender: rep });
        scenario.challenge("evasive", "rep");
    }

    // Jafar's I DON'T TRUST HIM, SIRE grants Evasive only during his own
    // turn, which lets him challenge the opposing Evasive character
    // (CR 8.6.1, CR 6.4).
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("jafar", p1, "jafar-royal-vizier")
        .arrange_object("jafar", ObjectArrangement::new().ready().dry())
        .card_in_play("evasive", p2, "blue-fairy-rewarding-good-deeds")
        .arrange_object("evasive", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior();
    scenario.expect_keyword("jafar", KeywordKind::Evasive, true);
    scenario.challenge("jafar", "evasive");
    scenario.expect_object_state("jafar", false, false, 1);

    // Off his turn the grant is gone; his own turn brings it back
    // (CR 3.2.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("jafar", p1, "jafar-royal-vizier")
        .active_player(p1)
        .begin_behavior()
        .end_turn(p1);
    scenario.expect_keyword("jafar", KeywordKind::Evasive, false);
    scenario.end_turn(p2);
    scenario.expect_keyword("jafar", KeywordKind::Evasive, true);
}

/// Resist reduces damage dealt to its bearer, whether printed (Hercules,
/// the Prince), granted on a play or by an item (Magic Broom, Mouse Armor),
/// or granted statically to others only (Cogsworth) (CR 8.8.1, CR 8.2.2).
#[test]
fn resist_representatives_reduce_damage_and_grant_resist() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Hercules' printed Resist +2 soaks 2 of the 4 incoming damage
    // (CR 8.8.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("hercules", p2, "hercules-divine-hero")
        .arrange_object("hercules", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p1, "arthur-trained-swordsman")
        .arrange_object("attacker", ObjectArrangement::new().ready().dry())
        .active_player(p1)
        .begin_behavior()
        .challenge("attacker", "hercules");
    scenario.expect_object_state("hercules", false, false, 2);

    // The Prince's printed Bodyguard may enter play exerted, and his
    // Resist +1 soaks 1 of Chip's 2 damage (CR 8.3.2, CR 8.8.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("prince", p2, "the-prince-never-gives-up")
        .cards_in_inkwell(p2, "eudora-accomplished-seamstress", 3)
        .card_in_play("attacker", p1, "chip-the-teacup-gentle-soul")
        .arrange_object("attacker", ObjectArrangement::new().ready().dry())
        .active_player(p2)
        .begin_behavior();
    let prince = scenario.card("prince");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: prince,
            option: None,
            shift_target: None,
            enter_exerted: true,
        })
        .expect("a Bodyguard may enter play exerted");
    scenario.pump().expect("the exerted entry resolves");
    scenario
        .expect_keyword("prince", KeywordKind::Bodyguard, true)
        .expect_keyword("prince", KeywordKind::Resist, true)
        .expect_object_state("prince", false, true, 0);
    scenario.end_turn(p2);
    scenario.challenge("attacker", "prince");
    // He is still drying from his play turn; the Resist +1 leaves exactly
    // 1 of Chip's 2 damage on him (CR 8.8.1, CR 4.3.7).
    scenario.expect_object_state("prince", false, true, 1);

    // MAKE IT SHINE: playing the Broom grants Resist +1 to a chosen
    // character until the start of the controller's next turn (CR 6.2,
    // CR 3.2.1.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .arrange_object("target", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "chip-the-teacup-gentle-soul")
        .arrange_object("attacker", ObjectArrangement::new().ready().dry())
        .card_in_hand("broom", p1, "magic-broom-industrial-model")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("broom"), ChoiceScript::cards(&["target"])])
        .play_card("broom");
    scenario.expect_keyword("target", KeywordKind::Resist, true);
    scenario.end_turn(p1);
    scenario.challenge("attacker", "target");
    scenario.expect_object_state("target", false, false, 1);
    scenario.expect_keyword("target", KeywordKind::Resist, true);
    scenario.end_turn(p2);
    scenario.expect_keyword("target", KeywordKind::Resist, false);

    // PROTECTION: the item's activation grants the same Resist +1 with the
    // same duration (CR 8.9.1, CR 3.2.1.3).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("armor", p1, "mouse-armor")
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .arrange_object("target", ObjectArrangement::new().exerted())
        .card_in_play("attacker", p2, "chip-the-teacup-gentle-soul")
        .arrange_object("attacker", ObjectArrangement::new().ready().dry())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("armor", "protection");
    scenario.expect_keyword("target", KeywordKind::Resist, true);
    scenario.end_turn(p1);
    scenario.challenge("attacker", "target");
    scenario.expect_object_state("target", false, false, 1);
    scenario.end_turn(p2);
    scenario.expect_keyword("target", KeywordKind::Resist, false);

    // UNWIND: Cogsworth's static grant covers his other characters but
    // never himself or the opponent (CR 8.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("cogsworth", p1, "cogsworth-grandfather-clock")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior();
    scenario
        .expect_keyword("ally", KeywordKind::Resist, true)
        .expect_keyword("cogsworth", KeywordKind::Resist, false)
        .expect_keyword("opposing", KeywordKind::Resist, false);
}

/// Support adds the questing character's strength to another chosen
/// character until the turn ends (CR 8.13.1).
#[test]
fn support_representatives_boost_another_character_until_the_turn_ends() {
    // (definition, strength contributed, printed lore)
    let representatives = [
        ("basil-of-baker-street", 2, 1),
        ("happy-good-natured", 3, 2),
        ("mulan-free-spirit", 2, 2),
    ];
    for (definition, strength, lore) in representatives {
        let p1 = PlayerId::new(1);
        let mut scenario = BehaviorScenario::for_set(2);
        scenario
            .card_in_play("supporter", p1, definition)
            .arrange_object("supporter", ObjectArrangement::new().ready().dry())
            .card_in_play("ally", p1, "tiana-diligent-waitress")
            .arrange_object("ally", ObjectArrangement::new().ready().dry())
            .active_player(p1)
            .script([
                ChoiceScript::bag_from_source("supporter"),
                ChoiceScript::accept(),
                ChoiceScript::cards(&["ally"]),
            ])
            .begin_behavior()
            .quest("supporter");

        scenario.expect_lore(p1, u32::try_from(lore).expect("printed lore"));
        scenario.expect_characteristic("ally", Characteristic::Strength, 1 + strength);

        // The boost expires with the turn (CR 8.13.1, CR 3.4.1.2).
        scenario.end_turn(p1);
        scenario.expect_characteristic("ally", Characteristic::Strength, 1);
    }
}

/// The Stats representatives shift their printed statistics in their own
/// printed way: a conditional lore boost, a quest-triggered debuff, a
/// static buff to other Seven Dwarfs, and the Improvise action (CR 6.4,
/// CR 6.6).
#[test]
fn stats_representatives_shift_their_printed_statistics() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // USE YOUR IMAGINATION: with the opponent's hand empty Belle gets +2
    // {L}; a card in their hand turns it off (CR 6.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario.card_in_play("belle", p1, "belle-bookworm").active_player(p1).begin_behavior();
    scenario.expect_characteristic("belle", Characteristic::Lore, 3);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("belle", p1, "belle-bookworm")
        .card_in_hand("filler", p2, "charge")
        .active_player(p1)
        .begin_behavior();
    scenario
        .expect_characteristic("belle", Characteristic::Lore, 1)
        .expect_characteristic("belle", Characteristic::Strength, 2)
        .expect_characteristic("belle", Characteristic::Willpower, 4);

    // OH, NO YOU DON'T: questing Cruella puts -2 {S} on a chosen opposing
    // character for the turn (CR 6.4, CR 3.4).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("cruella", p1, "cruella-de-vil-perfectly-wretched")
        .arrange_object("cruella", ObjectArrangement::new().ready().dry())
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .script([ChoiceScript::bag_from_source("cruella"), ChoiceScript::cards(&["target"])])
        .begin_behavior()
        .quest("cruella");
    scenario.expect_lore(p1, 2).expect_characteristic("target", Characteristic::Strength, 3);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("target", Characteristic::Strength, 5);

    // THERE'S TROUBLE A-BREWIN': Grumpy's other Seven Dwarfs get +1 {S};
    // he himself, non-Dwarfs, and the opponent do not (CR 8.2.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("grumpy", p1, "grumpy-bad-tempered")
        .card_in_play("dwarf", p1, "bashful-hopeless-romantic")
        .card_in_play("ally", p1, "tiana-diligent-waitress")
        .card_in_play("opposing", p2, "cobra-bubbles-just-a-social-worker")
        .active_player(p1)
        .begin_behavior();
    scenario
        .expect_characteristic("dwarf", Characteristic::Strength, 3)
        .expect_characteristic("grumpy", Characteristic::Strength, 3)
        .expect_characteristic("ally", Characteristic::Strength, 1)
        .expect_characteristic("opposing", Characteristic::Strength, 5);

    // IMPROVISE: the chosen character gets +1 {S} this turn and its
    // controller draws a card (CR 6.6, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .card_in_hand("improvise", p1, "improvise")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("improvise");
    scenario.expect_characteristic("target", Characteristic::Strength, 2).expect_zone_count(
        Zone::Hand,
        p1,
        1,
    );
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("target", Characteristic::Strength, 1);
}

/// The Damage representatives put their printed damage on a chosen
/// character, on play and on activation (CR 6.5, CR 8.9.1).
#[test]
fn damage_representatives_deal_their_printed_damage() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // YOU'RE NOT WELCOME HERE: accepting deals 1 damage to the chosen
    // character; declining leaves them untouched (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("beast", p1, "beast-forbidding-recluse")
        .card_in_play("target", p2, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("beast"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["target"]),
        ])
        .play_card("beast");
    scenario.expect_object_state("target", true, false, 1);

    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("beast", p1, "beast-forbidding-recluse")
        .card_in_play("target", p2, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("beast"), ChoiceScript::decline()])
        .play_card("beast");
    scenario.expect_object_state("target", true, false, 0);

    // SKIRMISH: exerting Robin deals exactly 1 damage (CR 8.9.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("robin", p1, "robin-hood-capable-fighter")
        .arrange_object("robin", ObjectArrangement::new().ready().dry())
        .card_in_play("target", p2, "tiana-diligent-waitress")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("robin", "skirmish");
    scenario
        .expect_object_state("robin", false, false, 0)
        .expect_object_state("target", true, false, 1);
}

/// The Banish representatives take a chosen card straight out of play: an
/// optional on-play item banish, an action against a damaged character, and
/// the Cheshire Cat's exert activation (CR 6.2, CR 8.9.1).
#[test]
fn banish_representatives_remove_chosen_cards_from_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // WE HAVE A CHOICE: accepting banishes the chosen item (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("benja", p1, "benja-guardian-of-the-dragon-gem")
        .card_in_play("item", p2, "sardine-can")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("benja"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["item"]),
        ])
        .play_card("benja");
    scenario.expect_in_zone("item", Zone::Discard, p2);

    // Declining leaves the item in play (CR 6.2 "may").
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("benja", p1, "benja-guardian-of-the-dragon-gem")
        .card_in_play("item", p2, "sardine-can")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("benja"), ChoiceScript::decline()])
        .play_card("benja");
    scenario.expect_in_play("item", p2);

    // Ring the Bell banishes a chosen damaged character (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("target", p2, "tiana-diligent-waitress")
        .arrange_object("target", ObjectArrangement::new().damage(1))
        .card_in_hand("bell", p1, "ring-the-bell")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("bell");
    scenario.expect_in_zone("target", Zone::Discard, p2);

    // WICKED SMILE: exerting the Cheshire Cat banishes a chosen damaged
    // character (CR 8.9.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("cheshire", p1, "cheshire-cat-from-the-shadows")
        .arrange_object("cheshire", ObjectArrangement::new().ready().dry())
        .card_in_play("target", p2, "tiana-diligent-waitress")
        .arrange_object("target", ObjectArrangement::new().damage(1))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("cheshire", "wicked_smile");
    scenario.expect_object_state("cheshire", false, false, 0).expect_in_zone(
        "target",
        Zone::Discard,
        p2,
    );
}

/// Singer characters exert to sing a song whose cost their Singer value
/// covers, paying no ink (CR 5.4.4.2, CR 8.11.1).
#[test]
fn singer_representatives_exert_to_sing_their_singer_value() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Ballroom Sensation (Singer 3) sings the 2-cost You Can Fly! for her
    // exertion; the sung song resolves on a chosen character.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("singer", p1, "cinderella-ballroom-sensation")
        .arrange_object("singer", ObjectArrangement::new().ready().dry())
        .card_in_play("target", p1, "tiana-diligent-waitress")
        .card_in_hand("song", p1, "you-can-fly")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior();
    scenario.expect_keyword("singer", KeywordKind::Singer, true);
    scenario.script([ChoiceScript::cards(&["target"])]);
    let song = scenario.card("song");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: song,
            option: Some(1),
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the singer can sing the song");
    scenario.pump().expect("the sung song resolves");
    scenario
        .expect_keyword("target", KeywordKind::Evasive, true)
        .expect_object_state("singer", false, false, 0)
        .expect_in_zone("song", Zone::Discard, p1);
    assert_eq!(
        scenario.machine().state().available_ink(p1).expect("ink"),
        2,
        "singing pays no ink"
    );

    // Baritone Bully (Singer 5) sings the 3-cost Let the Storm Rage On the
    // same way (CR 5.4.4.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("singer", p1, "gaston-baritone-bully")
        .arrange_object("singer", ObjectArrangement::new().ready().dry())
        .card_in_play("target", p2, "cobra-bubbles-just-a-social-worker")
        .card_in_hand("song", p1, "let-the-storm-rage-on")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
        .active_player(p1)
        .begin_behavior();
    scenario.expect_keyword("singer", KeywordKind::Singer, true);
    scenario.script([ChoiceScript::cards(&["target"])]);
    let song = scenario.card("song");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: song,
            option: Some(1),
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the singer can sing the song");
    scenario.pump().expect("the sung song resolves");
    scenario
        .expect_object_state("singer", false, false, 0)
        .expect_object_state("target", true, false, 2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_zone("song", Zone::Discard, p1);
    assert_eq!(
        scenario.machine().state().available_ink(p1).expect("ink"),
        3,
        "singing pays no ink"
    );
}

/// Ward keeps an opposing targeting effect from choosing the representative
/// while the unprotected character stays choosable and the Ward character
/// still quests on their own turn (CR 8.15.1, CR 4.5).
#[test]
fn ward_representatives_turn_away_opposing_targets() {
    // (definition, printed lore)
    let representatives = [("duke-weaselton-small-time-crook", 2), ("the-nokk-water-spirit", 1)];
    for (definition, lore) in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::for_set(2);
        scenario
            .card_in_play("rep", p2, definition)
            .card_in_play("plain", p2, "tiana-diligent-waitress")
            .card_in_hand("storm", p1, "let-the-storm-rage-on")
            .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 3)
            .active_player(p1)
            .begin_behavior();

        scenario.expect_keyword("rep", KeywordKind::Ward, true);
        let storm = scenario.card("storm");
        scenario
            .machine_mut()
            .submit(TurnCommand::PlayCard {
                card: storm,
                option: None,
                shift_target: None,
                enter_exerted: false,
            })
            .expect("play the storm");
        let candidates = match scenario.machine().pending_choice().expect("pending").request {
            lorcana_core::resolution::ChoiceRequest::Cards { candidates, .. } => candidates,
            other => panic!("expected the storm's character choice, got {other:?}"),
        };
        let rep = scenario.card("rep");
        let plain = scenario.card("plain");
        assert!(
            !candidates.contains(&rep),
            "an opposing Ward character is not offered (CR 8.15.1): {candidates:?}"
        );
        assert!(candidates.contains(&plain), "the unprotected character stays choosable");
        scenario.machine_mut().submit_cards(&[plain]).expect("hit the unprotected character");
        scenario.pump().expect("the storm resolves");
        scenario
            .expect_object_state("plain", true, false, 2)
            .expect_object_state("rep", true, false, 0);

        // Ward hinders only targeting: the Ward character quests normally
        // on their own turn (CR 8.15.1, CR 4.5).
        scenario.end_turn(p1);
        scenario.quest("rep").expect_lore(p2, u32::try_from(lore).expect("printed lore"));
    }
}

/// Reckless forbids questing (CR 8.7.2) and a ready Reckless character with
/// a legal target blocks the end of the turn until it has swung (CR 8.7.3).
#[test]
fn reckless_representatives_cannot_quest_and_must_challenge() {
    // (definition, survives the traded damage)
    let representatives = [("felicia-always-hungry", false), ("tuk-tuk-wrecking-ball", true)];
    for (definition, survives) in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::for_set(2);
        scenario
            .card_in_play("rep", p1, definition)
            .arrange_object("rep", ObjectArrangement::new().ready().dry())
            .card_in_play("defender", p2, "tiana-diligent-waitress")
            .arrange_object("defender", ObjectArrangement::new().exerted())
            .active_player(p1)
            .begin_behavior();

        scenario.expect_keyword("rep", KeywordKind::Reckless, true);
        let rep = scenario.object("rep");
        let rejected = scenario.expect_command_rejected(TurnCommand::Quest { object: rep });
        assert!(matches!(
            rejected.kind,
            lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
        ));
        let blocked = scenario.expect_command_rejected(TurnCommand::EndTurn { player: p1 });
        assert!(matches!(
            blocked.kind,
            lorcana_core::turn::RejectionKind::RecklessChallengeRequired { .. }
        ));

        scenario.challenge("rep", "defender");
        scenario.expect_in_zone("defender", Zone::Discard, p2);
        if survives {
            scenario.expect_object_state("rep", false, false, 1);
        } else {
            scenario.expect_in_zone("rep", Zone::Discard, p1);
        }

        // Exerted by the challenge (or banished), the turn releases.
        scenario.end_turn(p1);
    }
}

/// Rush lets these characters challenge the very turn they are played,
/// overriding the drying restriction every other freshly played character
/// obeys (CR 8.9.1).
#[test]
fn rush_representatives_challenge_the_turn_they_are_played() {
    // (definition, ink cost, damage already on the defender)
    let representatives =
        [("mulan-soldier-in-training", 4, 0), ("queen-of-hearts-impulsive-ruler", 2, 1)];
    for (definition, cost, damage) in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::for_set(2);
        scenario
            .card_in_hand("rep", p1, definition)
            .cards_in_inkwell(p1, "eudora-accomplished-seamstress", cost)
            .card_in_play("defender", p2, "tiana-diligent-waitress")
            .arrange_object("defender", ObjectArrangement::new().exerted().damage(damage))
            .active_player(p1)
            .begin_behavior()
            .play_card("rep");

        scenario.expect_keyword("rep", KeywordKind::Rush, true);
        scenario.challenge("rep", "defender");
        scenario
            .expect_in_zone("defender", Zone::Discard, p2)
            .expect_object_state("rep", false, true, 1);
    }
}

/// The `DrawDiscard` representatives move cards: HAVE COURAGE draws and then
/// discards on play, ETHEREAL GLOW draws on a Floodborn play only
/// (CR 6.2).
#[test]
fn drawdiscard_representatives_draw_and_relinquish_cards() {
    let p1 = PlayerId::new(1);

    // HAVE COURAGE: accepting draws a card and then discards a chosen one
    // (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("knight", p1, "cinderella-knight-in-training")
        .card_in_hand("loose", p1, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("knight"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["loose"]),
        ])
        .play_card("knight");
    scenario.expect_zone_count(Zone::Hand, p1, 1).expect_in_zone("loose", Zone::Discard, p1);

    // Declining draws nothing and discards nothing (CR 6.2 "may").
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("knight", p1, "cinderella-knight-in-training")
        .card_in_hand("loose", p1, "charge")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("knight"), ChoiceScript::decline()])
        .play_card("knight");
    scenario.expect_zone_count(Zone::Hand, p1, 1);

    // ETHEREAL GLOW: a Floodborn play offers the optional draw (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("blue", p1, "blue-fairy-rewarding-good-deeds")
        .card_in_hand("floodborn", p1, "mulan-reflecting")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("blue"), ChoiceScript::accept()])
        .play_card("floodborn");
    scenario.expect_zone_count(Zone::Hand, p1, 1);

    // Declining leaves the hand empty, and a non-Floodborn play never
    // queues the trigger (CR 6.2's filter).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("blue", p1, "blue-fairy-rewarding-good-deeds")
        .card_in_hand("floodborn", p1, "mulan-reflecting")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("blue"), ChoiceScript::decline()])
        .play_card("floodborn");
    scenario.expect_zone_count(Zone::Hand, p1, 0);

    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("blue", p1, "blue-fairy-rewarding-good-deeds")
        .card_in_hand("storyborn", p1, "tiana-diligent-waitress")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .play_card("storyborn");
    scenario.expect_zone_count(Zone::Hand, p1, 0);
}

/// The Healing representatives remove their printed damage from a chosen
/// character, on play and on activation (CR 6.2, CR 8.9.1).
#[test]
fn healing_representatives_remove_printed_damage() {
    let p1 = PlayerId::new(1);

    // I'M A FAST LEARNER: playing Jasmine removes up to 1 damage from a
    // character of yours (CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_hand("jasmine", p1, "jasmine-heir-of-agrabah")
        .card_in_play("hurt", p1, "tiana-diligent-waitress")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jasmine"), ChoiceScript::cards(&["hurt"])])
        .play_card("jasmine");
    scenario.expect_object_state("hurt", true, false, 1);

    // MAGIC HAIR: exerting Rapunzel removes up to 2 damage (CR 8.9.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("rapunzel", p1, "rapunzel-sunshine")
        .arrange_object("rapunzel", ObjectArrangement::new().ready().dry())
        .card_in_play("hurt", p1, "tiana-diligent-waitress")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .activate_ability("rapunzel", "magic_hair");
    scenario
        .expect_object_state("rapunzel", false, false, 0)
        .expect_object_state("hurt", true, false, 1);
}

/// Binding Contract's FOR ALL ETERNITY exerts the item itself and one of
/// its controller's characters as the cost to exert any chosen character
/// (CR 8.9.1, CR 8.9.2).
#[test]
fn binding_contract_exerts_a_chosen_character_through_its_own_exertion() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("contract", p1, "binding-contract")
        .card_in_play("mine", p1, "tiana-diligent-waitress")
        .card_in_play("opposing", p2, "piglet-very-small-animal")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["opposing"])])
        .activate_ability("contract", "for_all_eternity");

    // The cost exerts the item and the controller's only character; the
    // effect exerts the chosen opposing character (CR 8.9.1, CR 8.9.2).
    scenario
        .expect_object_state("contract", false, false, 0)
        .expect_object_state("mine", false, false, 0)
        .expect_object_state("opposing", false, false, 0);
}

/// Elsa's Challenger +3 adds three strength while challenging, so her
/// challenge deals 6 damage while her printed 3 {S} stands outside it
/// (CR 8.5.1, CR 4.6.7).
#[test]
fn elsa_gloves_off_gains_three_strength_only_while_challenging() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // The challenge soaks exactly printed + bonus into Cobra Bubbles'
    // 9 willpower (CR 8.5.1).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("elsa", p1, "elsa-gloves-off")
        .arrange_object("elsa", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "cobra-bubbles-just-a-social-worker")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior();
    scenario.expect_keyword("elsa", KeywordKind::Challenger, true);
    scenario.expect_characteristic("elsa", Characteristic::Strength, 3);
    scenario.challenge("elsa", "defender");
    scenario.expect_object_state("defender", false, false, 6);

    // Outside the challenge the printed strength stands: Piglet's 2
    // strength leaves Elsa at her printed 3 {S} with 2 damage stuck on
    // (CR 4.6.7).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("elsa", p1, "elsa-gloves-off")
        .arrange_object("elsa", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "piglet-very-small-animal")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .challenge("elsa", "defender");
    scenario
        .expect_in_zone("defender", Zone::Discard, p2)
        .expect_object_state("elsa", false, false, 2)
        .expect_characteristic("elsa", Characteristic::Strength, 3);
}

/// SNAP! BOOM! TWANG! banishes the trap itself as the cost and makes each
/// opponent lose exactly 2 lore (CR 8.9.1, CR 4.2.2).
#[test]
fn ratigans_marvelous_trap_banishes_itself_to_strip_two_lore_from_each_opponent() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("trap", p1, "ratigans-marvelous-trap")
        .lore(p2, 4)
        .active_player(p1)
        .begin_behavior()
        .activate_ability("trap", "snap_boom_twang");
    scenario.expect_in_zone("trap", Zone::Discard, p1).expect_lore(p2, 2).expect_lore(p1, 0);
}

/// Doc's SHARE AND SHARE ALIKE makes the next character play after his
/// quest 1 {I} cheaper; without the quest the full printed cost is paid
/// (CR 4.3.6, CR 6.2).
#[test]
fn doc_leader_of_the_seven_dwarfs_reduces_the_next_character_play_by_one() {
    let p1 = PlayerId::new(1);

    // Questing Doc, then playing the 4-cost dwarf: 3 of the 4 ink are
    // exerted (CR 4.3.6, CR 6.2).
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("doc", p1, "doc-leader-of-the-seven-dwarfs")
        .card_in_hand("dwarf", p1, "bashful-hopeless-romantic")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("doc")])
        .quest("doc")
        .play_card("dwarf");
    assert_eq!(
        scenario.machine().state().resources.exerted_ink.len(),
        3,
        "the reduced play paid 1 {{I}} less than printed"
    );

    // Without the quest the full printed cost is paid.
    let mut scenario = BehaviorScenario::for_set(2);
    scenario
        .card_in_play("doc", p1, "doc-leader-of-the-seven-dwarfs")
        .card_in_hand("dwarf", p1, "bashful-hopeless-romantic")
        .cards_in_inkwell(p1, "eudora-accomplished-seamstress", 4)
        .active_player(p1)
        .begin_behavior()
        .play_card("dwarf");
    assert_eq!(
        scenario.machine().state().resources.exerted_ink.len(),
        4,
        "an unreduced play pays the printed cost"
    );
}
