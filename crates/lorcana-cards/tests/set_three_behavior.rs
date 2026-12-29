//! Set 3 (Into the Inklands) behavior tests over the committed corpus.
//!
//! The registry loads leniently because the set's encoding campaign is under
//! way: cards whose printed abilities are still `Unencoded` placeholders are
//! tolerated at build time (and excluded from the seated definitions), and
//! each test exercises the card it names through the shared support
//! harness. Verified coverage lives in `cards/sets/set-3-coverage.ron`;
//! every card this file names is referenced from its matrix entry.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::ability::AbilityId;
use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::Characteristic;
use lorcana_core::state::{PlayerId, Zone};
use lorcana_core::turn::{RejectionKind, TurnCommand};
use support::{BehaviorScenario, ChoiceScript, ObjectArrangement};

const FILLER: &str = "billy-bones-keeper-of-the-map";

fn p1() -> PlayerId {
    PlayerId::new(1)
}

fn p2() -> PlayerId {
    PlayerId::new(2)
}

/// Places a character at a location through the state the move action
/// records (CR 4.7.4), for arranging "while here" contexts without the
/// payment path.
fn place_at(scenario: &mut BehaviorScenario, character: &str, location: &str) {
    let character = scenario.object(character);
    let location = scenario.object(location);
    scenario
        .machine_mut()
        .state_mut()
        .set_character_location(character, location)
        .expect("place the character at the location");
}

fn at_location(scenario: &BehaviorScenario, character: &str) -> bool {
    scenario
        .machine()
        .state()
        .objects
        .get(&scenario.object(character))
        .expect("object")
        .at_location
        .is_some()
}

// ---------------------------------------------------------------- vanilla

