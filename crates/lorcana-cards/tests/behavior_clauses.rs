//! Multi-clause card effects: sequences, return-to-hand movements,
//! draw-then-discard, cost-gated (`PayThen`) clauses, conditional (`If`)
//! clauses, and payment reductions.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::ability::AbilityId;
use lorcana_core::expression::values::{EventKind, PaymentPurpose};
use lorcana_core::resolution::{ChoiceRequest, OptionalAnswer};
use lorcana_core::state::{CardInstanceId, PlayerId, Visibility, Zone};
use lorcana_core::turn::TurnCommand;
use support::{
    pending_bag_entry, BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement,
};

/// Optional on-play returns follow both answers: Genie bounces an opposing
/// character but never a Ward-protected one (CR 8.15.1), Lady Tremaine
/// retrieves an action from the discard, and a declined return changes
/// nothing.
#[test]
fn optional_on_play_returns_follow_their_answers_and_respect_ward() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // DISAPPEAR accepted: the chosen character returns to its own hand.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "olaf-friendly-snowman")
        .card_in_hand("genie", p1, "genie-on-the-job")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("genie"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .play_card("genie")
        .expect_in_zone("victim", Zone::Hand, p2)
        .expect_in_play("genie", p1);

    // Declined, the character stands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "olaf-friendly-snowman")
        .card_in_hand("genie", p1, "genie-on-the-job")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("genie"), ChoiceScript::decline()])
        .play_card("genie")
        .expect_in_play("victim", p2);

    // An opposing Ward character is not offered (CR 8.15.1); the
    // controller's own Ward character is.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("own-ward", p1, "aladdin-prince-ali")
        .card_in_play("opposing-ward", p2, "aladdin-prince-ali")
        .card_in_hand("genie", p1, "genie-on-the-job")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6);
    let genie = scenario.card("genie");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: genie,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play genie");
    let entry = pending_bag_entry(scenario.machine());
    scenario.machine_mut().submit_bag_ability(entry).expect("resolve the trigger");
    scenario.machine_mut().submit_optional(OptionalAnswer::Accepted).expect("accept the return");

    let ChoiceRequest::Cards { candidates, .. } =
        scenario.machine().pending_choice().expect("pending").request
    else {
        panic!("expected the return-to-hand choice");
    };
    let opposing_ward = scenario.card("opposing-ward");
    let own_ward = scenario.card("own-ward");
    assert!(
        !candidates.contains(&opposing_ward),
        "an opposing Ward character is not offered: {candidates:?}"
    );
    assert!(candidates.contains(&own_ward), "the own Ward character is offered: {candidates:?}");
    scenario.machine_mut().submit_cards(&[own_ward]).expect("return the own Ward character");
    scenario.pump().expect("genie resolves");
    scenario.expect_in_zone("own-ward", Zone::Hand, p1).expect_in_play("opposing-ward", p2);

    // DO IT AGAIN! accepted: Lady Tremaine retrieves an action from the
    // discard; declined, it stays there.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("chill", p1, "sudden-chill")
        .card_in_hand("tremaine", p1, "lady-tremaine-wicked-stepmother")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("tremaine"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["chill"]),
        ])
        .play_card("tremaine")
        .expect_in_zone("chill", Zone::Hand, p1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("chill", p1, "sudden-chill")
        .card_in_hand("tremaine", p1, "lady-tremaine-wicked-stepmother")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("tremaine"), ChoiceScript::decline()])
        .play_card("tremaine")
        .expect_in_zone("chill", Zone::Discard, p1);
}

