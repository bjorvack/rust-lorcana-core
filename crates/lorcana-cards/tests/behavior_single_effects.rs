//! Single-primitive card effects: static modifiers, healing, stat changes,
//! keyword grants, ready/exert, banish, damage, draw, and lore/discard
//! abilities that resolve with at most one selection or optional answer.
//!
//! Set-agnostic by design: a later set's card with the same effect shape
//! joins the family test here rather than in a per-set file.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::{Characteristic, EventKind};
use lorcana_core::state::{PlayerId, Zone};
use lorcana_core::turn::{RejectionKind, TurnCommand};
use support::{BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement};

/// The two static-modifier shapes: Gantu's UNDER ARREST is relational (a
/// cost-2-or-less challenger may hit nothing on his side while an expensive
/// one is untouched) and Mickey's ALL FOR ONE boosts his other Musketeers
/// but never himself (CR 4.6.4.3).
#[test]
fn gantu_blocks_cheap_challengers_and_musketeers_boost_each_other() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("gantu", p1, "gantu-galactic-federation-captain")
        .arrange_object("gantu", ObjectArrangement::new().exerted().dry())
        .card_in_play("sidekick", p1, "lilo-making-a-wish")
        .arrange_object("sidekick", ObjectArrangement::new().exerted().dry())
        .card_in_play("cheap", p2, "olaf-friendly-snowman")
        .arrange_object("cheap", ObjectArrangement::new().ready().dry())
        .card_in_play("expensive", p2, "maui-demigod")
        .arrange_object("expensive", ObjectArrangement::new().ready().dry())
        .active_player(p2)
        .begin_behavior();

    let gantu = scenario.object("gantu");
    let sidekick = scenario.object("sidekick");
    let cheap = scenario.object("cheap");
    let rejection = scenario
        .expect_command_rejected(TurnCommand::Challenge { challenger: cheap, defender: gantu });
    assert!(matches!(rejection.kind, RejectionKind::IllegalTarget { .. }));
    let elsewhere = scenario
        .expect_command_rejected(TurnCommand::Challenge { challenger: cheap, defender: sidekick });
    assert!(matches!(elsewhere.kind, RejectionKind::IllegalTarget { .. }));
    scenario.challenge("expensive", "sidekick").expect_in_zone("sidekick", Zone::Discard, p1);

    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mickey", p1, "mickey-mouse-musketeer")
        .card_in_play("goofy", p1, "goofy-musketeer")
        .card_in_play("rival", p2, "goofy-musketeer")
        .card_in_play("plain", p1, "olaf-friendly-snowman")
        .begin_behavior();

    scenario
        .expect_characteristic("goofy", Characteristic::Strength, 4)
        .expect_characteristic("mickey", Characteristic::Strength, 2)
        .expect_characteristic("rival", Characteristic::Strength, 3)
        .expect_characteristic("plain", Characteristic::Strength, 1);
}

/// Activated healing removes up to the stated amount: short of the cap when
/// more damage is missing, clamped when the cap exceeds it.
#[test]
fn activated_heals_remove_up_to_the_stated_damage() {
    let p1 = PlayerId::new(1);

    // A WONDERFUL DREAM: up to 3 damage from a chosen Princess. The
    // ExertSource activation cost needs Cinderella ready.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cinderella", p1, "cinderella-gentle-and-kind")
        .card_in_play("aurora", p1, "aurora-briar-rose")
        .arrange_object("aurora", ObjectArrangement::new().damage(5))
        .begin_behavior()
        .script([ChoiceScript::cards(&["aurora"])])
        .activate_ability("cinderella", "a_wonderful_dream");

    scenario
        .expect_object_state("aurora", true, false, 2)
        .expect_object_state("cinderella", false, false, 0)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageRemoved));

    // The same heal clamps when the missing damage is smaller than the cap.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cinderella", p1, "cinderella-gentle-and-kind")
        .card_in_play("aurora", p1, "aurora-briar-rose")
        .arrange_object("aurora", ObjectArrangement::new().damage(2))
        .begin_behavior()
        .script([ChoiceScript::cards(&["aurora"])])
        .activate_ability("cinderella", "a_wonderful_dream")
        .expect_object_state("aurora", true, false, 0);

    // HEALING POLLEN banishes the flower as its cost.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("flower", p1, "magic-golden-flower")
        .card_in_play("hurt", p1, "olaf-friendly-snowman")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .activate_ability("flower", "healing_pollen")
        .expect_object_state("hurt", true, false, 0)
        .expect_in_zone("flower", Zone::Discard, p1);
}

