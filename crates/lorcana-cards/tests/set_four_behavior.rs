//! Set 4 (Ursula's Return) behavior tests over the encoded slice of the
//! committed corpus.
//!
//! The registry loads leniently because the set's encoding campaign is under
//! way: cards whose printed abilities are still `Unencoded` placeholders are
//! tolerated at build time (and excluded from the seated definitions), and
//! each test exercises the card it names through the shared support
//! harness. Verified coverage lives in `cards/sets/set-4-coverage.ron`;
//! every card this file names is referenced from its matrix entry.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::{Characteristic, EventKind};
use lorcana_core::state::{CardInstanceId, PlayerId, Zone};
use lorcana_core::turn::{RejectionKind, TurnCommand};
use support::{BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement};

const FILLER: &str = "agustin-madrigal-clumsy-dad";

const P1: PlayerId = PlayerId::new(1);
const P2: PlayerId = PlayerId::new(2);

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

/// Every vanilla Set 4 character plays for its printed cost, dries on entry,
/// then quests for its printed lore on the following turn (CR 3.2.2.2,
/// CR 4.3.7).
#[test]
fn vanilla_character_representatives_play_and_quest() {
    // (definition, printed cost, printed lore)
    let representatives = [
        ("agustin-madrigal-clumsy-dad", 1, 1),
        ("aladdin-resolute-swordsman", 1, 1),
        ("antonio-madrigal-animal-expert", 3, 1),
        ("arges-the-cyclops", 2, 1),
        ("benja-bold-uniter", 4, 1),
        ("daisy-duck-lovely-lady", 1, 1),
        ("fa-li-mulans-mother", 1, 1),
        ("felix-madrigal-fun-loving-family-man", 3, 2),
        ("gus-champion-of-cheese", 2, 1),
        ("hades-meticulous-plotter", 4, 1),
        ("john-silver-terror-of-the-realm", 8, 3),
        ("khan-beloved-steed", 2, 1),
        ("li-shang-generals-son", 1, 1),
        ("li-shang-imperial-captain", 5, 2),
        ("magic-broom-lively-sweeper", 3, 1),
        ("magical-maid-feather-duster", 2, 2),
        ("mulan-armored-fighter", 4, 1),
        ("nessus-river-guardian", 6, 2),
        ("pain-immortal-sidekick", 3, 2),
        ("pete-rotten-guy", 4, 2),
        ("pico-helpful-toucan", 2, 1),
        ("sisu-wise-friend", 6, 2),
        ("stitch-alien-dancer", 2, 1),
        ("tick-tock-ever-present-pursuer", 6, 1),
        ("tor-florist", 5, 1),
        ("tuk-tuk-curious-partner", 2, 1),
    ];
    for (definition, cost, lore) in representatives {
        let mut scenario = BehaviorScenario::for_set(4);
        scenario
            .card_in_hand("rep", P1, definition)
            .cards_in_inkwell(P1, FILLER, cost)
            .begin_behavior()
            .play_card("rep")
            .expect_in_play("rep", P1)
            .expect_object_state("rep", true, true, 0);
        scenario.end_turn(P1).end_turn(P2);
        scenario.quest("rep").expect_lore(P1, lore).expect_object_state("rep", false, false, 0);
    }
}