/// Discard returns obey their card filters and resolve with no effect when
/// nothing matches: Captain Hook only retrieves Fire the Cannons!, Hades
/// must (no "may") return a character and skips the clause on a miss,
/// Do It Again! ignores characters, If It's Not Baroque ignores everything
/// but items, and Part of Your World ignores actions.
#[test]
fn discard_returns_obey_their_filters_and_empty_candidates() {
    let p1 = PlayerId::new(1);

    // DOUBLE THE POWDER! accepted with the named action in the discard.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("cannons", p1, "fire-the-cannons")
        .card_in_hand("hook", p1, "captain-hook-captain-of-the-jolly-roger")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("hook"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["cannons"]),
        ])
        .play_card("hook")
        .expect_in_zone("cannons", Zone::Hand, p1)
        .expect_in_play("hook", p1);

    // A different action in the discard matches nothing: the accepted
    // clause resolves with no effect and the card stays in the discard.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("chill", p1, "sudden-chill")
        .card_in_hand("hook", p1, "captain-hook-captain-of-the-jolly-roger")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("hook"), ChoiceScript::accept()])
        .play_card("hook")
        .expect_in_zone("chill", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 0);

    // WELL OF SOULS is mandatory: the trigger always resolves and the
    // character returns.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("olaf", p1, "olaf-friendly-snowman")
        .card_in_hand("hades", p1, "hades-lord-of-the-underworld")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("hades"), ChoiceScript::cards(&["olaf"])])
        .play_card("hades")
        .expect_in_zone("olaf", Zone::Hand, p1)
        .expect_in_play("hades", p1);

    // No character in the discard: the mandatory clause resolves with no
    // effect and offers no choice.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("chill", p1, "sudden-chill")
        .card_in_hand("hades", p1, "hades-lord-of-the-underworld")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("hades")])
        .play_card("hades")
        .expect_in_zone("chill", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 0);

    // Do It Again! only offers actions from the discard.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("chill", p1, "sudden-chill")
        .card_in_discard("olaf", p1, "olaf-friendly-snowman")
        .card_in_hand("again", p1, "do-it-again")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["chill"])])
        .play_card("again")
        .expect_in_zone("chill", Zone::Hand, p1)
        .expect_in_zone("olaf", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 1);

    // If It's Not Baroque only offers items from the discard.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("dingle", p1, "dinglehopper")
        .card_in_discard("olaf", p1, "olaf-friendly-snowman")
        .card_in_hand("baroque", p1, "if-its-not-baroque")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["dingle"])])
        .play_card("baroque")
        .expect_in_zone("dingle", Zone::Hand, p1)
        .expect_in_zone("olaf", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 1);

    // Part of Your World only offers character cards from the discard.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("olaf", p1, "olaf-friendly-snowman")
        .card_in_discard("chill", p1, "sudden-chill")
        .card_in_hand("world", p1, "part-of-your-world")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["olaf"])])
        .play_card("world")
        .expect_in_zone("olaf", Zone::Hand, p1)
        .expect_in_zone("chill", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 1);
}

/// "Chosen character" returns land in the character's own player's hand:
/// Mother Knows Best bounces an opposing character to its player, and
/// Cruella — banished as the challenge's victim — may pull the challenger
/// back to its player's hand.
#[test]
fn chosen_returns_move_cards_to_their_owners_hand() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Mother Knows Best: the opposing character returns to p2's hand.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "olaf-friendly-snowman")
        .card_in_play("mine", p1, "abu-mischievous-monkey")
        .card_in_hand("mother", p1, "mother-knows-best")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("mother")
        .expect_in_zone("victim", Zone::Hand, p2)
        .expect_in_play("mine", p1);

    // YOU'LL BE SORRY! accepted: Cruella drags the challenger home.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cruella", p2, "cruella-de-vil-miserable-as-usual")
        .arrange_object("cruella", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", p1, "maui-demigod")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("cruella"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["challenger"]),
        ])
        .challenge("challenger", "cruella")
        .expect_in_zone("cruella", Zone::Discard, p2)
        .expect_in_zone("challenger", Zone::Hand, p1);

    // Declined, the challenger stays in play.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cruella", p2, "cruella-de-vil-miserable-as-usual")
        .arrange_object("cruella", ObjectArrangement::new().exerted().dry())
        .card_in_play("challenger", p1, "maui-demigod")
        .arrange_object("challenger", ObjectArrangement::new().ready().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("cruella"), ChoiceScript::decline()])
        .challenge("challenger", "cruella")
        .expect_in_zone("cruella", Zone::Discard, p2)
        .expect_in_play("challenger", p1);
}