/// "Remove up to N damage from each of your characters" is a per-target
/// amount: every target loses up to N independently, never a shared budget.
/// Regression for the resolver's former shared-budget `UpTo` removal, which
/// under-healed Hakuna Matata and Goofy – Musketeer.
#[test]
fn each_wording_heals_every_target_up_to_the_full_amount() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Hakuna Matata: both damaged characters heal fully; the opponent's
    // character keeps its damage.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hurt", p1, "olaf-friendly-snowman")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .card_in_play("wounded", p1, "mickey-mouse-steamboat-pilot")
        .arrange_object("wounded", ObjectArrangement::new().damage(3))
        .card_in_play("theirs", p2, "abu-mischievous-monkey")
        .arrange_object("theirs", ObjectArrangement::new().damage(1))
        .card_in_hand("song", p1, "hakuna-matata")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .play_card("song");

    scenario
        .expect_object_state("hurt", true, false, 0)
        .expect_object_state("wounded", true, false, 0)
        .expect_object_state("theirs", true, false, 1);

    // Goofy – Musketeer accepted: every Musketeer heals up to 2.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("donald", p1, "donald-duck-musketeer")
        .arrange_object("donald", ObjectArrangement::new().damage(3))
        .card_in_play("mickey", p1, "mickey-mouse-musketeer")
        .arrange_object("mickey", ObjectArrangement::new().damage(2))
        .card_in_hand("goofy", p1, "goofy-musketeer")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .script([ChoiceScript::bag_from_source("goofy"), ChoiceScript::accept()])
        .begin_behavior()
        .play_card("goofy");

    scenario
        .expect_object_state("donald", true, false, 1)
        .expect_object_state("mickey", true, false, 0)
        .expect_in_play("goofy", p1);

    // Declined, the damage stands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("donald", p1, "donald-duck-musketeer")
        .arrange_object("donald", ObjectArrangement::new().damage(3))
        .card_in_hand("goofy", p1, "goofy-musketeer")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .script([ChoiceScript::bag_from_source("goofy"), ChoiceScript::decline()])
        .begin_behavior()
        .play_card("goofy");

    scenario.expect_object_state("donald", true, false, 3);
}

/// Optional on-play healing follows both answers: Timon heals one character
/// for up to 1 and the Coconut Basket answers every character you play.
#[test]
fn play_triggers_heal_when_accepted_and_stay_hands_off_when_declined() {
    let p1 = PlayerId::new(1);

    // TASTES LIKE CHICKEN accepted.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hurt", p1, "olaf-friendly-snowman")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_hand("timon", p1, "timon-grub-rustler")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("timon"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["hurt"]),
        ])
        .play_card("timon")
        .expect_object_state("hurt", true, false, 0);

    // Declined, the damage stands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hurt", p1, "olaf-friendly-snowman")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_hand("timon", p1, "timon-grub-rustler")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("timon"), ChoiceScript::decline()])
        .play_card("timon")
        .expect_object_state("hurt", true, false, 1);

    // CONSIDER THE COCONUT answers per character play, accept or decline.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("basket", p1, "coconut-basket")
        .card_in_play("hurt", p1, "olaf-friendly-snowman")
        .arrange_object("hurt", ObjectArrangement::new().damage(2))
        .card_in_play("wounded", p1, "mickey-mouse-steamboat-pilot")
        .arrange_object("wounded", ObjectArrangement::new().damage(2))
        .card_in_hand("first", p1, "abu-mischievous-monkey")
        .card_in_hand("second", p1, "lilo-making-a-wish")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("basket"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["hurt"]),
        ])
        .play_card("first");
    scenario.expect_object_state("hurt", true, false, 0);
    scenario
        .script([ChoiceScript::bag_from_source("basket"), ChoiceScript::decline()])
        .play_card("second")
        .expect_object_state("wounded", true, false, 2);

    // AND TWO FOR TEA! prints the same per-target "from each of your
    // Musketeer characters" heal that the ignored repro above pins for
    // Hakuna Matata; it is not asserted here for the same engine defect.
}

/// Strength modifiers apply for exactly their stated turn: Auroras and
/// Maximus subtract 2, Scar subtracts 5 from an opposing character only,
/// He's Got a Sword! adds 2, and Stolen Scimitar pays Aladdin double.
#[test]
fn strength_modifiers_apply_for_the_turn_then_expire() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // DISARMING BEAUTY may pick any character.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("aurora", p1, "aurora-briar-rose")
        .card_in_play("victim", p2, "mickey-mouse-steamboat-pilot")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("aurora"), ChoiceScript::cards(&["victim"])])
        .play_card("aurora")
        .expect_characteristic("victim", Characteristic::Strength, 1);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("victim", Characteristic::Strength, 3);

    // HORSE KICK has the same shape from Maximus.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("maximus", p1, "maximus-relentless-pursuer")
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("maximus"), ChoiceScript::cards(&["victim"])])
        .play_card("maximus")
        .expect_characteristic("victim", Characteristic::Strength, 1);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("victim", Characteristic::Strength, 3);

    // INSIDIOUS PLOT only reaches opposing characters.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("scar", p1, "scar-mastermind")
        .card_in_play("prey", p2, "maui-demigod")
        .card_in_play("mine", p1, "abu-mischievous-monkey")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("scar"), ChoiceScript::cards(&["prey"])])
        .play_card("scar")
        .expect_characteristic("prey", Characteristic::Strength, 3)
        .expect_characteristic("mine", Characteristic::Strength, 3);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("prey", Characteristic::Strength, 8);

    // He's Got a Sword! boosts any chosen character for the turn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hero", p1, "abu-mischievous-monkey")
        .card_in_hand("sword", p1, "hes-got-a-sword")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hero"])])
        .play_card("sword")
        .expect_characteristic("hero", Characteristic::Strength, 5);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("hero", Characteristic::Strength, 3);

    // SLASH pays +1 without an Aladdin, +2 for one, per activation.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("scimitar", p1, "stolen-scimitar")
        .card_in_play("hero", p1, "olaf-friendly-snowman")
        .begin_behavior()
        .script([ChoiceScript::cards(&["hero"])])
        .activate_ability("scimitar", "slash")
        .expect_characteristic("hero", Characteristic::Strength, 2);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("hero", Characteristic::Strength, 1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("scimitar", p1, "stolen-scimitar")
        .card_in_play("aladdin", p1, "aladdin-street-rat")
        .begin_behavior()
        .script([ChoiceScript::cards(&["aladdin"])])
        .activate_ability("scimitar", "slash")
        .expect_characteristic("aladdin", Characteristic::Strength, 4);
}