/// The printed statistics stand, questing exerts and gains the printed
/// lore, and the readied step wakes the character next turn (CR 4.4.2,
/// CR 3.2.1.1, CR 4.3.7).
#[test]
fn vanilla_character_representatives_play_quest_across_the_turn_boundary() {
    // (definition, strength, willpower, lore, ink cost)
    let representatives = [
        ("billy-bones-keeper-of-the-map", 6, 5, 1, 5),
        ("chief-tui-proud-of-motunui", 3, 4, 2, 4),
        ("genie-cramped-in-the-lamp", 2, 2, 2, 2),
        ("jim-hawkins-thrill-seeker", 3, 2, 1, 2),
        ("kida-atlantean", 2, 2, 1, 1),
        ("king-louie-bandleader", 7, 7, 3, 7),
        ("magica-de-spell-ambitious-witch", 2, 3, 1, 2),
        ("milo-thatch-clever-cartographer", 2, 2, 1, 1),
        ("mr-snoops-inept-businessman", 4, 8, 2, 6),
        ("mufasa-champion-of-the-pride-lands", 3, 10, 3, 7),
        ("nala-fierce-friend", 2, 4, 2, 3),
        ("nutsy-vulture-henchman", 2, 3, 1, 2),
        ("orville-ace-pilot", 1, 4, 1, 2),
        ("pluto-mickeys-clever-friend", 3, 4, 1, 3),
        ("robin-hood-beloved-outlaw", 2, 2, 1, 1),
        ("robin-hood-daydreamer", 4, 5, 4, 6),
        ("simba-scrappy-cub", 1, 1, 3, 2),
        ("starkey-devious-pirate", 6, 6, 3, 7),
        ("the-firebird-force-of-destruction", 6, 2, 1, 4),
        ("the-queen-hateful-rival", 4, 3, 1, 3),
        ("webby-vanderquack-enthusiastic-duck", 3, 4, 1, 3),
        ("wendy-darling-talented-sailor", 1, 3, 2, 2),
    ];
    for (definition, strength, willpower, lore, cost) in representatives {
        let p1 = p1();
        let p2 = p2();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_hand("rep", p1, definition)
            .cards_in_inkwell(p1, FILLER, cost)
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
/// attacker's strength, banishes at willpower, and otherwise sticks as
/// damage on both sides (CR 4.6.6).
#[test]
fn vanilla_character_representatives_challenge_exerted_defenders() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("attacker", p1, "billy-bones-keeper-of-the-map")
        .card_in_play("defender", p2, "wendy-darling-talented-sailor")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .challenge("attacker", "defender");

    // 6 damage into 3 willpower banishes the defender.
    scenario.expect_in_zone("defender", Zone::Discard, p2);

    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("attacker", p1, "the-queen-hateful-rival")
        .card_in_play("defender", p2, "mufasa-champion-of-the-pride-lands")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .challenge("attacker", "defender");

    // 4 damage sticks on the 10-willpower defender; the defender's 3
    // strength meets the attacker's 3 willpower and banishes her.
    scenario
        .expect_in_play("defender", p2)
        .expect_object_state("defender", false, false, 4)
        .expect_in_zone("attacker", Zone::Discard, p1);
}

/// Vanilla locations enter play without drying, take characters for their
/// move cost, and gain their lore at the controller's Set step (CR 5.6,
/// CR 4.7, CR 3.2.2.2).
#[test]
fn vanilla_location_representatives_enter_play_gain_lore_and_take_characters() {
    let p1 = p1();
    let p2 = p2();
    // (definition, lore)
    let locations = [
        ("agrabah-marketplace", 2),
        ("de-vil-manor-cruellas-estate", 1),
        ("forbidden-mountain-maleficents-castle", 1),
        ("mcduck-manor-scrooges-mansion", 2),
        ("never-land-mermaid-lagoon", 1),
        ("nottingham-prince-johns-castle", 1),
    ];
    for (definition, lore) in locations {
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_play("rep", p1, "robin-hood-beloved-outlaw")
            .card_in_play("loc", p1, definition)
            .cards_in_inkwell(p1, FILLER, 9)
            .active_player(p1)
            .begin_behavior();

        let location = scenario.object("loc");
        let state = scenario.machine().state().objects.get(&location).expect("location object");
        assert!(state.is_in_play(), "the location entered the Play zone");
        assert!(!state.drying, "CR 5.1.2.3: a location never dries");

        let character = scenario.object("rep");
        scenario
            .machine_mut()
            .submit(TurnCommand::MoveCharacterToLocation { character, location })
            .expect("move the character for its printed move cost");
        scenario.pump().expect("move resolution");
        assert!(at_location(&scenario, "rep"), "CR 4.7.4: the character is at the location");

        // The location's lore joins the controller's Set step after the
        // round trip (CR 3.2.2.2, CR 5.6.5).
        scenario.end_turn(p1).end_turn(p2);
        scenario.expect_lore(p1, u32::try_from(lore).expect("location lore"));
    }
}

// ---------------------------------------------------------------- keywords

/// The keyword-only representatives carry their printed keywords (CR 6.2,
/// CR 8).
#[test]
fn keyword_representatives_carry_their_keywords() {
    // (definition, keyword)
    let representatives = [
        ("della-duck-unstoppable-mom", KeywordKind::Reckless),
        ("dewey-showy-nephew", KeywordKind::Support),
        ("don-karnage-prince-of-pirates", KeywordKind::Evasive),
        ("eeyore-overstuffed-donkey", KeywordKind::Resist),
        ("helga-sinclair-right-hand-woman", KeywordKind::Challenger),
        ("iago-pretty-polly", KeywordKind::Evasive),
        ("joshua-sweet-the-doctor", KeywordKind::Bodyguard),
        ("kida-royal-warrior", KeywordKind::Bodyguard),
        ("kit-cloudkicker-navigator", KeywordKind::Shift),
        ("kit-cloudkicker-spunky-bear-cub", KeywordKind::Ward),
        ("lena-sabrewing-rebellious-teenager", KeywordKind::Rush),
        ("louie-chill-nephew", KeywordKind::Support),
        ("miss-bianca-rescue-aid-society-agent", KeywordKind::Singer),
        ("moana-undeterred-voyager", KeywordKind::Evasive),
        ("nani-protective-sister", KeywordKind::Bodyguard),
        ("rolly-hungry-pup", KeywordKind::Support),
        ("sir-hiss-aggravating-asp", KeywordKind::Evasive),
        ("skippy-energetic-rabbit", KeywordKind::Ward),
        ("stitch-little-rocket", KeywordKind::Rush),
        ("wendy-darling-authority-on-peter-pan", KeywordKind::Ward),
    ];
    for (definition, keyword) in representatives {
        let p1 = p1();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario.card_in_play("rep", p1, definition).begin_behavior();
        scenario.expect_keyword("rep", keyword, true);
    }
}

/// Support representatives add their strength to another chosen character
/// when they quest (CR 8.13).
#[test]
fn support_representatives_add_strength_to_another_character_on_quest() {
    let supporters =
        [("dewey-showy-nephew", 2), ("louie-chill-nephew", 3), ("rolly-hungry-pup", 3)];
    for (definition, strength) in supporters {
        let p1 = p1();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_play("supporter", p1, definition)
            .card_in_play("ally", p1, "robin-hood-beloved-outlaw")
            .active_player(p1)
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

/// Bodyguard representatives gate the opposing challenge declaration: an
/// able Bodyguard in play forces the first target (CR 8.3.3).
#[test]
fn bodyguard_representatives_gate_the_opposing_challenge() {
    let bodyguards = ["joshua-sweet-the-doctor", "kida-royal-warrior", "nani-protective-sister"];
    for definition in bodyguards {
        let p1 = p1();
        let p2 = p2();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_play("guard", p1, definition)
            .arrange_object("guard", ObjectArrangement::new().exerted())
            .card_in_play("free", p1, "robin-hood-beloved-outlaw")
            .arrange_object("free", ObjectArrangement::new().exerted())
            .card_in_play("attacker", p2, "the-queen-hateful-rival")
            .active_player(p2)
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

        // Challenging the Bodyguard itself is legal.
        let guard = scenario.object("guard");
        scenario
            .machine_mut()
            .submit(TurnCommand::Challenge { challenger: attacker, defender: guard })
            .expect("the Bodyguard is a legal defender");
        scenario.pump().expect("challenge resolution");
    }
}

/// Evasive representatives challenge ready characters (CR 8.6.1).
#[test]
fn evasive_representatives_challenge_evasive_defenders() {
    let pairs = [
        ("don-karnage-prince-of-pirates", "iago-pretty-polly"),
        ("moana-undeterred-voyager", "sir-hiss-aggravating-asp"),
    ];
    for (attacker_definition, defender_definition) in pairs {
        let p1 = p1();
        let p2 = p2();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_play("evasive", p1, attacker_definition)
            .card_in_play("target", p2, defender_definition)
            .arrange_object("target", ObjectArrangement::new().exerted())
            .active_player(p1)
            .begin_behavior();

        // An exerted Evasive defender is challengeable only by an Evasive
        // character (CR 8.6.1).
        let attacker = scenario.object("evasive");
        let target = scenario.object("target");
        scenario
            .machine_mut()
            .submit(TurnCommand::Challenge { challenger: attacker, defender: target })
            .expect("Evasive challenges an Evasive character");
        scenario.pump().expect("challenge resolution");
    }
}

/// Resist reduces dealt damage, flooring at zero counters while the deal
/// still records (CR 8.8.1, CR 8.8.2).
#[test]
fn resist_representative_reduces_dealt_damage() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("resist", p1, "eeyore-overstuffed-donkey")
        .card_in_play("attacker", p2, "orville-ace-pilot")
        .arrange_object("resist", ObjectArrangement::new().exerted())
        .active_player(p2)
        .begin_behavior()
        .challenge("attacker", "resist");

    // The 1-strength deal is fully reduced: still a deal, zero counters.
    scenario.expect_object_state("resist", false, false, 0);
}

/// Reckless representatives cannot quest (CR 8.7.2).
#[test]
fn reckless_representative_cannot_quest() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("rep", p1, "della-duck-unstoppable-mom")
        .active_player(p1)
        .begin_behavior();

    let rep = scenario.object("rep");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: rep });
    assert!(
        matches!(rejection.kind, RejectionKind::CharacterNotAvailable { .. }),
        "Reckless prevents questing, got {rejection:?}"
    );
}