/// Keyword-only representatives carry their printed keywords (CR 6.2, CR 8).
#[test]
fn keyword_representatives_carry_their_keywords() {
    let representatives = [
        ("ariel-singing-mermaid", KeywordKind::Singer),
        ("aurora-tranquil-princess", KeywordKind::Ward),
        ("beast-thick-skinned", KeywordKind::Resist),
        ("chien-po-imperial-soldier", KeywordKind::Bodyguard),
        ("hercules-beloved-hero", KeywordKind::Bodyguard),
        ("hercules-beloved-hero", KeywordKind::Resist),
        ("hercules-clumsy-kid", KeywordKind::Rush),
        ("hercules-daring-demigod", KeywordKind::Rush),
        ("luisa-madrigal-magically-strong-one", KeywordKind::Rush),
        ("mirabel-madrigal-prophecy-finder", KeywordKind::Support),
        ("olaf-trusting-companion", KeywordKind::Support),
        ("pegasus-flying-steed", KeywordKind::Evasive),
        ("pegasus-gift-for-hercules", KeywordKind::Evasive),
        ("prince-eric-seafaring-prince", KeywordKind::Bodyguard),
        ("tong-survivor", KeywordKind::Reckless),
        ("ursula-mad-sea-witch", KeywordKind::Challenger),
        ("ursula-vanessa", KeywordKind::Singer),
        ("yao-imperial-soldier", KeywordKind::Challenger),
    ];
    for (definition, keyword) in representatives {
        let mut scenario = BehaviorScenario::for_set(4);
        scenario.card_in_play("rep", P1, definition).begin_behavior();
        scenario.expect_keyword("rep", keyword, true);
    }
}

/// Bodyguard representatives gate challenge declarations on an exerted
/// opponent's turn (CR 8.3.3).
#[test]
fn bodyguard_representatives_gate_the_opposing_challenge() {
    for definition in
        ["chien-po-imperial-soldier", "hercules-beloved-hero", "prince-eric-seafaring-prince"]
    {
        let mut scenario = BehaviorScenario::for_set(4);
        scenario
            .card_in_play("guard", P1, definition)
            .arrange_object("guard", ObjectArrangement::new().exerted())
            .card_in_play("free", P1, "agustin-madrigal-clumsy-dad")
            .arrange_object("free", ObjectArrangement::new().exerted())
            .card_in_play("attacker", P2, "arges-the-cyclops")
            .active_player(P2)
            .begin_behavior();

        let attacker = scenario.object("attacker");
        let free = scenario.object("free");
        let rejection = scenario.expect_command_rejected(TurnCommand::Challenge {
            challenger: attacker,
            defender: free,
        });
        assert!(
            matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
            "the Bodyguard limiter rejected the declaration, got {rejection:?}"
        );

        let guard = scenario.object("guard");
        scenario
            .machine_mut()
            .submit(TurnCommand::Challenge { challenger: attacker, defender: guard })
            .expect("the Bodyguard is a legal defender");
        scenario.pump().expect("challenge resolution");
    }
}

/// Evasive representatives challenge exerted Evasive characters, and Resist
/// reduces dealt damage (CR 8.6.1, CR 8.8.1).
#[test]
fn evasive_and_resist_representatives_resolve_challenges() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("evasive", P1, "pegasus-flying-steed")
        .card_in_play("target", P2, "pegasus-gift-for-hercules")
        .arrange_object("target", ObjectArrangement::new().exerted())
        .active_player(P1)
        .begin_behavior()
        .challenge("evasive", "target");
    scenario.expect_in_zone("target", Zone::Discard, P2);

    // Tuk Tuk's 2 strength is reduced by Beast's Resist +1 to 1 damage.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("resist", P1, "beast-thick-skinned")
        .arrange_object("resist", ObjectArrangement::new().exerted().dry())
        .card_in_play("attacker", P2, "tuk-tuk-curious-partner")
        .arrange_object("attacker", ObjectArrangement::new().dry())
        .active_player(P2)
        .begin_behavior()
        .challenge("attacker", "resist");
    scenario.expect_object_state("resist", false, false, 1);
}