/// Lore effects keep their stated beneficiaries and windows: SEE THE FUTURE
/// boosts one quest for the turn, LEAD BY EXAMPLE boosts Mulan's team but
/// not her, and the banish triggers pay only their own controller.
#[test]
fn lore_modifiers_and_challenge_lore_triggers_pay_their_controller() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("eye", p1, "eye-of-the-fates")
        .card_in_play("quester", p1, "abu-mischievous-monkey")
        .begin_behavior()
        .script([ChoiceScript::cards(&["quester"])])
        .activate_ability("eye", "see_the_future");
    scenario
        .expect_characteristic("quester", Characteristic::Lore, 3)
        .expect_object_state("eye", false, false, 0);
    scenario.quest("quester").expect_lore(p1, 3);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("quester", Characteristic::Lore, 2);

    // LEAD BY EXAMPLE fires on Mulan's challenge banishes; she is excluded.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mulan", p1, "mulan-imperial-soldier")
        .arrange_object("mulan", ObjectArrangement::new().ready().dry())
        .card_in_play("ally", p1, "olaf-friendly-snowman")
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .arrange_object("victim", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("mulan")])
        .challenge("mulan", "victim");

    scenario
        .expect_characteristic("ally", Characteristic::Lore, 2)
        .expect_characteristic("mulan", Characteristic::Lore, 1)
        .expect_in_zone("victim", Zone::Discard, p2);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("ally", Characteristic::Lore, 1);

    // I KNOW WHAT I HAVE TO DO pays Simba's controller 1 lore per banish.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("simba", p1, "simba-rightful-heir")
        .arrange_object("simba", ObjectArrangement::new().ready().dry())
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .arrange_object("victim", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("simba")])
        .challenge("simba", "victim")
        .expect_lore(p1, 1);

    // The trigger belongs to Simba: another banisher gains nothing.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("simba", p1, "simba-rightful-heir")
        .card_in_play("rival", p1, "mickey-mouse-steamboat-pilot")
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .arrange_object("victim", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .challenge("rival", "victim")
        .expect_lore(p1, 0);

    // SEEK THE HEART pays 2 lore on the same trigger.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("teka", p1, "te-ka-heartless")
        .arrange_object("teka", ObjectArrangement::new().ready().dry())
        .card_in_play("victim", p2, "mickey-mouse-steamboat-pilot")
        .arrange_object("victim", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("teka")])
        .challenge("teka", "victim")
        .expect_lore(p1, 2)
        .expect_in_zone("victim", Zone::Discard, p2);
}

/// This-turn keyword grants switch the granted keyword's rule on for the
/// turn and off afterwards: Rush lifts the drying challenge ban, granted
/// Evasive turns plain challengers away.
#[test]
fn this_turn_keyword_grants_enable_the_granted_rule() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Cut to the Chase: the freshly played character could not challenge
    // until the granted Rush lifted it.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("fresh", p1, "mickey-mouse-steamboat-pilot")
        .card_in_play("defender", p2, "maleficent-biding-her-time")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_hand("chase", p1, "cut-to-the-chase")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("fresh");

    let fresh = scenario.object("fresh");
    let defender = scenario.object("defender");
    scenario.expect_command_rejected(TurnCommand::Challenge { challenger: fresh, defender });
    scenario.script([ChoiceScript::cards(&["fresh"])]).play_card("chase").expect_keyword(
        "fresh",
        KeywordKind::Rush,
        true,
    );
    scenario.challenge("fresh", "defender").expect_in_zone("defender", Zone::Discard, p2);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("fresh", KeywordKind::Rush, false);

    // I'M LATE! sells the same Rush for {E} and one ink.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("watch", p1, "white-rabbits-pocket-watch")
        .card_in_play("runner", p1, "mickey-mouse-steamboat-pilot")
        .arrange_object("runner", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "maleficent-biding-her-time")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["runner"])])
        .activate_ability("watch", "i_m_late");
    scenario
        .expect_keyword("runner", KeywordKind::Rush, true)
        .expect_object_state("watch", false, false, 0);
    scenario.challenge("runner", "defender");

    // PIXIE DUST hides Olaf behind granted Evasive until the turn ends.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("protected", p1, "olaf-friendly-snowman")
        .card_in_hand("tink", p1, "tinker-bell-most-helpful")
        .card_in_play("plain", p2, "abu-mischievous-monkey")
        .arrange_object("plain", ObjectArrangement::new().ready().dry())
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("tink"), ChoiceScript::cards(&["protected"])])
        .play_card("tink")
        .expect_keyword("protected", KeywordKind::Evasive, true);

    let plain = scenario.object("plain");
    let protected = scenario.object("protected");
    scenario
        .expect_command_rejected(TurnCommand::Challenge { challenger: plain, defender: protected });
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_keyword("protected", KeywordKind::Evasive, false);
}