/// Challenger representatives add their value to the challenge damage they
/// declare (CR 8.5.1).
#[test]
fn challenger_representative_adds_challenge_damage() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("challenger", p1, "helga-sinclair-right-hand-woman")
        .card_in_play("defender", p2, "simba-scrappy-cub")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .challenge("challenger", "defender");

    // 3 {S} + Challenger +2 banishes the 1-willpower defender.
    scenario.expect_in_zone("defender", Zone::Discard, p2);
}

/// Rush representatives challenge the turn they are played, overriding the
/// drying restriction (CR 8.9.1).
#[test]
fn rush_representatives_challenge_the_turn_they_are_played() {
    let rushers = ["lena-sabrewing-rebellious-teenager", "stitch-little-rocket"];
    for definition in rushers {
        let p1 = p1();
        let p2 = p2();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_play("defender", p2, "simba-scrappy-cub")
            .arrange_object("defender", ObjectArrangement::new().exerted())
            .card_in_hand("rusher", p1, definition)
            .cards_in_inkwell(p1, FILLER, 9)
            .active_player(p1)
            .begin_behavior()
            .play_card("rusher")
            .challenge("rusher", "defender");

        // The 4/3 strength banishes the 3-willpower defender.
        scenario.expect_in_zone("defender", Zone::Discard, p2);
    }
}

// ---------------------------------------------------------------- actions

/// Distract softens a chosen character this turn and draws a card (the
/// encoded action effect, CR 6.1.2 ordering).
#[test]
fn distract_softens_a_character_and_draws() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("victim", p2, "robin-hood-beloved-outlaw")
        .card_in_hand("action", p1, "distract")
        .cards_in_inkwell(p1, FILLER, 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("action")
        .expect_characteristic("victim", Characteristic::Strength, 0)
        .expect_zone_count(Zone::Hand, p1, 1);
}