/// Challenger representatives add their bonus while challenging, and Rush
/// representatives can challenge while drying on the turn played
/// (CR 8.2.1, CR 8.9.1).
#[test]
fn challenger_and_rush_representatives_apply_their_bonuses() {
    for definition in ["ursula-mad-sea-witch", "yao-imperial-soldier"] {
        let mut scenario = BehaviorScenario::for_set(4);
        scenario
            .card_in_play("challenger", P1, definition)
            .arrange_object("challenger", ObjectArrangement::new().dry())
            .card_in_play("defender", P2, "agustin-madrigal-clumsy-dad")
            .arrange_object("defender", ObjectArrangement::new().exerted().dry())
            .active_player(P1)
            .begin_behavior()
            .challenge("challenger", "defender");
        scenario.expect_in_zone("defender", Zone::Discard, P2);
    }

    for definition in
        ["hercules-clumsy-kid", "hercules-daring-demigod", "luisa-madrigal-magically-strong-one"]
    {
        let mut scenario = BehaviorScenario::for_set(4);
        scenario
            .card_in_play("rusher", P1, definition)
            .card_in_play("defender", P2, "agustin-madrigal-clumsy-dad")
            .arrange_object("defender", ObjectArrangement::new().exerted().dry())
            .active_player(P1)
            .begin_behavior()
            .challenge("rusher", "defender");
        scenario.expect_in_zone("defender", Zone::Discard, P2);
    }
}

/// Support representatives add their strength to another chosen character
/// when they quest (CR 8.13).
#[test]
fn support_representatives_add_strength_on_quest() {
    for (definition, strength) in
        [("mirabel-madrigal-prophecy-finder", 2), ("olaf-trusting-companion", 1)]
    {
        let mut scenario = BehaviorScenario::for_set(4);
        scenario
            .card_in_play("supporter", P1, definition)
            .arrange_object("supporter", ObjectArrangement::new().dry())
            .card_in_play("ally", P1, "agustin-madrigal-clumsy-dad")
            .arrange_object("ally", ObjectArrangement::new().dry())
            .active_player(P1)
            .begin_behavior()
            .script([
                ChoiceScript::bag_from_source("supporter"),
                ChoiceScript::accept(),
                ChoiceScript::cards(&["ally"]),
            ])
            .quest("supporter")
            .expect_characteristic("ally", Characteristic::Strength, 2 + strength);
    }
}

/// Flotsam & Jetsam – Entangling Eels Shifts for its discard-2 cost onto
/// a character named Flotsam or Jetsam: the dual name satisfies the named
/// requirement through `also_named` even though the printed name differs
/// (CR 8.10.2, CR 8.10.3).
#[test]
fn shift_entangling_eels_covers_a_dual_named_stack_and_pays_its_discard_cost() {
    let mut scenario = BehaviorScenario::for_set(4);
    // The Shift cost plans through the deterministic payment seam, which
    // takes the first candidates in hand order (CR 4.3.2): the two payers
    // are placed before the shifting card so they are the ones discarded.
    scenario
        .card_in_play("base", P1, "flotsam-jetsam-entangling-eels")
        .card_in_hand("pay1", P1, FILLER)
        .card_in_hand("pay2", P1, FILLER)
        .card_in_hand("shift", P1, "flotsam-jetsam-entangling-eels")
        .begin_behavior();
    let target = scenario.object("base");
    scenario.play_card_with("shift", Some(1), Some(target));

    // The shift covered the stack and the discard-2 cost went to the
    // discard (CR 8.10, CR 4.3.2).
    assert_eq!(
        top_instance(&scenario, "base"),
        scenario.card("shift"),
        "the shift covered the stack"
    );
    scenario
        .expect_in_zone("pay1", Zone::Discard, P1)
        .expect_in_zone("pay2", Zone::Discard, P1)
        .expect_not_in_zone("shift", Zone::Hand, P1);

    // A Shift onto a character that is neither named Flotsam nor Jetsam
    // is rejected before any cost is paid (CR 8.10.3).
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("guard", P1, FILLER)
        .card_in_hand("shift", P1, "flotsam-jetsam-entangling-eels")
        .begin_behavior();
    let shift_card = scenario.card("shift");
    let guard = scenario.object("guard");
    let rejection = scenario.expect_command_rejected(TurnCommand::PlayCard {
        card: shift_card,
        option: Some(1),
        shift_target: Some(guard),
        enter_exerted: false,
    });
    assert!(
        matches!(rejection.kind, RejectionKind::UnpayableCost { .. }),
        "the named requirement rejected the shift, got {rejection:?}"
    );
}