/// Support grants route quest strength into a chosen ally until the turn
/// ends, from both the Work Together action and the scepter's ability.
#[test]
fn support_grants_move_strength_on_quest_until_the_turn_ends() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("quester", p1, "abu-mischievous-monkey")
        .arrange_object("quester", ObjectArrangement::new().ready().dry())
        .card_in_play("ally", p1, "olaf-friendly-snowman")
        .card_in_hand("together", p1, "work-together")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["quester"])])
        .play_card("together")
        .expect_keyword("quester", KeywordKind::Support, true);
    scenario
        .script([
            ChoiceScript::bag_from_source("quester"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["ally"]),
        ])
        .quest("quester")
        .expect_lore(p1, 2)
        .expect_characteristic("ally", Characteristic::Strength, 4);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("ally", Characteristic::Strength, 1).expect_keyword(
        "quester",
        KeywordKind::Support,
        false,
    );

    // COMMAND sells the same Support for {E}.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("scepter", p1, "scepter-of-arendelle")
        .card_in_play("quester", p1, "abu-mischievous-monkey")
        .arrange_object("quester", ObjectArrangement::new().ready().dry())
        .card_in_play("ally", p1, "olaf-friendly-snowman")
        .begin_behavior()
        .script([ChoiceScript::cards(&["quester"])])
        .activate_ability("scepter", "command");
    scenario
        .expect_keyword("quester", KeywordKind::Support, true)
        .expect_object_state("scepter", false, false, 0);
    scenario
        .script([
            ChoiceScript::bag_from_source("quester"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["ally"]),
        ])
        .quest("quester")
        .expect_characteristic("ally", Characteristic::Strength, 4);
}

/// "During their next turn" Reckless grants are inert when given, bind the
/// target for exactly their next turn, and release them afterwards.
#[test]
fn next_turn_reckless_grants_paralyze_their_targets_in_time() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("target", p2, "mickey-mouse-steamboat-pilot")
        .arrange_object("target", ObjectArrangement::new().ready().dry())
        .card_in_play("sitting", p1, "maleficent-biding-her-time")
        .arrange_object("sitting", ObjectArrangement::new().exerted())
        .card_in_hand("beast", p1, "the-beast-is-mine")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .play_card("beast")
        .expect_keyword("target", KeywordKind::Reckless, false);

    scenario.end_turn(p1);
    scenario.expect_keyword("target", KeywordKind::Reckless, true);
    let target = scenario.object("target");
    let quest = scenario.expect_command_rejected(TurnCommand::Quest { object: target });
    assert!(matches!(quest.kind, RejectionKind::CharacterNotAvailable { .. }));
    let blocked = scenario.expect_command_rejected(TurnCommand::EndTurn { player: p2 });
    assert!(matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }));
    scenario.challenge("target", "sitting").end_turn(p2);
    scenario.expect_keyword("target", KeywordKind::Reckless, false);

    // PICK YOUR FIGHTS marks its victim on play; a quest by anyone else is
    // ignored, and Silver's own quest marks a fresh victim.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .card_in_hand("silver", p1, "john-silver-alien-pirate")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("silver"), ChoiceScript::cards(&["victim"])])
        .play_card("silver")
        .expect_keyword("victim", KeywordKind::Reckless, false);
    scenario.end_turn(p1);
    scenario.expect_keyword("victim", KeywordKind::Reckless, true);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("silver", p1, "john-silver-alien-pirate")
        .arrange_object("silver", ObjectArrangement::new().ready().dry())
        .card_in_play("ally", p1, "olaf-friendly-snowman")
        .arrange_object("ally", ObjectArrangement::new().ready().dry())
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .begin_behavior()
        .quest("ally");
    scenario.expect_keyword("victim", KeywordKind::Reckless, false);
    scenario
        .script([ChoiceScript::bag_from_source("silver"), ChoiceScript::cards(&["victim"])])
        .quest("silver")
        .expect_keyword("victim", KeywordKind::Reckless, false);
    scenario.end_turn(p1);
    scenario.expect_keyword("victim", KeywordKind::Reckless, true);
}