/// Heal removes up to three damage and draws (the encoded action effect;
/// the removal takes the whole allowed amount without an amount choice).
#[test]
fn heal_what_has_been_hurt_removes_damage_and_draws() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("hurt", p1, "robin-hood-beloved-outlaw")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .card_in_hand("action", p1, "heal-what-has-been-hurt")
        .cards_in_inkwell(p1, FILLER, 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .play_card("action")
        .expect_object_state("hurt", true, false, 0)
        .expect_zone_count(Zone::Hand, p1, 1);
}

/// Last Ditch Effort exerts an opposing character and arms a challenger
/// with Challenger +2 this turn (the encoded action effect).
#[test]
fn last_ditch_effort_exerts_an_opponent_and_arms_a_challenger() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("opposing", p2, "robin-hood-beloved-outlaw")
        .card_in_play("yours", p1, "robin-hood-daydreamer")
        .card_in_hand("action", p1, "last-ditch-effort")
        .cards_in_inkwell(p1, FILLER, 3)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["opposing"]), ChoiceScript::cards(&["yours"])])
        .play_card("action")
        .expect_object_state("opposing", false, false, 0)
        .expect_keyword("yours", KeywordKind::Challenger, true);

    // The armed 4 {S} + 2 challenge banishes the 2-willpower defender
    // (CR 8.5.1, CR 4.6.6).
    let attacker = scenario.object("yours");
    let defender = scenario.object("opposing");
    scenario
        .machine_mut()
        .submit(TurnCommand::Challenge { challenger: attacker, defender })
        .expect("the armed challenge is legal");
    scenario.pump().expect("challenge resolution");
    scenario.expect_in_zone("opposing", Zone::Discard, p2);
}

/// Strike a Good Match draws two then discards one (the encoded action
/// effect with its ", then" ordering, CR 6.1.2).
#[test]
fn strike_a_good_match_draws_then_discards() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_hand("action", p1, "strike-a-good-match")
        .card_in_deck("first", p1, "distract")
        .card_in_deck("second", p1, "bosss-orders")
        .cards_in_inkwell(p1, FILLER, 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["first"])])
        .play_card("action");

    // Two draws, then one discard: the hand holds the remaining draw.
    scenario
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_zone("first", Zone::Discard, p1)
        .expect_in_zone("second", Zone::Hand, p1);
}

/// Boss's Orders arms a chosen character with Support this turn (the
/// encoded action effect).
#[test]
fn bosss_orders_grants_support_to_a_chosen_character() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("chosen", p1, "robin-hood-beloved-outlaw")
        .card_in_hand("action", p1, "bosss-orders")
        .cards_in_inkwell(p1, FILLER, 1)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["chosen"])])
        .play_card("action")
        .expect_keyword("chosen", KeywordKind::Support, true);
}

// -------------------------------------------------------------- triggered

/// Baloo's banishment gains his controller 2 lore through the banishment
/// provenance scan (CR 1.8.1.4, CR 6.2).
#[test]
fn baloo_von_bruinwald_gains_lore_when_banished() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("baloo", p1, "baloo-von-bruinwald-xiii")
        .card_in_play("attacker", p2, "the-firebird-force-of-destruction")
        .arrange_object("baloo", ObjectArrangement::new().exerted())
        .active_player(p2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("baloo")])
        .challenge("attacker", "baloo");

    // The 6-strength hit banishes the 3-willpower Baloo; LET'S MAKE LIKE A
    // TREE queues from the banished card's snapshot and gains 2 lore.
    scenario.expect_in_zone("baloo", Zone::Discard, p1).expect_lore(p1, 2);
}

/// Kakamora steals a lore from each opponent when played (the encoded
/// play trigger, firing on its own play).
#[test]
fn kakamora_menacing_sailor_steals_lore_when_played() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_hand("kakamora", p1, "kakamora-menacing-sailor")
        .cards_in_inkwell(p1, FILLER, 9)
        .lore(p2, 2)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("kakamora")])
        .play_card("kakamora");

    // YOU'RE ALL CAPTURED: each opponent loses 1 lore (CR 6.1.2).
    scenario.expect_lore(p2, 1);
}

/// Madame Medusa banishes a small opposing character when played (the
/// encoded play trigger with its strength filter).
#[test]
fn madame_medusa_banishes_a_small_opposing_character_when_played() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("victim", p2, "simba-scrappy-cub")
        .card_in_play("big", p2, "mufasa-champion-of-the-pride-lands")
        .card_in_hand("medusa", p1, "madame-medusa-the-boss")
        .cards_in_inkwell(p1, FILLER, 9)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("medusa"), ChoiceScript::cards(&["victim"])])
        .play_card("medusa");

    // The 1-strength Simba matches "3 {S} or less"; the 3-strength Mufasa
    // does not and survives.
    scenario.expect_in_zone("victim", Zone::Discard, p2).expect_in_play("big", p2);
}

