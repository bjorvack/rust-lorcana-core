//! Set 1 representative sweeps: vanilla and keyword-only characters whose
//! printed behavior is play, quest, and their keyword, exercised so every
//! such card's definition ID appears in a referenced test body.
//!
//! This file is inherently per-set; later sets get their own representatives
//! file. Effect-bearing cards live in the set-agnostic behavior modules.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::Characteristic;
use lorcana_core::state::PlayerId;
use lorcana_core::turn::{RejectionKind, TurnCommand};
use support::{BehaviorScenario, ChoiceScript, ObjectArrangement};

/// Every no-keyword Set 1 character plays, survives the turn boundary, and
/// quests for its printed lore with its printed statistics (CR 4.3, 4.5).
#[test]
fn vanilla_representatives_play_quest_and_exert() {
    // (definition, strength, willpower, lore, ink cost)
    let representatives = [
        ("duke-of-weselton-opportunistic-official", 2, 2, 1, 1),
        ("elsa-queen-regent", 4, 4, 1, 4),
        ("flounder-voice-of-reason", 2, 2, 1, 1),
        ("genie-the-ever-impressive", 2, 3, 1, 2),
        ("hans-scheming-prince", 3, 3, 3, 4),
        ("horace-no-good-scoundrel", 4, 3, 1, 3),
        ("jasmine-disguised", 3, 3, 2, 3),
        ("jumba-jookiba-renegade-scientist", 4, 5, 2, 5),
        ("kristoff-official-ice-master", 3, 3, 2, 3),
        ("kronk-right-hand-man", 6, 6, 2, 6),
        ("lilo-galactic-hero", 4, 2, 2, 3),
        ("lilo-making-a-wish", 1, 1, 2, 1),
        ("maleficent-biding-her-time", 1, 1, 2, 1),
        ("maleficent-sinister-visitor", 3, 4, 2, 4),
        ("maleficent-uninvited", 3, 6, 3, 5),
        ("mickey-mouse-steamboat-pilot", 3, 4, 1, 3),
        ("minnie-mouse-always-classy", 1, 3, 1, 1),
        ("minnie-mouse-beloved-princess", 2, 3, 1, 2),
        ("mr-smee-loyal-first-mate", 2, 5, 1, 3),
        ("mufasa-king-of-the-pride-lands", 4, 6, 3, 6),
        ("olaf-friendly-snowman", 1, 3, 1, 1),
        ("pumbaa-friendly-warthog", 3, 5, 1, 4),
        ("scar-fiery-usurper", 5, 3, 1, 4),
        ("sergeant-tibbs-courageous-cat", 2, 2, 1, 1),
        ("stitch-abomination", 4, 6, 3, 6),
        ("stitch-new-dog", 2, 2, 1, 1),
        ("sven-official-ice-deliverer", 5, 7, 1, 6),
        ("tamatoa-drab-little-crab", 1, 4, 1, 2),
        ("the-wardrobe-belles-confidant", 3, 4, 1, 3),
        ("triton-the-sea-king", 5, 9, 2, 7),
    ];
    for (definition, strength, willpower, lore, cost) in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::new();
        scenario
            .card_in_hand("rep", p1, definition)
            .cards_in_inkwell(p1, "abu-mischievous-monkey", cost)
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

/// Rush lets these characters challenge the very turn they are played,
/// overriding the drying restriction every other freshly played character
/// obeys (CR 8.9.1).
#[test]
fn rush_representatives_may_challenge_the_turn_they_are_played() {
    let defenders_of_the_rule = [("peter-pan-fearless-fighter", 3), ("rafiki-mysterious-sage", 3)];
    for (definition, cost) in defenders_of_the_rule {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::new();
        scenario
            .card_in_hand("rep", p1, definition)
            .cards_in_inkwell(p1, "abu-mischievous-monkey", cost)
            .card_in_play("defender", p2, "maleficent-biding-her-time")
            .arrange_object("defender", ObjectArrangement::new().exerted())
            .active_player(p1)
            .begin_behavior()
            .play_card("rep");

        scenario.expect_keyword("rep", KeywordKind::Rush, true);
        scenario.challenge("rep", "defender");
        scenario
            .expect_in_zone("defender", lorcana_core::state::Zone::Discard, p2)
            .expect_object_state("rep", false, true, 1);
    }

    // The contrast: a freshly played character without Rush may not
    // challenge while drying (CR 8.9.1 with CR 4.6.4.1).
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("vanilla", p1, "mickey-mouse-steamboat-pilot")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .card_in_play("defender", p2, "maleficent-biding-her-time")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .play_card("vanilla");
    let vanilla = scenario.object("vanilla");
    let defender = scenario.object("defender");
    let rejected =
        scenario.expect_command_rejected(TurnCommand::Challenge { challenger: vanilla, defender });
    assert!(matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
}

/// An Evasive character cannot be challenged except by a character with
/// Evasive (CR 8.6.1); each representative turns away a plain challenger
/// while an Evasive one gets through.
#[test]
fn evasive_representatives_turn_away_non_evasive_challengers() {
    let representatives = [
        "goofy-daredevil",
        "mickey-mouse-brave-little-tailor",
        "peter-pan-never-landing",
        "pongo-ol-rascal",
        "tigger-wonderful-thing",
    ];
    for definition in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::new();
        scenario
            .card_in_play("rep", p2, definition)
            .arrange_object("rep", ObjectArrangement::new().exerted())
            .card_in_play("plain", p1, "abu-mischievous-monkey")
            .arrange_object("plain", ObjectArrangement::new().ready().dry())
            .card_in_play("evasive", p1, "jetsam-ursulas-spy")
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
}

/// Ward keeps an opposing targeting effect from choosing Donald while his
/// controller's own choices and his quest remain untouched (CR 8.15.1).
#[test]
fn ward_keeps_donald_safe_from_opposing_targets_and_still_quests() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("own-ward", p1, "aladdin-prince-ali")
        .card_in_play("donald", p2, "donald-duck-strutting-his-stuff")
        .card_in_hand("befuddle", p1, "befuddle")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .active_player(p1)
        .begin_behavior();

    scenario.expect_keyword("donald", KeywordKind::Ward, true);
    let befuddle = scenario.card("befuddle");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: befuddle,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play befuddle");

    let candidates = match scenario.machine().pending_choice().expect("pending").request {
        lorcana_core::resolution::ChoiceRequest::Cards { candidates, .. } => candidates,
        other => panic!("expected befuddle's character choice, got {other:?}"),
    };
    let donald = scenario.card("donald");
    let own_ward = scenario.card("own-ward");
    assert!(
        !candidates.contains(&donald),
        "an opposing Ward character is not offered (CR 8.15.1): {candidates:?}"
    );
    assert!(candidates.contains(&own_ward), "the controller's own Ward stays choosable");
    scenario.machine_mut().submit_cards(&[own_ward]).expect("return the own Ward character");
    scenario.pump().expect("befuddle resolves");

    // Ward hinders only targeting: Donald quests normally on his own turn.
    scenario.end_turn(p1);
    scenario.quest("donald").expect_lore(p2, 2);
}

/// Challenger adds its value to strength while challenging, so the damage
/// each representative deals is printed strength plus the bonus (CR 8.5.1).
#[test]
fn challenger_representatives_gain_strength_only_while_challenging() {
    // (definition, printed strength, Challenger bonus)
    let representatives = [
        ("captain-hook-forceful-duelist", 1, 2),
        ("dr-facilier-charlatan", 0, 2),
        ("jafar-wicked-sorcerer", 2, 3),
        ("prince-eric-dashing-and-brave", 1, 2),
        ("zeus-god-of-lightning", 0, 4),
    ];
    for (definition, strength, bonus) in representatives {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::new();
        scenario
            .card_in_play("challenger", p1, definition)
            .arrange_object("challenger", ObjectArrangement::new().ready().dry())
            .card_in_play("defender", p2, "maleficent-uninvited")
            .arrange_object("defender", ObjectArrangement::new().exerted())
            .active_player(p1)
            .begin_behavior();

        scenario.expect_keyword("challenger", KeywordKind::Challenger, true);
        if definition == "zeus-god-of-lightning" {
            scenario.expect_keyword("challenger", KeywordKind::Rush, true);
        }
        scenario.challenge("challenger", "defender");
        // The defender (willpower 6) soaks exactly strength + bonus.
        scenario.expect_object_state("defender", false, false, strength + bonus);
    }

    // The bonus is scoped to the challenge: printed strength stands before
    // and after (CR 8.5.1, CR 4.6.7).
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("jafar", p1, "jafar-wicked-sorcerer")
        .arrange_object("jafar", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "maleficent-uninvited")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior();
    scenario.expect_characteristic("jafar", Characteristic::Strength, 2);
    scenario.challenge("jafar", "defender");
    scenario.expect_characteristic("jafar", Characteristic::Strength, 2);
}

/// Support adds the questing character's strength to another chosen
/// character until the turn ends (CR 8.13.1).
#[test]
fn support_representatives_boost_another_character_until_the_turn_ends() {
    // (definition, strength contributed, printed lore)
    let representatives = [
        ("chief-tui-respected-leader", 3, 3),
        ("heihei-boat-snack", 1, 1),
        ("merlin-self-appointed-mentor", 3, 1),
        ("philoctetes-trainer-of-heroes", 3, 1),
        ("maximus-palace-horse", 4, 1),
    ];
    for (definition, strength, lore) in representatives {
        let p1 = PlayerId::new(1);
        let mut scenario = BehaviorScenario::new();
        scenario
            .card_in_play("supporter", p1, definition)
            .arrange_object("supporter", ObjectArrangement::new().ready().dry())
            .card_in_play("ally", p1, "olaf-friendly-snowman")
            .arrange_object("ally", ObjectArrangement::new().ready().dry())
            .active_player(p1)
            .script([
                ChoiceScript::bag_from_source("supporter"),
                ChoiceScript::accept(),
                ChoiceScript::cards(&["ally"]),
            ])
            .begin_behavior()
            .quest("supporter");

        scenario.expect_lore(p1, lore);
        scenario.expect_characteristic("ally", Characteristic::Strength, 1 + strength);

        // The boost expires with the turn (CR 8.13.1, CR 3.4.1.2).
        scenario.end_turn(p1);
        scenario.expect_characteristic("ally", Characteristic::Strength, 1);
    }
}

/// A Bodyguard may enter play exerted (CR 8.3.2) and must be challenged
/// before the challenged player's other exerted characters (CR 8.3.3).
#[test]
fn bodyguard_representatives_enter_exerted_and_absorb_the_first_challenge() {
    let bodyguards =
        [("hercules-true-hero", 3), ("simba-protective-cub", 2), ("maximus-palace-horse", 5)];
    for (definition, cost) in bodyguards {
        let p1 = PlayerId::new(1);
        let mut scenario = BehaviorScenario::new();
        scenario
            .card_in_hand("rep", p1, definition)
            .cards_in_inkwell(p1, "abu-mischievous-monkey", cost)
            .active_player(p1)
            .begin_behavior();

        let card = scenario.card("rep");
        scenario
            .machine_mut()
            .submit(TurnCommand::PlayCard {
                card,
                option: None,
                shift_target: None,
                enter_exerted: true,
            })
            .expect("a Bodyguard may enter play exerted");
        scenario.pump().expect("the exerted entry resolves");
        scenario
            .expect_keyword("rep", KeywordKind::Bodyguard, true)
            .expect_object_state("rep", false, true, 0);
    }

    // A character without Bodyguard may not choose the exerted entry.
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("olaf", p1, "olaf-friendly-snowman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .active_player(p1)
        .begin_behavior();
    let card = scenario.card("olaf");
    let rejected = scenario.expect_command_rejected(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: true,
    });
    assert!(matches!(rejected.kind, RejectionKind::ExertedEntryRequiresBodyguard { .. }));

    // The challenger must pick the Bodyguard if able (CR 8.3.3).
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("simba", p2, "simba-protective-cub")
        .arrange_object("simba", ObjectArrangement::new().exerted())
        .card_in_play("ally", p2, "olaf-friendly-snowman")
        .arrange_object("ally", ObjectArrangement::new().exerted())
        .card_in_play("challenger", p1, "abu-mischievous-monkey")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .active_player(p1)
        .begin_behavior();
    let challenger = scenario.object("challenger");
    let ally = scenario.object("ally");
    let rejected =
        scenario.expect_command_rejected(TurnCommand::Challenge { challenger, defender: ally });
    assert!(matches!(rejected.kind, RejectionKind::IllegalTarget { .. }));
    scenario.challenge("challenger", "simba");
    scenario.expect_in_zone("simba", lorcana_core::state::Zone::Discard, p2);
}

/// Reckless forbids questing (CR 8.7.2) and a ready Reckless character with
/// a legal target blocks the end of the turn until it has swung (CR 8.7.3).
#[test]
fn reckless_te_ka_cannot_quest_but_must_swing() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("teka", p1, "te-ka-the-burning-one")
        .arrange_object("teka", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "olaf-friendly-snowman")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior();

    scenario.expect_keyword("teka", KeywordKind::Reckless, true);
    let teka = scenario.object("teka");
    let rejected = scenario.expect_command_rejected(TurnCommand::Quest { object: teka });
    assert!(matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }));

    let blocked = scenario.expect_command_rejected(TurnCommand::EndTurn { player: p1 });
    assert!(matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }));

    scenario.challenge("teka", "defender");
    scenario
        .expect_in_zone("defender", lorcana_core::state::Zone::Discard, p2)
        .expect_object_state("teka", false, false, 1);

    // Exerted by the challenge, te-ka releases the turn.
    scenario.end_turn(p1);
}