/// Static keyword sources stay live under their own conditions: Simba is
/// Evasive only on his controller's turn, and Tinker Bell lifts Peter Pan's
/// challenge damage by exactly her Challenger grant.
#[test]
fn static_keyword_sources_follow_their_conditions() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("simba", p1, "simba-returned-king")
        .arrange_object("simba", ObjectArrangement::new().exerted().dry())
        .card_in_play("plain", p2, "abu-mischievous-monkey")
        .arrange_object("plain", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .expect_keyword("simba", KeywordKind::Evasive, true);

    let plain = scenario.object("plain");
    let simba = scenario.object("simba");
    scenario.expect_command_rejected(TurnCommand::Challenge { challenger: plain, defender: simba });
    scenario.end_turn(p1);
    scenario.expect_keyword("simba", KeywordKind::Evasive, false);
    scenario.challenge("plain", "simba").expect_object_state("simba", false, false, 3);

    // LOYAL AND DEVOTED: Peter Pan swings for one more, Abu does not.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tink", p1, "tinker-bell-peter-pans-ally")
        .card_in_play("pan", p1, "peter-pan-fearless-fighter")
        .arrange_object("pan", ObjectArrangement::new().ready().dry())
        .card_in_play("other", p1, "olaf-friendly-snowman")
        .arrange_object("other", ObjectArrangement::new().ready().dry())
        .card_in_play("wall", p2, "maleficent-uninvited")
        .arrange_object("wall", ObjectArrangement::new().exerted())
        .card_in_play("bulk", p2, "maui-demigod")
        .arrange_object("bulk", ObjectArrangement::new().exerted())
        .begin_behavior()
        .challenge("pan", "wall");
    scenario.expect_object_state("wall", false, false, 4);
    scenario.challenge("other", "bulk").expect_object_state("bulk", false, false, 1);

    // Without Tinker Bell the printed Challenger (none) applies.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("pan", p1, "peter-pan-fearless-fighter")
        .arrange_object("pan", ObjectArrangement::new().ready().dry())
        .card_in_play("wall", p2, "maleficent-uninvited")
        .arrange_object("wall", ObjectArrangement::new().exerted())
        .begin_behavior()
        .challenge("pan", "wall")
        .expect_object_state("wall", false, false, 3);
}

/// On-play ready triggers fire only for their filtered plays: Ariel readies
/// on any item you play (and may decline) but not on characters, Elsa only
/// on characters named Anna.
#[test]
fn ready_triggers_fire_on_their_filtered_plays() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // LOOK AT THIS STUFF accepted: Ariel readies and quests.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("ariel", p1, "ariel-whoseit-collector")
        .arrange_object("ariel", ObjectArrangement::new().exerted().dry())
        .card_in_hand("dingle", p1, "dinglehopper")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("ariel"), ChoiceScript::accept()])
        .play_card("dingle");
    scenario.expect_object_state("ariel", true, false, 0);
    scenario.quest("ariel").expect_lore(p1, 1);

    // Declined, she stays exerted.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("ariel", p1, "ariel-whoseit-collector")
        .arrange_object("ariel", ObjectArrangement::new().exerted().dry())
        .card_in_hand("dingle", p1, "dinglehopper")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("ariel"), ChoiceScript::decline()])
        .play_card("dingle")
        .expect_object_state("ariel", false, false, 0);

    // A character play is not an item play: no trigger offers a choice.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("ariel", p1, "ariel-whoseit-collector")
        .arrange_object("ariel", ObjectArrangement::new().exerted().dry())
        .card_in_hand("abu", p1, "abu-mischievous-monkey")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .play_card("abu")
        .expect_object_state("ariel", false, false, 0);

    // THAT'S NO BLIZZARD: only an Anna readies Elsa, and she cannot quest
    // for the rest of that turn. Playing Anna also resolves her own
    // LOVING HEART against an opposing character.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("elsa", p1, "elsa-ice-surfer")
        .arrange_object("elsa", ObjectArrangement::new().exerted().dry())
        .card_in_play("mark", p2, "abu-mischievous-monkey")
        .card_in_hand("abu", p1, "abu-mischievous-monkey")
        .card_in_hand("anna", p1, "anna-heir-to-arendelle")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .play_card("abu");
    scenario.expect_object_state("elsa", false, false, 0);
    scenario
        .script([
            ChoiceScript::bag_from_source("elsa"),
            ChoiceScript::bag_from_source("anna"),
            ChoiceScript::cards(&["mark"]),
        ])
        .play_card("anna")
        .expect_object_state("elsa", true, false, 0);

    let elsa = scenario.object("elsa");
    let quest = scenario.expect_command_rejected(TurnCommand::Quest { object: elsa });
    assert!(matches!(quest.kind, RejectionKind::CharacterNotAvailable { .. }));
    scenario.end_turn(p1).end_turn(p2);
    scenario.quest("elsa").expect_lore(p1, 1);
}