/// Li Shang – Valorous General gives your characters with 4 {S} or more
/// +1 {L} for as long as he stays in play (CR 6.2, CR 7.2).
#[test]
fn li_shang_valorous_general_buffs_characters_with_four_or_more_strength() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("general", P1, "li-shang-valorous-general")
        .card_in_play("strong", P1, "john-silver-terror-of-the-realm")
        .card_in_play("weak", P1, FILLER)
        .begin_behavior();
    // John Silver's 8 {S} qualifies; Agustin's 2 {S} and the general's
    // own 3 {S} do not.
    scenario
        .expect_characteristic("strong", Characteristic::Lore, 3 + 1)
        .expect_characteristic("weak", Characteristic::Lore, 1)
        .expect_characteristic("general", Characteristic::Lore, 1);
}

/// Olaf – Carrot Enthusiast gives each of your other characters +{S}
/// equal to his own {S} when he quests (CR 6.2).
#[test]
fn olaf_carrot_enthusiast_gives_other_characters_his_strength_on_quest() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("olaf", P1, "olaf-carrot-enthusiast")
        .arrange_object("olaf", ObjectArrangement::new().dry())
        .card_in_play("ally", P1, FILLER)
        .arrange_object("ally", ObjectArrangement::new().dry())
        .card_in_play("their", P2, FILLER)
        .arrange_object("their", ObjectArrangement::new().dry())
        .active_player(P1)
        .script([ChoiceScript::bag_from_source("olaf")])
        .begin_behavior()
        .quest("olaf");
    // Olaf's 1 {S} reaches your other character only: not himself, and
    // not the opponent's.
    scenario
        .expect_characteristic("ally", Characteristic::Strength, 2 + 1)
        .expect_characteristic("olaf", Characteristic::Strength, 1)
        .expect_characteristic("their", Characteristic::Strength, 2);
}

/// Aladdin – Brave Rescuer may banish a chosen item when he quests
/// (CR 6.2, CR 7.3).
#[test]
fn aladdin_brave_rescuer_banishes_a_chosen_item_on_quest() {
    // Accepting banishes the chosen item.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("aladdin", P1, "aladdin-brave-rescuer")
        .arrange_object("aladdin", ObjectArrangement::new().dry())
        .card_in_play("item", P1, "field-of-ice")
        .active_player(P1)
        .script([
            ChoiceScript::bag_from_source("aladdin"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["item"]),
        ])
        .begin_behavior()
        .quest("aladdin");
    scenario.expect_in_zone("item", Zone::Discard, P1).expect_behavior_event(
        EventExpectation::new().kind(EventKind::Banished).affected(&["item"]),
    );

    // Declining the option leaves the item in play.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("aladdin", P1, "aladdin-brave-rescuer")
        .arrange_object("aladdin", ObjectArrangement::new().dry())
        .card_in_play("item", P1, "field-of-ice")
        .active_player(P1)
        .script([ChoiceScript::bag_from_source("aladdin"), ChoiceScript::decline()])
        .begin_behavior()
        .quest("aladdin");
    scenario.expect_in_play("item", P1);
}

/// Field of Ice gives each character you play Resist +1 until the start
/// of your next turn (CR 6.2, CR 8.8.1).
#[test]
fn field_of_ice_grants_resist_to_played_characters_until_your_next_turn() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("ice", P1, "field-of-ice")
        .card_in_hand("played", P1, FILLER)
        .cards_in_inkwell(P1, FILLER, 1)
        .active_player(P1)
        .script([ChoiceScript::bag_from_source("ice")])
        .begin_behavior()
        .play_card("played");
    // The played character carries the grant while the turn runs.
    scenario.expect_keyword("played", KeywordKind::Resist, true);

    // The grant survives the opponent's turn and lapses once your next
    // turn is under way.
    scenario.end_turn(P1);
    scenario.end_turn(P2);
    scenario.expect_keyword("played", KeywordKind::Resist, false);
}
