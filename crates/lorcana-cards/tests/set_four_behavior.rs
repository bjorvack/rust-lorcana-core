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

/// Conditional and count-derived static statics recalculate from current
/// state: a condition holds only while its predicate holds, and counts read
/// the live board and hands (CR 6.4.2, CR 7.2).
#[test]
fn static_conditional_stat_and_count_modifiers_track_state() {
    // Anna – Braving the Storm: +1 {L} while another Hero is in play.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario.card_in_play("anna", P1, "anna-braving-the-storm").begin_behavior();
    scenario.expect_characteristic("anna", Characteristic::Lore, 1);
    scenario.card_in_play("hero", P1, "li-shang-valorous-general");
    scenario.expect_characteristic("anna", Characteristic::Lore, 2);

    // Chi-Fu – Imperial Advisor: +2 {L} while undamaged.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("chi-fu", P1, "chi-fu-imperial-advisor")
        .begin_behavior()
        .expect_characteristic("chi-fu", Characteristic::Lore, 3);
    scenario.arrange_object("chi-fu", ObjectArrangement::new().damage(1));
    scenario.expect_characteristic("chi-fu", Characteristic::Lore, 1);

    // Ariel's Grotto – A Secret Place: +2 {L} while you have 3+ items.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("grotto", P1, "ariels-grotto-a-secret-place")
        .card_in_play("item1", P1, "field-of-ice")
        .card_in_play("item2", P1, "field-of-ice")
        .begin_behavior()
        .expect_characteristic("grotto", Characteristic::Lore, 0);
    scenario.card_in_play("item3", P1, "field-of-ice");
    scenario.expect_characteristic("grotto", Characteristic::Lore, 2);

    // Luisa Madrigal – Rock of the Family: +2 {S} while you have another
    // character in play.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario.card_in_play("luisa", P1, "luisa-madrigal-rock-of-the-family").begin_behavior();
    scenario.expect_characteristic("luisa", Characteristic::Strength, 2);
    scenario.card_in_play("ally", P1, FILLER);
    scenario.expect_characteristic("luisa", Characteristic::Strength, 4);

    // Marshmallow – Terrifying Snowman: +1 {S} for each card in your hand.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("marshmallow", P1, "marshmallow-terrifying-snowman")
        .card_in_hand("h1", P1, FILLER)
        .card_in_hand("h2", P1, FILLER)
        .begin_behavior()
        .expect_characteristic("marshmallow", Characteristic::Strength, 2);

    // Sisu – Emboldened Warrior: +1 {S} for each card in opponents' hands.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("sisu", P1, "sisu-emboldened-warrior")
        .card_in_hand("e1", P2, FILLER)
        .card_in_hand("e2", P2, FILLER)
        .begin_behavior()
        .expect_characteristic("sisu", Characteristic::Strength, 3);

    // Magic Broom – Brigade Commander: +2 {S} for each other Magic Broom.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("commander", P1, "magic-broom-brigade-commander")
        .card_in_play("broom", P1, "magic-broom-lively-sweeper")
        .card_in_play("other", P1, FILLER)
        .begin_behavior()
        .expect_characteristic("commander", Characteristic::Strength, 4);

    // Triton – Champion of Atlantica: opposing characters get -1 {S} for
    // each location you have in play.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("triton", P1, "triton-champion-of-atlantica")
        .card_in_play("loc1", P1, "ariels-grotto-a-secret-place")
        .card_in_play("loc2", P1, "the-wall-border-fortress")
        .card_in_play("opposing", P2, "hercules-beloved-hero")
        .begin_behavior()
        .expect_characteristic("opposing", Characteristic::Strength, 6 - 2);
}

fn place_at(scenario: &mut BehaviorScenario, character: &str, location: &str) {
    let character = scenario.object(character);
    let location = scenario.object(location);
    scenario
        .machine_mut()
        .state_mut()
        .set_character_location(character, location)
        .expect("place the character at the location");
}

fn quoted_ink(scenario: &BehaviorScenario, label: &str) -> (u32, u32) {
    let record = scenario
        .machine()
        .state()
        .payments
        .history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card(label)))
        .unwrap_or_else(|| panic!("payment record for {label}"));
    (record.declared_ink, record.quoted_ink)
}

/// "Enters play with N damage" puts the damage counters on the character as
/// its Play process resolves (CR 5.1, CR 8.8.1).
#[test]
fn characters_entering_play_with_damage_receive_their_printed_damage() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_hand("beast", P1, "beast-wounded")
        .cards_in_inkwell(P1, FILLER, 3)
        .active_player(P1)
        .script([ChoiceScript::bag_from_source("beast")])
        .begin_behavior()
        .play_card("beast")
        .expect_object_state("beast", true, true, 4);

    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_hand("mulan", P1, "mulan-injured-soldier")
        .cards_in_inkwell(P1, FILLER, 1)
        .active_player(P1)
        .script([ChoiceScript::bag_from_source("mulan")])
        .begin_behavior()
        .play_card("mulan")
        .expect_object_state("mulan", true, true, 2);
}