/// Ready effects hand the target an action but silence its quest for the
/// turn: `LeFou` on play, Fan the Flames as an action, Shield of Virtue for
/// {E} and 3 ink.
#[test]
fn ready_effects_silence_the_target_until_the_turn_ends() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // FAN THE FLAMES (the character trigger).
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("sleeper", p1, "olaf-friendly-snowman")
        .arrange_object("sleeper", ObjectArrangement::new().exerted().dry())
        .card_in_hand("lefou", p1, "lefou-instigator")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("lefou"), ChoiceScript::cards(&["sleeper"])])
        .play_card("lefou")
        .expect_object_state("sleeper", true, false, 0);

    let sleeper = scenario.object("sleeper");
    let quest = scenario.expect_command_rejected(TurnCommand::Quest { object: sleeper });
    assert!(matches!(quest.kind, RejectionKind::CharacterNotAvailable { .. }));
    scenario.end_turn(p1).end_turn(p2);
    scenario.quest("sleeper").expect_lore(p1, 1);

    // The action version.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("sleeper", p1, "olaf-friendly-snowman")
        .arrange_object("sleeper", ObjectArrangement::new().exerted().dry())
        .card_in_hand("flames", p1, "fan-the-flames")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["sleeper"])])
        .play_card("flames")
        .expect_object_state("sleeper", true, false, 0);
    let sleeper = scenario.object("sleeper");
    scenario.expect_command_rejected(TurnCommand::Quest { object: sleeper });
    scenario.end_turn(p1).end_turn(p2);
    scenario.quest("sleeper").expect_lore(p1, 1);

    // FIREPROOF pays three ink and exerts the shield.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("shield", p1, "shield-of-virtue")
        .card_in_play("sleeper", p1, "olaf-friendly-snowman")
        .arrange_object("sleeper", ObjectArrangement::new().exerted().dry())
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["sleeper"])])
        .activate_ability("shield", "fireproof")
        .expect_object_state("sleeper", true, false, 0)
        .expect_object_state("shield", false, false, 0);
    let sleeper = scenario.object("sleeper");
    scenario.expect_command_rejected(TurnCommand::Quest { object: sleeper });
    scenario.end_turn(p1).end_turn(p2);
    scenario.quest("sleeper").expect_lore(p1, 1);
}

/// Mass ready and exert effects apply only to their filtered sets: Scar
/// readies cheap characters, Beast exerts damaged opponents, Elsa freezes
/// up to two chosen characters until after their next turn.
#[test]
fn mass_ready_and_exert_effects_obey_cost_and_damage_filters() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // ROUSING SPEECH readies your characters with cost 3 or less only.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cheap", p1, "olaf-friendly-snowman")
        .arrange_object("cheap", ObjectArrangement::new().exerted().dry())
        .card_in_play("edge", p1, "mickey-mouse-steamboat-pilot")
        .arrange_object("edge", ObjectArrangement::new().exerted().dry())
        .card_in_play("pricey", p1, "maleficent-uninvited")
        .arrange_object("pricey", ObjectArrangement::new().exerted().dry())
        .card_in_hand("scar", p1, "scar-shameless-firebrand")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 8)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("scar")])
        .play_card("scar")
        .expect_object_state("cheap", true, false, 0)
        .expect_object_state("edge", true, false, 0)
        .expect_object_state("pricey", false, false, 0);

    let cheap = scenario.object("cheap");
    scenario.expect_command_rejected(TurnCommand::Quest { object: cheap });
    scenario.end_turn(p1).end_turn(p2);
    scenario.quest("cheap").expect_lore(p1, 1);

    // ROAR spares undamaged opponents and the Beast's own side.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hurt", p2, "abu-mischievous-monkey")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_play("whole", p2, "mickey-mouse-steamboat-pilot")
        .card_in_play("mine", p1, "olaf-friendly-snowman")
        .arrange_object("mine", ObjectArrangement::new().damage(1))
        .card_in_hand("beast", p1, "beast-wolfsbane")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("beast")])
        .play_card("beast")
        .expect_object_state("hurt", false, false, 1)
        .expect_object_state("whole", true, false, 0)
        .expect_object_state("mine", true, false, 1);

    // DEEP FREEZE skips exactly one ready step for the chosen characters.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("frozen", p2, "abu-mischievous-monkey")
        .card_in_play("spared", p2, "mickey-mouse-steamboat-pilot")
        .card_in_hand("elsa", p1, "elsa-spirit-of-winter")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 8)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("elsa"), ChoiceScript::cards(&["frozen"])])
        .play_card("elsa")
        .expect_object_state("frozen", false, false, 0)
        .expect_object_state("spared", true, false, 0);

    scenario.end_turn(p1);
    scenario.expect_object_state("frozen", false, false, 0);
    scenario.end_turn(p2).end_turn(p1);
    scenario.expect_object_state("frozen", true, false, 0);
}