/// Maid Marian softens a chosen character this turn when played (the
/// encoded play trigger).
#[test]
fn maid_marian_softens_a_chosen_character_when_played() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("victim", p2, "robin-hood-beloved-outlaw")
        .card_in_hand("marian", p1, "maid-marian-delightful-dreamer")
        .cards_in_inkwell(p1, FILLER, 9)
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("marian"), ChoiceScript::cards(&["victim"])])
        .play_card("marian")
        .expect_characteristic("victim", Characteristic::Strength, 0);
}

/// Kit Cloudkicker returns a small opposing character to hand when played
/// (the encoded play trigger with its strength filter).
#[test]
fn kit_cloudkicker_tough_guy_returns_a_small_opposing_character_when_played() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("small", p2, "kida-atlantean")
        .card_in_play("big", p2, "mr-snoops-inept-businessman")
        .card_in_hand("kit", p1, "kit-cloudkicker-tough-guy")
        .cards_in_inkwell(p1, FILLER, 9)
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("kit"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["small"]),
        ])
        .play_card("kit");

    // The 2-strength Kida matches "2 {S} or less" and returns to her
    // player's hand; the 4-strength Snoops does not.
    scenario.expect_in_zone("small", Zone::Hand, p2).expect_in_play("big", p2);
}

/// Helga's quest damage needs a damaged target and is optional (the
/// encoded quest trigger).
#[test]
fn helga_sinclair_femme_fatale_deals_damage_on_quest_to_a_damaged_character() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("helga", p1, "helga-sinclair-femme-fatale")
        .card_in_play("hurt", p2, "robin-hood-beloved-outlaw")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("helga"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["hurt"]),
        ])
        .quest("helga");

    // The 3 damage meets the 2-willpower hurt character and banishes it.
    scenario.expect_in_zone("hurt", Zone::Discard, p2);
}

/// Cursed Merfolk makes the challenging player discard when challenged
/// (the encoded challenge-declaration trigger, CR 4.6.4).
#[test]
fn cursed_merfolk_makes_the_challengers_player_discard_when_challenged() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("merfolk", p1, "cursed-merfolk-ursulas-handiwork")
        .card_in_play("attacker", p2, "the-queen-hateful-rival")
        .arrange_object("merfolk", ObjectArrangement::new().exerted())
        .card_in_hand("p2card", p2, "distract")
        .active_player(p2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("merfolk"), ChoiceScript::cards(&["p2card"])])
        .challenge("attacker", "merfolk");

    // The challenging player's hand empties into the discard.
    scenario.expect_zone_count(Zone::Hand, p2, 0).expect_in_zone("p2card", Zone::Discard, p2);
}

/// Prince Eric acts from the banished state: his own banishment queues his
/// ability through the event provenance, and it banishes a chosen
/// character (CR 7.1.6, CR 6.2).
#[test]
fn prince_eric_banishes_a_chosen_character_when_banished() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("eric", p1, "prince-eric-expert-helmsman")
        .card_in_play("victim", p2, "simba-scrappy-cub")
        .card_in_play("attacker", p2, "the-firebird-force-of-destruction")
        .arrange_object("eric", ObjectArrangement::new().exerted())
        .active_player(p2)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("eric"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .challenge("attacker", "eric");

    // The 6-strength hit banishes Eric (4 willpower) and his ability
    // banishes the 1-willpower victim.
    scenario.expect_in_zone("eric", Zone::Discard, p1).expect_in_zone("victim", Zone::Discard, p2);
}

/// Pyros readies a chosen character after a banishing challenge on his own
/// turn (the encoded banish-in-challenge trigger with its intervening
/// turn condition).
#[test]
fn pyros_lava_titan_readies_a_chosen_character_after_a_banishing_challenge() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("pyros", p1, "pyros-lava-titan")
        .card_in_play("ally", p1, "robin-hood-beloved-outlaw")
        .arrange_object("ally", ObjectArrangement::new().exerted())
        .card_in_play("victim", p2, "simba-scrappy-cub")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("pyros"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["ally"]),
        ])
        .challenge("pyros", "victim");

    // The 6-strength banish resolves, then READINESS TO BURN readies the
    // exerted ally (CR 4.6.6, CR 6.2).
    scenario
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_object_state("ally", true, false, 0);
}