/// Conditional 1-ink reductions apply while their named character is in
/// play and disappear once the condition stops holding (CR 4.3.6).
#[test]
fn named_character_payment_reductions_reduce_ink_while_condition_holds() {
    // Flounder – Collector's Companion costs 1 less with Ariel in play.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_hand("flounder", P1, "flounder-collectors-companion")
        .cards_in_inkwell(P1, FILLER, 3)
        .active_player(P1)
        .begin_behavior()
        .play_card("flounder");
    assert_eq!(quoted_ink(&scenario, "flounder"), (3, 3));

    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("ariel", P1, "ariel-singing-mermaid")
        .card_in_hand("flounder", P1, "flounder-collectors-companion")
        .cards_in_inkwell(P1, FILLER, 3)
        .active_player(P1)
        .begin_behavior()
        .play_card("flounder");
    assert_eq!(quoted_ink(&scenario, "flounder"), (3, 2));

    // Max – Loyal Sheepdog costs 1 less with Prince Eric in play.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("eric", P1, "prince-eric-seafaring-prince")
        .card_in_hand("max", P1, "max-loyal-sheepdog")
        .cards_in_inkwell(P1, FILLER, 3)
        .active_player(P1)
        .begin_behavior()
        .play_card("max");
    assert_eq!(quoted_ink(&scenario, "max"), (3, 2));
}

/// Keyword-grant statics scope to the queried characters and switch off
/// when their condition no longer holds (CR 6.2, CR 8.1.2).
#[test]
fn keyword_grant_statics_scope_to_named_and_classified_characters() {
    // Hera grants Evasive to Hercules, not to everyone. (Her Ward grant to
    // characters named Zeus awaits an encoded Zeus in this set's slice.)
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("hera", P1, "hera-queen-of-the-gods")
        .card_in_play("hercules", P1, "hercules-beloved-hero")
        .card_in_play("other", P1, FILLER)
        .begin_behavior();
    scenario
        .expect_keyword("hercules", KeywordKind::Evasive, true)
        .expect_keyword("other", KeywordKind::Ward, false)
        .expect_keyword("other", KeywordKind::Evasive, false);

    // Peter Pan – Shadow Finder grants Rush to other Evasive characters.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("pan", P1, "peter-pan-shadow-finder")
        .card_in_play("pegasus", P1, "pegasus-flying-steed")
        .card_in_play("other", P1, FILLER)
        .begin_behavior();
    scenario.expect_keyword("pegasus", KeywordKind::Rush, true).expect_keyword(
        "other",
        KeywordKind::Rush,
        false,
    );
}

/// Conditional keyword grants on Prince Eric – Ursula's Groom and Rapunzel –
/// Appreciative Artist turn on only while the named character is in play.
#[test]
fn conditional_self_keyword_grants_require_the_named_character() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("eric", P1, "prince-eric-ursulas-groom")
        .card_in_play("rapunzel", P1, "rapunzel-appreciative-artist")
        .begin_behavior();
    scenario
        .expect_keyword("eric", KeywordKind::Bodyguard, false)
        .expect_keyword("eric", KeywordKind::Resist, false)
        .expect_keyword("rapunzel", KeywordKind::Ward, false);

    scenario.card_in_play("ursula", P1, "ursula-vanessa");
    scenario
        .expect_keyword("eric", KeywordKind::Bodyguard, true)
        .expect_keyword("eric", KeywordKind::Resist, true)
        .expect_keyword("rapunzel", KeywordKind::Ward, false);
    assert_eq!(
        scenario.machine().state().resist_total(scenario.object("eric")).expect("resist total"),
        2,
        "Prince Eric gains Resist +2 while Ursula is in play"
    );
}

/// Panic – Immortal Sidekick stops challenges to your Villain characters
/// while Panic is exerted and Pain is in play (CR 4.6.4.3).
#[test]
fn panic_immortal_sidekick_prevents_challenges_to_villains_while_exerted_with_pain() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("panic", P1, "panic-immortal-sidekick")
        .arrange_object("panic", ObjectArrangement::new().exerted().dry())
        .card_in_play("pain", P1, "pain-immortal-sidekick")
        .card_in_play("villain", P1, "hades-meticulous-plotter")
        .arrange_object("villain", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", P2, "li-shang-valorous-general")
        .arrange_object("challenger", ObjectArrangement::new().dry())
        .active_player(P2)
        .begin_behavior();
    let rejection = scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("challenger"),
        defender: scenario.object("villain"),
    });
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "Villain challenge prevention rejected the declaration, got {rejection:?}"
    );
    // Making Panic ready lifts the restriction.
    scenario.arrange_object("panic", ObjectArrangement::new().ready());
    scenario.challenge("challenger", "villain");
    scenario.expect_object_state("villain", false, false, 3);
}