/// Optional banish-on-play triggers follow both answers and respect their
/// filters: Beast bans items, the dragon bans any character, Moana only
/// characters named Te Kā.
#[test]
fn optional_play_triggers_banish_their_legal_targets() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // BREAK accepted banishes the chosen item.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("target", p2, "dinglehopper")
        .card_in_hand("beast", p1, "beast-hardheaded")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("beast"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["target"]),
        ])
        .play_card("beast")
        .expect_in_zone("target", Zone::Discard, p2);

    // Declined, the item stands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("target", p2, "dinglehopper")
        .card_in_hand("beast", p1, "beast-hardheaded")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("beast"), ChoiceScript::decline()])
        .play_card("beast")
        .expect_in_play("target", p2);

    // DRAGON FIRE accepted banishes any chosen character.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "mickey-mouse-steamboat-pilot")
        .card_in_hand("dragon", p1, "maleficent-monstrous-dragon")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 9)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("dragon"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .play_card("dragon")
        .expect_in_zone("victim", Zone::Discard, p2)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::Banished).affected(&["victim"]),
        );

    // Declined, everyone stays.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "mickey-mouse-steamboat-pilot")
        .card_in_hand("dragon", p1, "maleficent-monstrous-dragon")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 9)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("dragon"), ChoiceScript::decline()])
        .play_card("dragon")
        .expect_in_play("victim", p2);

    // THIS IS NOT WHO YOU ARE only reaches Te Kā.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("teka", p2, "te-ka-heartless")
        .card_in_play("bystander", p2, "mickey-mouse-steamboat-pilot")
        .card_in_hand("moana", p1, "moana-chosen-by-the-ocean")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("moana"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["teka"]),
        ])
        .play_card("moana")
        .expect_in_zone("teka", Zone::Discard, p2)
        .expect_in_play("bystander", p2);

    // Declined, Te Kā stands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("teka", p2, "te-ka-heartless")
        .card_in_hand("moana", p1, "moana-chosen-by-the-ocean")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("moana"), ChoiceScript::decline()])
        .play_card("moana")
        .expect_in_play("teka", p2);
}

/// Banish retaliation triggers answer their optional and demand the right
/// challenge participation, and the Sword of Truth banishes a Villain along
/// with itself.
#[test]
fn challenge_retaliation_and_item_banishes_follow_their_windows() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // NO TOUCHY!: banished while challenged, Kuzco drags the challenger down.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("kuzco", p2, "kuzco-temperamental-emperor")
        .arrange_object("kuzco", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", p1, "maui-demigod")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("kuzco"), ChoiceScript::accept()])
        .challenge("challenger", "kuzco")
        .expect_in_zone("kuzco", Zone::Discard, p2)
        .expect_in_zone("challenger", Zone::Discard, p1);

    // Declined, the challenger walks away.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("kuzco", p2, "kuzco-temperamental-emperor")
        .arrange_object("kuzco", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", p1, "maui-demigod")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("kuzco"), ChoiceScript::decline()])
        .challenge("challenger", "kuzco")
        .expect_in_zone("kuzco", Zone::Discard, p2)
        .expect_in_play("challenger", p1);

    // The trigger needs the defender role: Kuzco banished as a challenger
    // fires nothing.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("kuzco", p1, "kuzco-temperamental-emperor")
        .arrange_object("kuzco", ObjectArrangement::new().ready().dry())
        .card_in_play("scar", p2, "scar-mastermind")
        .arrange_object("scar", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .challenge("kuzco", "scar")
        .expect_in_zone("kuzco", Zone::Discard, p1)
        .expect_in_play("scar", p2);

    // HEROISM: banished as a challenger, Phillip may banish the defender.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("phillip", p1, "prince-phillip-dragonslayer")
        .arrange_object("phillip", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "maleficent-uninvited")
        .arrange_object("defender", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("phillip"), ChoiceScript::accept()])
        .challenge("phillip", "defender")
        .expect_in_zone("phillip", Zone::Discard, p1)
        .expect_in_zone("defender", Zone::Discard, p2);

    // Declined, the defender stands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("phillip", p1, "prince-phillip-dragonslayer")
        .arrange_object("phillip", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "maleficent-uninvited")
        .arrange_object("defender", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("phillip"), ChoiceScript::decline()])
        .challenge("phillip", "defender")
        .expect_in_zone("phillip", Zone::Discard, p1)
        .expect_in_play("defender", p2);

    // As a defender, Phillip's trigger never fires.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("phillip", p2, "prince-phillip-dragonslayer")
        .arrange_object("phillip", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", p1, "maui-demigod")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .challenge("challenger", "phillip")
        .expect_in_zone("phillip", Zone::Discard, p2)
        .expect_in_play("challenger", p1);

    // FINAL ENCHANTMENT banishes the chosen Villain with the item.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("sword", p1, "sword-of-truth")
        .card_in_play("villain", p2, "scar-fiery-usurper")
        .card_in_play("hero", p2, "mickey-mouse-steamboat-pilot")
        .begin_behavior()
        .script([ChoiceScript::cards(&["villain"])])
        .activate_ability("sword", "final_enchantment")
        .expect_in_zone("villain", Zone::Discard, p2)
        .expect_in_zone("sword", Zone::Discard, p1)
        .expect_in_play("hero", p2);
}

/// Damage effects land their exact amounts, banish at the willpower
/// checkpoint, and answer their optionals.
#[test]
fn damage_effects_deal_exact_amounts_and_banish_at_willpower() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Grab Your Sword hits each opposing character for 2.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("fragile", p2, "maleficent-biding-her-time")
        .card_in_play("sturdy", p2, "mickey-mouse-steamboat-pilot")
        .card_in_play("mine", p1, "olaf-friendly-snowman")
        .card_in_hand("sword", p1, "grab-your-sword")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("sword")
        .expect_in_zone("fragile", Zone::Discard, p2)
        .expect_object_state("sturdy", true, false, 2)
        .expect_object_state("mine", true, false, 0)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::DamageDealt).affected(&["sturdy"]),
        );

    // Stampede may only pile onto a damaged character.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hurt", p2, "mickey-mouse-steamboat-pilot")
        .arrange_object("hurt", ObjectArrangement::new().damage(1))
        .card_in_play("whole", p2, "abu-mischievous-monkey")
        .card_in_hand("stampede", p1, "stampede")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hurt"])])
        .play_card("stampede")
        .expect_object_state("hurt", true, false, 3)
        .expect_object_state("whole", true, false, 0);

    // QUICK SHOT: one damage for {E} and 2 ink.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("blaster", p1, "plasma-blaster")
        .card_in_play("victim", p2, "mickey-mouse-steamboat-pilot")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .activate_ability("blaster", "quick_shot")
        .expect_object_state("victim", true, false, 1)
        .expect_object_state("blaster", false, false, 0);

    // The second point banishes at the willpower checkpoint.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("blaster", p1, "plasma-blaster")
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .arrange_object("victim", ObjectArrangement::new().damage(1))
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .activate_ability("blaster", "quick_shot")
        .expect_in_zone("victim", Zone::Discard, p2);

    // STAGE A LITTLE ACCIDENT accepted: Hans's quest pokes for 1.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hans", p1, "hans-thirteenth-in-line")
        .arrange_object("hans", ObjectArrangement::new().ready().dry())
        .card_in_play("victim", p2, "olaf-friendly-snowman")
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("hans"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .quest("hans")
        .expect_lore(p1, 2)
        .expect_object_state("victim", true, false, 1);

    // Declined, the poke never lands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hans", p1, "hans-thirteenth-in-line")
        .arrange_object("hans", ObjectArrangement::new().ready().dry())
        .card_in_play("victim", p2, "olaf-friendly-snowman")
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("hans"), ChoiceScript::decline()])
        .quest("hans")
        .expect_object_state("victim", true, false, 0);

    // Another character's quest is ignored.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hans", p1, "hans-thirteenth-in-line")
        .card_in_play("ally", p1, "olaf-friendly-snowman")
        .arrange_object("ally", ObjectArrangement::new().ready().dry())
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .begin_behavior()
        .quest("ally")
        .expect_object_state("victim", true, false, 0);
}