/// IS THERE A DOWNSIDE TO THIS? buries the chosen opposing character in
/// its player's inkwell: facedown, ready ink (CR 7.5.6 adds no exertion —
/// only cards that say "exerted" enter exerted), gone from play.
#[test]
fn hades_schemer_buries_opposing_characters_in_their_inkwell() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "olaf-friendly-snowman")
        .card_in_hand("hades", p1, "hades-infernal-schemer")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("hades"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["victim"]),
        ])
        .play_card("hades");

    let victim = scenario.card("victim");
    let state = scenario.machine().state();
    let location =
        state.instances.get(&victim).and_then(|instance| instance.location).expect("moved");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p2));
    assert!(!state.exerted_ink.contains(&victim), "effect ink enters ready (CR 7.5.6)");
    scenario.expect_in_play("hades", p1);

    // Declined, the character stands.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "olaf-friendly-snowman")
        .card_in_hand("hades", p1, "hades-infernal-schemer")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("hades"), ChoiceScript::decline()])
        .play_card("hades")
        .expect_in_play("victim", p2);
}

/// GO AHEAD AND SIGN moves any hand card into the inkwell as ready ink
/// (CR 4.2.3.2, CR 7.5.6), exerts the quill, and may be used again once
/// the quill is readied on a later turn.
#[test]
fn fishbone_quill_signs_hand_cards_into_the_inkwell() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("quill", p1, "fishbone-quill")
        .card_in_hand("lilo", p1, "lilo-making-a-wish")
        .card_in_hand("olaf", p1, "olaf-friendly-snowman")
        .begin_behavior()
        .script([ChoiceScript::cards(&["lilo"])])
        .activate_ability("quill", "go_ahead_and_sign");

    let lilo = scenario.card("lilo");
    let state = scenario.machine().state();
    let location =
        state.instances.get(&lilo).and_then(|instance| instance.location).expect("moved");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1));
    assert!(!state.exerted_ink.contains(&lilo), "signed ink enters ready (CR 7.5.6)");
    scenario
        .expect_object_state("quill", false, false, 0)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_zone("olaf", Zone::Hand, p1);

    // The exerted quill cannot sign again this turn.
    let quill = scenario.object("quill");
    scenario.expect_command_rejected(TurnCommand::ActivateAbility {
        object: quill,
        ability: AbilityId::new("go_ahead_and_sign").expect("valid ability id"),
    });

    // After a round of turns the quill is readied and signs again.
    scenario.end_turn(p1).end_turn(p2);
    scenario
        .script([ChoiceScript::cards(&["olaf"])])
        .activate_ability("quill", "go_ahead_and_sign")
        .expect_in_zone("olaf", Zone::Inkwell, p1);
}