/// Robin Hood gains 2 lore after a banishing challenge on his own turn
/// (the choiceless encoded banish-in-challenge trigger).
#[test]
fn robin_hood_champion_of_sherwood_gains_lore_after_a_banishing_challenge() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("robin", p1, "robin-hood-champion-of-sherwood")
        .card_in_play("victim", p2, "simba-scrappy-cub")
        .arrange_object("victim", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("robin")])
        .challenge("robin", "victim");

    // OH I'LL HAVE MY FUN: the 4-strength banish resolves and the ability
    // gains 2 lore without a choice.
    scenario.expect_in_zone("victim", Zone::Discard, p2).expect_lore(p1, 2);
}

/// Ariel's song watch grants Evasive to a chosen character until the start
/// of the controller's next turn (the encoded play trigger with its song
/// filter), exercised through an encoded set-3 song.
#[test]
fn ariel_adventurous_collector_grants_evasive_when_a_song_is_played() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("ariel", p1, "ariel-adventurous-collector")
        .card_in_play("ally", p1, "robin-hood-beloved-outlaw")
        .card_in_play("opposing", p2, "simba-scrappy-cub")
        .card_in_hand("song", p1, "strike-a-good-match")
        .card_in_deck("first", p1, "distract")
        .card_in_deck("second", p1, "bosss-orders")
        .cards_in_inkwell(p1, FILLER, 9)
        .active_player(p1)
        .begin_behavior()
        .script([
            // The song's own draw-then-discard resolves first, then Ariel's
            // trigger bag (CR 4.3.5, CR 3.3.2.1).
            ChoiceScript::cards(&["first"]),
            ChoiceScript::bag_from_source("ariel"),
            ChoiceScript::cards(&["ally"]),
        ])
        .play_card("song");

    // A SING-ALONG: the played card is a song (the trigger's kind filter),
    // the choice arms the ally with Evasive, and the opponent's board gains
    // nothing.
    scenario.expect_keyword("ally", KeywordKind::Evasive, true).expect_keyword(
        "opposing",
        KeywordKind::Evasive,
        false,
    );
}

/// Thaddeus quests for damage only while at a location (the encoded quest
/// trigger with its location condition, CR 4.4.2, CR 5.6.6).
#[test]
fn thaddeus_quests_for_damage_only_while_at_a_location() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("klang", p1, "thaddeus-e-klang-metallic-leader")
        .card_in_play("loc", p1, "agrabah-marketplace")
        .card_in_play("victim", p2, "robin-hood-beloved-outlaw")
        .active_player(p1)
        .begin_behavior();

    // Away from a location the trigger's condition never holds.
    scenario.quest("klang").expect_object_state("victim", true, false, 0);

    // At the location the quest queues the optional damage.
    scenario.end_turn(p1).end_turn(p2);
    place_at(&mut scenario, "klang", "loc");
    scenario
        .script([
            ChoiceScript::bag_from_source("klang"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .quest("klang")
        .expect_object_state("victim", true, false, 1);
}

/// Huey's printed trigger draws 3 only while both named brothers are in
/// play. His Support keyword synthesizes a second `CharacterQuested` trigger
/// from the same source, and the bag-source matchers require exactly one
/// entry per source, so the dual-trigger behavior is proven here with the
/// queue-ordered script: the printed trigger (THREE NEPHEWS) precedes the
/// generated Support entry, which the script declines (CR 8.13).
#[test]
fn huey_draws_three_when_dewey_and_louie_are_in_play() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("huey", p1, "huey-savvy-nephew")
        .card_in_play("dewey", p1, "dewey-showy-nephew")
        .card_in_play("louie", p1, "louie-chill-nephew")
        .active_player(p1)
        .begin_behavior()
        .script([
            ChoiceScript::FirstBag,
            ChoiceScript::accept(),
            ChoiceScript::FirstBag,
            ChoiceScript::decline(),
        ])
        .quest("huey");

    // The opening hand normalizes into the deck, so the printed trigger's
    // 3-card draw is the whole hand.
    scenario.expect_zone_count(Zone::Hand, p1, 3);
}

/// Lucky's Puppy Love counts other characters: with four in play, questing
/// Lucky gives every other character +1 lore for the turn. The intervening
/// "if" gates the trigger's effect and the modifier's `AllMatching` target
/// needs no choice, so the script is the single bag entry (CR 8.13).
#[test]
fn lucky_puppy_love_gives_other_characters_plus_one_lore_when_four_are_in_play() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("lucky", p1, "lucky-the-15th-puppy")
        .card_in_play("robin", p1, "robin-hood-beloved-outlaw")
        .card_in_play("kida", p1, "kida-atlantean")
        .card_in_play("simba", p1, "simba-scrappy-cub")
        .card_in_play("orville", p1, "orville-ace-pilot")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("lucky")])
        .quest("lucky");

    // Robin prints 1 lore; the trigger lifts her to 2 this turn.
    scenario.expect_characteristic("robin", Characteristic::Lore, 2);
}