/// Draw and discard effects move the right cards for the right choosers:
/// activated items and characters draw, on-play and on-challenge triggers
/// answer their optionals, and Flynn makes the challenger discard.
#[test]
fn draw_and_discard_effects_answer_their_choosers() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // SPEAK!: {E} and 4 ink buy one card.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mirror", p1, "magic-mirror")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .activate_ability("mirror", "speak")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));

    // I SUMMON THEE draws and exerts the Queen.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("queen", p1, "the-queen-wicked-and-vain")
        .arrange_object("queen", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .activate_ability("queen", "i_summon_thee")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_object_state("queen", false, false, 0);

    // CAST MY SPELL! accepted: Maleficent replaces herself in hand.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("sorceress", p1, "maleficent-sorceress")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("sorceress"), ChoiceScript::accept()])
        .play_card("sorceress")
        .expect_zone_count(Zone::Hand, p1, 1);

    // Declined, the hand stays empty.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("sorceress", p1, "maleficent-sorceress")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("sorceress"), ChoiceScript::decline()])
        .play_card("sorceress")
        .expect_zone_count(Zone::Hand, p1, 0);

    // TEA PARTY accepted: challenging the Hatter lets him draw.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hatter", p2, "mad-hatter-gracious-host")
        .arrange_object("hatter", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", p1, "abu-mischievous-monkey")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("hatter"), ChoiceScript::accept()])
        .challenge("challenger", "hatter")
        .expect_zone_count(Zone::Hand, p2, 1);

    // Challenging anyone else does not.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hatter", p2, "mad-hatter-gracious-host")
        .card_in_play("sitting", p2, "olaf-friendly-snowman")
        .arrange_object("sitting", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", p1, "abu-mischievous-monkey")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .challenge("challenger", "sitting")
        .expect_zone_count(Zone::Hand, p2, 0);

    // HERE COMES THE SMOLDER: the challenging player discards a card.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("flynn", p2, "flynn-rider-charming-rogue")
        .arrange_object("flynn", ObjectArrangement::new().exerted().dry())
        .card_in_hand("hand1", p1, "abu-mischievous-monkey")
        .card_in_hand("hand2", p1, "lilo-making-a-wish")
        .card_in_play("challenger", p1, "maleficent-biding-her-time")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("flynn"), ChoiceScript::cards(&["hand1"])])
        .challenge("challenger", "flynn")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_zone("hand1", Zone::Discard, p1);
}