/// Draw-then-discard sequences draw first and discard after, in that
/// order: Ransack draws 2 and discards 2, Tinker Bell's {E} draws and
/// discards one, and Simba's optional does both when accepted and
/// nothing when declined.
#[test]
fn draw_then_discard_sequences_keep_their_order() {
    let p1 = PlayerId::new(1);

    // Ransack: draw 2, then choose and discard 2.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("hand1", p1, "abu-mischievous-monkey")
        .card_in_hand("hand2", p1, "lilo-making-a-wish")
        .card_in_hand("ransack", p1, "ransack")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::cards(&["hand1", "hand2"])])
        .play_card("ransack")
        .expect_zone_count(Zone::Hand, p1, 2)
        .expect_in_zone("hand1", Zone::Discard, p1)
        .expect_in_zone("hand2", Zone::Discard, p1)
        .expect_event_order(&[
            EventKind::PlayedCard,
            EventKind::CardDrawn,
            EventKind::CardDrawn,
            EventKind::CardDiscarded,
            EventKind::CardDiscarded,
        ]);

    // BATTLE PLANS: {E} draws and discards one.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tink", p1, "tinker-bell-tiny-tactician")
        .arrange_object("tink", ObjectArrangement::new().ready().dry())
        .card_in_hand("hand1", p1, "abu-mischievous-monkey")
        .card_in_hand("hand2", p1, "lilo-making-a-wish")
        .begin_behavior()
        .script([ChoiceScript::cards(&["hand1"])])
        .activate_ability("tink", "battle_plans")
        .expect_object_state("tink", false, false, 0)
        .expect_zone_count(Zone::Hand, p1, 2)
        .expect_in_zone("hand1", Zone::Discard, p1)
        .expect_event_order(&[EventKind::CardDrawn, EventKind::CardDiscarded]);

    // GUESS WHAT? accepted: draw 1, then discard 1.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("hand1", p1, "abu-mischievous-monkey")
        .card_in_hand("simba", p1, "simba-future-king")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("simba"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["hand1"]),
        ])
        .play_card("simba")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_zone("hand1", Zone::Discard, p1)
        .expect_event_order(&[EventKind::CardDrawn, EventKind::CardDiscarded]);

    // Declined: neither clause runs.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("hand1", p1, "abu-mischievous-monkey")
        .card_in_hand("simba", p1, "simba-future-king")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("simba"), ChoiceScript::decline()])
        .play_card("simba")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_zone("hand1", Zone::Hand, p1);
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        0,
        "the declined sequence draws nothing"
    );
}

/// NOW, SING! gates its draw behind a 1-ink payment: with ink available the
/// accepted trigger pays and draws; with the inkwell exhausted the accepted
/// payment fails, draws nothing, and leaves no payment behind.
#[test]
fn ursulas_shell_necklace_pays_ink_before_drawing() {
    let p1 = PlayerId::new(1);

    // The song resolves first (CR 1.7.2), then the trigger: 2 song draws
    // plus 1 paid draw, and the paid ink leaves one less ready ink.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("necklace", p1, "ursulas-shell-necklace")
        .card_in_hand("friends", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("necklace"), ChoiceScript::accept()])
        .play_card("friends")
        .expect_zone_count(Zone::Hand, p1, 3)
        .expect_event_order(&[
            EventKind::PlayedCard,
            EventKind::CardDrawn,
            EventKind::CardDrawn,
            EventKind::CardDrawn,
        ])
        .expect_behavior_event(
            EventExpectation::new()
                .kind(EventKind::PaymentApplied)
                .paid_for(PaymentPurpose::EffectCost),
        );
    assert_eq!(scenario.machine().state().available_ink(p1).expect("ink"), 0);

    // Three ink buy the song only; the accepted 1-ink payment fails and
    // the draw never happens.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("necklace", p1, "ursulas-shell-necklace")
        .card_in_hand("friends", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("necklace"), ChoiceScript::accept()])
        .play_card("friends")
        .expect_zone_count(Zone::Hand, p1, 2);
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        2,
        "the unpayable draw is skipped"
    );
    assert_eq!(scenario.machine().state().available_ink(p1).expect("ink"), 0);
}

/// SHOW ME draws only from an empty hand: the {E} and 3-ink cost is paid
/// either way, and the failed condition resolves the ability with no
/// effect (CR 1.7.7).
#[test]
fn beasts_mirror_draws_only_from_an_empty_hand() {
    let p1 = PlayerId::new(1);

    // Empty hand: the condition holds and the draw happens.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mirror", p1, "beasts-mirror")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .activate_ability("mirror", "show_me")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_object_state("mirror", false, false, 0);
    assert_eq!(scenario.machine().state().available_ink(p1).expect("ink"), 0);

    // A card in hand: the cost is still paid but the `If` branch draws
    // nothing.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mirror", p1, "beasts-mirror")
        .card_in_hand("lilo", p1, "lilo-making-a-wish")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .activate_ability("mirror", "show_me")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_object_state("mirror", false, false, 0);
    assert_eq!(scenario.machine().state().available_ink(p1).expect("ink"), 0);
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        0,
        "the false `If` branch draws nothing"
    );
}