/// Jafar's I AM YOUR MASTER NOW reorders the deck's top two: the chosen
/// card lands on top and the other on the bottom, both staying in the
/// deck. The closed scenario vocabulary asserts zones but never deck
/// positions, so the split is proven here with an exact deck-order
/// assertion: the deck zone's Vec end is the deck's top, so the chosen
/// card must be the last element and the rest the first (CR 7.3).
#[test]
fn jafar_lamp_thief_puts_the_chosen_card_on_top_and_the_other_on_the_bottom() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_hand("jafar", p1, "jafar-lamp-thief")
        .cards_in_inkwell(p1, FILLER, 3)
        .card_in_deck("deep", p1, "simba-scrappy-cub")
        .card_in_deck("mid", p1, "robin-hood-beloved-outlaw")
        .card_in_deck("crown", p1, "kida-atlantean")
        .active_player(p1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jafar"), ChoiceScript::cards(&["mid"])])
        .play_card("jafar");

    // The looked-at top two were crown (top) and mid; choosing mid puts
    // it on top and the rest (crown) on the bottom, with deep untouched
    // in between. A no-op encoding fails both ends: crown would still
    // be the top and the normalized opening hand the bottom.
    let deck =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1).expect("deck contents");
    assert_eq!(deck.last(), Some(&scenario.card("mid")));
    assert_eq!(deck.first(), Some(&scenario.card("crown")));
    assert!(deck.contains(&scenario.card("deep")));
}

// ---------------------------------------------------------------- statics

/// The "during your turn" Evasive statics apply only while the source's
/// controller is the active player (CR 1.2.2's continuous condition).
#[test]
fn evasive_during_your_turn_statics_turn_off_on_the_opponents_turn() {
    let sources = [
        "captain-amelia-first-in-command",
        "flintheart-glomgold-lone-cheater",
        "little-john-robins-pal",
    ];
    for definition in sources {
        let p1 = p1();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_play("rep", p1, definition)
            .active_player(p1)
            .begin_behavior()
            .expect_keyword("rep", KeywordKind::Evasive, true);

        scenario.end_turn(p1);
        scenario.expect_keyword("rep", KeywordKind::Evasive, false);
    }
}

/// The "while at a location" strength statics apply exactly while the
/// character is at the location (CR 5.6.6, the location relation).
#[test]
fn at_location_strength_statics_apply_only_while_at_the_location() {
    let sources = [("milo-thatch-spirited-scholar", 2), ("minnie-mouse-funky-spelunker", 0)];
    for (definition, strength) in sources {
        let p1 = p1();
        let mut scenario = BehaviorScenario::for_set(3);
        scenario
            .card_in_play("rep", p1, definition)
            .card_in_play("loc", p1, "agrabah-marketplace")
            .active_player(p1)
            .begin_behavior()
            .expect_characteristic("rep", Characteristic::Strength, strength);

        place_at(&mut scenario, "rep", "loc");
        scenario.expect_characteristic("rep", Characteristic::Strength, strength + 2);
    }
}

/// Zazu's at-location lore static raises his quest lore by one (the
/// modified characteristic feeds the quest, CR 4.4.2).
#[test]
fn zazu_gains_lore_while_at_a_location() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("zazu", p1, "zazu-steward-of-the-pride-lands")
        .card_in_play("loc", p1, "agrabah-marketplace")
        .active_player(p1)
        .begin_behavior();

    place_at(&mut scenario, "zazu", "loc");
    scenario.quest("zazu").expect_lore(p1, 2);
}

/// Stitch's at-location Ward static arms him against opponent choices only
/// while he is at the location (CR 8.15.2).
#[test]
fn stitch_covert_agent_gains_ward_while_at_a_location() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("stitch", p1, "stitch-covert-agent")
        .card_in_play("loc", p1, "agrabah-marketplace")
        .active_player(p1)
        .begin_behavior()
        .expect_keyword("stitch", KeywordKind::Ward, false);

    place_at(&mut scenario, "stitch", "loc");
    scenario.expect_keyword("stitch", KeywordKind::Ward, true);
}

// ------------------------------------------------------ location statics