/// Maui carries Rush and Reckless together: he challenges on the turn he is
/// played despite drying, may never quest, and releases the turn once
/// exerted by that challenge (CR 8.9.1, 8.7.2, 8.7.3).
#[test]
fn maui_hero_to_all_arrives_with_rush_and_reckless() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("maui", p1, "maui-hero-to-all")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .card_in_play("defender", p2, "mufasa-king-of-the-pride-lands")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .active_player(p1)
        .begin_behavior()
        .play_card("maui");

    scenario.expect_keyword("maui", KeywordKind::Rush, true).expect_keyword(
        "maui",
        KeywordKind::Reckless,
        true,
    );

    let maui = scenario.object("maui");
    scenario.expect_command_rejected(TurnCommand::Quest { object: maui });

    scenario.challenge("maui", "defender");
    scenario
        .expect_in_zone("defender", lorcana_core::state::Zone::Discard, p2)
        .expect_object_state("maui", false, true, 4);

    scenario.end_turn(p1);
}

/// Sebastian counts as cost 4 while singing (CR 8.11.1), so he may exert to
/// sing a song whose cost he covers instead of paying its ink (CR 5.4.4.2).
#[test]
fn sebastian_court_composer_sings_a_song_for_his_singer_cost() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("sebastian", p1, "sebastian-court-composer")
        .arrange_object("sebastian", ObjectArrangement::new().ready().dry())
        .card_in_hand("chill", p1, "sudden-chill")
        .card_in_hand("victim", p2, "flounder-voice-of-reason")
        .active_player(p1)
        .script([ChoiceScript::cards(&["victim"])])
        .begin_behavior();

    scenario.expect_keyword("sebastian", KeywordKind::Singer, true);

    // Option 0 is normal play; option 1 is the derived Sing option, whose
    // alternate cost exerts the singer.
    let chill = scenario.card("chill");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: chill,
            option: Some(1),
            shift_target: None,
            enter_exerted: false,
        })
        .expect("sebastian can sing the song");
    scenario.pump().expect("the sung song resolves");

    scenario
        .expect_in_zone("chill", lorcana_core::state::Zone::Discard, p1)
        .expect_object_state("sebastian", false, false, 0)
        .expect_in_zone("victim", lorcana_core::state::Zone::Discard, p2);
}