/// THE CARDS WILL TELL reduces only the next action's payment this turn:
/// the reduced play quotes 2 for a declared 3 and consumes the modifier,
/// non-action plays and later actions pay in full, and the modifier does
/// not survive into the next turn (CR 4.3.6).
#[test]
fn dr_faciliers_cards_reduces_only_the_next_action_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cards", p1, "dr-faciliers-cards")
        .card_in_hand("da1", p1, "do-it-again")
        .card_in_hand("olaf", p1, "olaf-friendly-snowman")
        .card_in_hand("sword", p1, "grab-your-sword")
        .card_in_hand("da2", p1, "do-it-again")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 13)
        .begin_behavior()
        .activate_ability("cards", "the_cards_will_tell")
        .play_card("da1")
        .play_card("olaf")
        .play_card("sword");

    let history = &scenario.machine().state().payment_history;
    let reduced = history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card("da1")))
        .expect("reduced play payment record");
    assert_eq!((reduced.declared_ink, reduced.quoted_ink), (3, 2), "the action pays 1 less");
    assert_eq!(reduced.modifier_adjustment, -1);
    assert_eq!(reduced.consumed_modifiers.len(), 1, "the reduction is consumed");

    let character = history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card("olaf")))
        .expect("character play payment record");
    assert_eq!(
        (character.declared_ink, character.quoted_ink),
        (1, 1),
        "the reduction skips characters"
    );
    assert_eq!(character.consumed_modifiers.len(), 0);

    let later = history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card("sword")))
        .expect("later action payment record");
    assert_eq!(
        (later.declared_ink, later.quoted_ink),
        (5, 5),
        "the consumed reduction does not apply again"
    );
    assert_eq!(later.consumed_modifiers.len(), 0);

    // The ThisTurn duration expires with the turn: the next turn's action
    // pays in full.
    scenario.end_turn(p1).end_turn(p2);
    scenario.script([ChoiceScript::cards(&["da1"])]).play_card("da2");
    let next_turn = scenario
        .machine()
        .state()
        .payment_history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card("da2")))
        .expect("next-turn play payment record");
    assert_eq!(
        (next_turn.declared_ink, next_turn.quoted_ink),
        (3, 3),
        "the reduction does not survive the turn"
    );
}

/// ADORING FANS exerts the triggering cheap character to draw: accepted,
/// the played character enters play exerted and the controller draws;
/// declined, neither happens; a cost-3 play never triggers.
#[test]
fn stitch_rock_star_exerts_the_played_character_to_draw() {
    let p1 = PlayerId::new(1);

    // Accepted: the played character is exerted and Stitch's controller
    // draws.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("stitch", p1, "stitch-rock-star")
        .card_in_hand("fresh", p1, "olaf-friendly-snowman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("stitch"), ChoiceScript::accept()])
        .play_card("fresh")
        .expect_object_state("fresh", false, true, 0)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));

    // Declined: the character stays ready and no card is drawn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("stitch", p1, "stitch-rock-star")
        .card_in_hand("fresh", p1, "olaf-friendly-snowman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("stitch"), ChoiceScript::decline()])
        .play_card("fresh")
        .expect_object_state("fresh", true, true, 0)
        .expect_zone_count(Zone::Hand, p1, 0);

    // A cost-3 character is outside the "cost 2 or less" filter.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("stitch", p1, "stitch-rock-star")
        .card_in_hand("pricey", p1, "mickey-mouse-steamboat-pilot")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .play_card("pricey")
        .expect_object_state("pricey", true, true, 0)
        .expect_zone_count(Zone::Hand, p1, 0);
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        0,
        "the filtered play triggers nothing"
    );
}