/// Rajah – Royal Protector keeps low-cost characters from challenging while
/// you have no cards in hand (CR 4.6.4.3).
#[test]
fn rajah_royal_protector_prevents_low_cost_challenges_with_an_empty_hand() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("rajah", P1, "rajah-royal-protector")
        .arrange_object("rajah", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", P2, "agustin-madrigal-clumsy-dad")
        .arrange_object("challenger", ObjectArrangement::new().dry())
        .active_player(P2)
        .begin_behavior();
    let rejection = scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("challenger"),
        defender: scenario.object("rajah"),
    });
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "Rajah's cost restriction rejected the declaration, got {rejection:?}"
    );
    scenario.card_in_hand("card", P1, FILLER).challenge("challenger", "rajah");
    scenario.expect_object_state("rajah", false, false, 2);
}

/// The Wall – Border Fortress protects your other locations from challenges
/// while you have an exerted character here (CR 4.6.4.3, CR 4.6.8).
#[test]
fn the_wall_border_fortress_protects_other_locations_while_exerted_character_is_here() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("wall", P1, "the-wall-border-fortress")
        .card_in_play("other-location", P1, "ariels-grotto-a-secret-place")
        .card_in_play("guard", P1, "agustin-madrigal-clumsy-dad")
        .arrange_object("guard", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", P2, "li-shang-valorous-general")
        .arrange_object("challenger", ObjectArrangement::new().dry())
        .active_player(P2)
        .begin_behavior();
    place_at(&mut scenario, "guard", "wall");
    let rejection = scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("challenger"),
        defender: scenario.object("other-location"),
    });
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "the location challenge prevention rejected the declaration, got {rejection:?}"
    );
    // The Wall itself is not protected.
    scenario.challenge("challenger", "wall");
    scenario.expect_object_state("wall", true, false, 3);
}

/// Ursula – Sea Witch Queen stops every other character from exerting to
/// sing songs (CR 5.4.4.2, CR 6.2).
#[test]
fn ursula_sea_witch_queen_prevents_other_characters_from_singing() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("ursula", P1, "ursula-sea-witch-queen")
        .arrange_object("ursula", ObjectArrangement::new().exerted().dry())
        .card_in_play("singer", P1, "ariel-singing-mermaid")
        .arrange_object("singer", ObjectArrangement::new().ready().dry())
        .card_in_hand("song", P1, "seldom-all-they-seem")
        .active_player(P1)
        .begin_behavior();
    let rejection = scenario.expect_command_rejected(TurnCommand::PlayCard {
        card: scenario.card("song"),
        option: Some(1),
        shift_target: None,
        enter_exerted: false,
    });
    assert!(
        matches!(rejection.kind, RejectionKind::UnpayableCost { .. }),
        "the singing prevention rejected the song, got {rejection:?}"
    );

    // Without Ursula in play the same ready singer can sing the song.
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("singer", P1, "ariel-singing-mermaid")
        .arrange_object("singer", ObjectArrangement::new().ready().dry())
        .card_in_hand("song", P1, "seldom-all-they-seem")
        .active_player(P1)
        .script([ChoiceScript::cards(&["singer"])])
        .begin_behavior()
        .play_card_with("song", Some(1), None);
    scenario.expect_object_state("singer", false, false, 0).expect_in_zone(
        "song",
        Zone::Discard,
        P1,
    );
}

/// Ursula's Garden – Full of the Unfortunate drains opposing lore only
/// while an exerted character of yours is at the location (CR 4.4.2, CR 5.6.6).
#[test]
fn ursulas_garden_reduces_opposing_lore_while_exerted_character_is_here() {
    let mut scenario = BehaviorScenario::for_set(4);
    scenario
        .card_in_play("garden", P1, "ursulas-garden-full-of-the-unfortunate")
        .card_in_play("other-location", P1, "ariels-grotto-a-secret-place")
        .card_in_play("guard", P1, "agustin-madrigal-clumsy-dad")
        .arrange_object("guard", ObjectArrangement::new().exerted().dry())
        .card_in_play("opposing", P2, "hercules-beloved-hero")
        .begin_behavior()
        .expect_characteristic("opposing", Characteristic::Lore, 2);
    place_at(&mut scenario, "guard", "garden");
    scenario.expect_characteristic("opposing", Characteristic::Lore, 1);
    place_at(&mut scenario, "guard", "other-location");
    scenario.expect_characteristic("opposing", Characteristic::Lore, 2);
}