/// Tiana's Palace protects every character here from challenges, either
/// side's (the encoded `PreventChallenge` static, CR 4.6.4.3).
#[test]
fn tianas_palace_protects_characters_here_from_challenges() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("palace", p1, "tianas-palace-jazz-restaurant")
        .card_in_play("guest", p1, "robin-hood-beloved-outlaw")
        .card_in_play("attacker", p2, "the-queen-hateful-rival")
        .active_player(p2)
        .begin_behavior();

    place_at(&mut scenario, "guest", "palace");
    let attacker = scenario.object("attacker");
    let guest = scenario.object("guest");
    let rejection = scenario
        .expect_command_rejected(TurnCommand::Challenge { challenger: attacker, defender: guest });
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "the protection rejected the declaration, got {rejection:?}"
    );
}

/// Maui's Place of Exile grants Resist +1 to characters here, reducing a
/// dealt deal (the encoded keyword-grant static, CR 8.8).
#[test]
fn mauis_place_of_exile_grants_resist_while_here() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("island", p1, "mauis-place-of-exile-hidden-island")
        .card_in_play("guest", p1, "robin-hood-beloved-outlaw")
        .card_in_play("attacker", p2, "orville-ace-pilot")
        .arrange_object("guest", ObjectArrangement::new().exerted())
        .active_player(p2)
        .begin_behavior();

    place_at(&mut scenario, "guest", "island");
    let attacker = scenario.object("attacker");
    let guest = scenario.object("guest");
    scenario
        .machine_mut()
        .submit(TurnCommand::Challenge { challenger: attacker, defender: guest })
        .expect("the challenge is legal");
    scenario.pump().expect("challenge resolution");

    // The 1-strength deal is fully reduced by the granted Resist: still a
    // deal, zero counters (CR 8.8.2).
    scenario.expect_object_state("guest", false, false, 0);
}

/// On Your Feet! Now! readies every friendly character, deals each 1
/// damage, and bars them from questing for the rest of the turn — the
/// rejected-command seam the declarative scenario runner cannot express
/// (CR 4.5.1.2, CR 1.2.2).
#[test]
fn on_your_feet_now_readies_damages_and_bars_questing_for_the_turn() {
    let p1 = p1();
    let p2 = p2();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_hand("action", p1, "on-your-feet-now")
        .cards_in_inkwell(p1, FILLER, 4)
        .card_in_play("sleeper", p1, "robin-hood-beloved-outlaw")
        .arrange_object("sleeper", ObjectArrangement::new().exerted().dry())
        .card_in_play("mate", p1, "webby-vanderquack-enthusiastic-duck")
        .card_in_play("enemy", p2, "the-queen-hateful-rival")
        .active_player(p1)
        .begin_behavior()
        .play_card("action")
        .expect_object_state("sleeper", true, false, 1)
        .expect_object_state("mate", true, false, 1)
        .expect_object_state("enemy", true, false, 0);

    // The readied characters cannot quest for the rest of this turn.
    let sleeper = scenario.object("sleeper");
    let mate = scenario.object("mate");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: sleeper });
    assert!(
        matches!(
            &rejection.kind,
            RejectionKind::CharacterNotAvailable { reason } if reason.contains("prevention")
        ),
        "the CanQuest ban rejected the quest, got {rejection:?}"
    );
    scenario.expect_command_rejected(TurnCommand::Quest { object: mate });

    // The ban ends with the turn: the ready step wakes everyone and the
    // characters quest freely (robin-hood-beloved-outlaw and
    // webby-vanderquack-enthusiastic-duck each print 1 lore).
    scenario.end_turn(p1).end_turn(p2);
    scenario.quest("sleeper").expect_lore(p1, 1);
    scenario.quest("mate").expect_lore(p1, 2);
}

/// Pongo's TWILIGHT BARK is once per turn: the second same-turn activation
/// is rejected and leaves the game state untouched — the rejected-command
/// seam the declarative scenario runner cannot express (CR 4.4). The paid
/// activation also exerts nothing: Pongo stays ready under an ink-only cost.
#[test]
fn pongo_determined_father_barks_once_per_turn() {
    let p1 = p1();
    let mut scenario = BehaviorScenario::for_set(3);
    scenario
        .card_in_play("pongo", p1, "pongo-determined-father")
        .cards_in_inkwell(p1, FILLER, 4)
        .card_in_deck("taken", p1, "kida-atlantean")
        .begin_behavior()
        .activate_ability("pongo", "twilight_bark")
        .expect_in_zone("taken", Zone::Hand, p1)
        .expect_object_state("pongo", true, false, 0);

    // The once-per-turn policy rejects the second bark this turn.
    let pongo = scenario.object("pongo");
    let ability = AbilityId::new("twilight_bark").expect("ability id syntax");
    let rejection =
        scenario.expect_command_rejected(TurnCommand::ActivateAbility { object: pongo, ability });
    assert!(
        matches!(rejection.kind, RejectionKind::AbilityAlreadyUsed),
        "the second same-turn bark was not rejected as used, got {rejection:?}"
    );
}