/// Leaves `player` a deck of exactly the kept cards (top last) by moving
/// every other deck card into the discard; a bespoke synthetic zone move the
/// drivers cannot express.
fn strip_deck_except(scenario: &mut BehaviorScenario, player: PlayerId, keep: &[CardInstanceId]) {
    let deck = scenario
        .machine()
        .state()
        .zones
        .cards_in_zone(Zone::Deck, player)
        .expect("deck contents")
        .to_vec();
    for card in deck {
        if keep.contains(&card) {
            continue;
        }
        scenario
            .machine_mut()
            .state_mut()
            .move_card(card, Zone::Discard, player, Visibility::FaceUp, None)
            .expect("strip deck card");
    }
}

/// Ransack's discard follows the draw: the two freshly drawn cards are legal
/// "choose and discard 2" candidates, and the pre-existing hand card can
/// survive (CR 6.1.5.2, CR 2.2.2).
#[test]
fn ransack_discards_freshly_drawn_cards() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("kept", p1, "abu-mischievous-monkey")
        .card_in_deck("drawn-one", p1, "sudden-chill")
        .card_in_deck("drawn-two", p1, "lilo-making-a-wish")
        .card_in_hand("ransack", p1, "ransack")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::cards(&["drawn-one", "drawn-two"])])
        .play_card("ransack")
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_zone("kept", Zone::Hand, p1)
        .expect_in_zone("drawn-one", Zone::Discard, p1)
        .expect_in_zone("drawn-two", Zone::Discard, p1)
        .expect_event_order(&[
            EventKind::PlayedCard,
            EventKind::CardDrawn,
            EventKind::CardDrawn,
            EventKind::CardDiscarded,
            EventKind::CardDiscarded,
        ]);
}

/// Regression: after a short draw leaves only one card in hand, the
/// printed "choose and discard 2 cards" still discards what the hand holds
/// (CR 1.2.3, CR 6.1.2: do as much as you can), instead of fizzling as an
/// unavailable mandatory choice. A candidate shortfall clamps the
/// selection's minimum to what exists; only zero candidates fizzle
/// (CR 1.7.7).
#[test]
fn ransack_short_draw_still_discards_the_available_card() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_deck("last", p1, "sudden-chill")
        .card_in_hand("ransack", p1, "ransack")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2);
    let last = scenario.card("last");
    strip_deck_except(&mut scenario, p1, &[last]);
    scenario
        .begin_behavior()
        .script([ChoiceScript::cards(&["last"])])
        .play_card("ransack")
        .expect_zone_count(Zone::Hand, p1, 0)
        .expect_in_zone("last", Zone::Discard, p1);
}

/// BATTLE PLANS (tinker-bell-tiny-tactician): an exerted Tinker Bell cannot
/// activate ({E} cost, CR 4.4.2.1), and with an empty hand the freshly drawn
/// card is the only discard candidate and is discarded (CR 6.1.5.2).
#[test]
fn tinker_bell_tiny_tactician_rejects_exerted_activation_and_discards_the_only_drawn_card() {
    let p1 = PlayerId::new(1);

    // Exerted: the activation is rejected and changes nothing.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tink", p1, "tinker-bell-tiny-tactician")
        .arrange_object("tink", ObjectArrangement::new().exerted().dry())
        .begin_behavior();
    let tink = scenario.object("tink");
    scenario.expect_command_rejected(TurnCommand::ActivateAbility {
        object: tink,
        ability: AbilityId::new("battle_plans").expect("valid ability id"),
    });

    // Empty hand: the drawn card is the only candidate and gets discarded.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tink", p1, "tinker-bell-tiny-tactician")
        .arrange_object("tink", ObjectArrangement::new().ready().dry())
        .card_in_deck("drawn", p1, "sudden-chill")
        .begin_behavior()
        .script([ChoiceScript::cards(&["drawn"])])
        .activate_ability("tink", "battle_plans")
        .expect_object_state("tink", false, false, 0)
        .expect_zone_count(Zone::Hand, p1, 0)
        .expect_in_zone("drawn", Zone::Discard, p1)
        .expect_event_order(&[EventKind::CardDrawn, EventKind::CardDiscarded]);
}
