//! Structural control-flow card effects: per-player iteration
//! (`ForEachPlayer`), mode choices (`ChooseOne`), multi-trigger cards, and
//! effect-initiated plays (`PlayCards`).

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::values::{Characteristic, EventKind, PaymentPurpose};
use lorcana_core::state::{EventCause, PlayerId, Zone};
use support::{BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement};

/// Tangle: "Each opponent loses 1 lore." The `ForEachPlayer` clause resolves
/// once for every player in its scope in turn order, the `Iterated` player
/// reference pays the loss from the iterated player, and the controller —
/// outside the `AllOpponents` scope — is untouched. The harness fixture is
/// two-player, so the full scope is its single opponent; the count assertion
/// below pins that the whole scope resolved exactly once.
#[test]
fn tangle_makes_each_opponent_lose_one_lore_while_the_controller_keeps_theirs() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("song", p1, "tangle")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .lore(p2, 3)
        .begin_behavior()
        .play_card("song");

    scenario
        .expect_lore(p2, 2)
        .expect_lore(p1, 0)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::LoreLost).affecting_players(&[p2]),
        )
        .expect_event_order(&[EventKind::PlayedCard, EventKind::LoreLost]);

    let lore_lost_events =
        scenario.behavior_events().iter().filter(|event| event.kind == EventKind::LoreLost).count();
    assert_eq!(lore_lost_events, 1, "the per-player clause resolved once per scoped player");
}

/// You Have Forgotten Me: "Each opponent chooses and discards 2 cards." The
/// iterated player makes the choice, and the selection's `Iterated` owner
/// reference reads that same player's hand — the discarded cards leave the
/// opponent's hand for the opponent's discard while the controller's hand is
/// never a source.
#[test]
fn you_have_forgotten_me_lets_each_iterated_opponent_pick_their_own_discards() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("action", p1, "you-have-forgotten-me")
        .card_in_hand("lost1", p2, "abu-mischievous-monkey")
        .card_in_hand("lost2", p2, "abu-mischievous-monkey")
        .card_in_hand("kept", p2, "abu-mischievous-monkey")
        .card_in_hand("mine", p1, "abu-mischievous-monkey")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::cards(&["lost1", "lost2"])])
        .play_card("action");

    scenario
        .expect_in_zone("lost1", Zone::Discard, p2)
        .expect_in_zone("lost2", Zone::Discard, p2)
        .expect_in_zone("kept", Zone::Hand, p2)
        .expect_in_zone("mine", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p2, 1)
        .expect_zone_count(Zone::Discard, p2, 2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardDiscarded).affected(&["lost1"]),
        )
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardDiscarded).affected(&["lost2"]),
        )
        .expect_event_order(&[
            EventKind::PlayedCard,
            EventKind::CardDiscarded,
            EventKind::CardDiscarded,
        ]);
}

/// Aladdin – Heroic Outlaw: "During your turn, whenever this character
/// banishes another character in a challenge, you gain 2 lore and each
/// opponent loses 2 lore." The challenge-banish trigger swings lore both
/// ways with deterministic event order, and a banish outside a challenge
/// (Sword of Truth's FINAL ENCHANTMENT) never fires it.
#[test]
fn aladdin_heroic_outlaw_swings_lore_on_challenge_banishes_only() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("aladdin", p1, "aladdin-heroic-outlaw")
        .arrange_object("aladdin", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .lore(p2, 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("aladdin")])
        .challenge("aladdin", "defender");

    scenario
        .expect_in_zone("defender", Zone::Discard, p2)
        .expect_lore(p1, 2)
        .expect_lore(p2, 2)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::LoreGained).affecting_players(&[p1]),
        )
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::LoreLost).affecting_players(&[p2]),
        )
        .expect_event_order(&[
            EventKind::CharacterBanishedInChallenge,
            EventKind::LoreGained,
            EventKind::LoreLost,
        ]);

    // A non-challenge banish of a Villain records no challenge-banish event,
    // so DARING EXPLOIT stays silent and nobody's lore moves.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("aladdin", p1, "aladdin-heroic-outlaw")
        .card_in_play("sword", p1, "sword-of-truth")
        .card_in_play("villain", p2, "yzma-alchemist")
        .lore(p2, 4)
        .begin_behavior()
        .script([ChoiceScript::cards(&["villain"])])
        .activate_ability("sword", "final_enchantment");

    scenario.expect_in_zone("villain", Zone::Discard, p2).expect_lore(p1, 0).expect_lore(p2, 4);
    assert!(
        scenario.behavior_events().iter().all(|event| {
            !matches!(
                event.kind,
                EventKind::CharacterBanishedInChallenge
                    | EventKind::LoreGained
                    | EventKind::LoreLost
            )
        }),
        "DARING EXPLOIT fired on a non-challenge banish; events: {:?}",
        scenario.behavior_events()
    );
}

/// Yzma – Alchemist: "Whenever this character quests, look at the top card
/// of your deck. Put it on either the top or the bottom of your deck." The
/// quest trigger offers exactly the two printed modes and only the chosen
/// mode resolves, so the looked-at card moves to exactly one end of the deck.
#[test]
fn yzma_alchemist_quest_look_moves_the_looked_card_to_only_the_chosen_end() {
    let p1 = PlayerId::new(1);

    // Mode 0 is the top placement: the card stays on top and never reaches
    // the bottom.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("yzma", p1, "yzma-alchemist")
        .arrange_object("yzma", ObjectArrangement::new().ready().dry())
        .card_in_deck("looked", p1, "abu-mischievous-monkey")
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("yzma"), ChoiceScript::Mode(0)])
        .quest("yzma");

    let deck =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec();
    assert_eq!(
        deck.last().copied(),
        Some(scenario.card("looked")),
        "the top mode kept the looked card on top"
    );
    assert_ne!(deck.first().copied(), Some(scenario.card("looked")), "the bottom mode did not run");

    // Mode 1 is the bottom placement: the card lands under the whole deck.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("yzma", p1, "yzma-alchemist")
        .arrange_object("yzma", ObjectArrangement::new().ready().dry())
        .card_in_deck("looked", p1, "abu-mischievous-monkey")
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("yzma"), ChoiceScript::Mode(1)])
        .quest("yzma");

    let deck =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec();
    assert_eq!(
        deck.first().copied(),
        Some(scenario.card("looked")),
        "the bottom mode moved the looked card under the deck"
    );
    assert_ne!(deck.last().copied(), Some(scenario.card("looked")), "the top mode did not run");
}

/// Tinker Bell – Giant Fairy: "When you play this character, deal 1 damage
/// to each opposing character." ROCK THE BOAT fires on her play event and
/// hits every opposing character exactly once; her own side is untouched,
/// and the banish trigger (PUNY PIRATE) is a different event and stays
/// silent during a plain play.
#[test]
fn tinker_bell_giant_fairy_play_deals_one_damage_to_each_opposing_character_only() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("ally", p1, "abu-mischievous-monkey")
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .card_in_play("other", p2, "maui-demigod")
        .card_in_hand("bell", p1, "tinker-bell-giant-fairy")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("bell")])
        .play_card("bell");

    scenario
        .expect_object_state("victim", true, false, 1)
        .expect_object_state("other", true, false, 1)
        .expect_object_state("ally", true, false, 0)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageDealt).source("bell"));

    assert!(
        scenario
            .behavior_events()
            .iter()
            .all(|event| event.kind != EventKind::CharacterBanishedInChallenge),
        "PUNY PIRATE fired on a play, which is not a challenge banish; events: {:?}",
        scenario.behavior_events()
    );
}

/// Tinker Bell – Giant Fairy: "During your turn, whenever this character
/// banishes another character in a challenge, you may deal 2 damage to
/// chosen opposing character." PUNY PIRATE is optional, fires only on her
/// own challenge banishes (never on another character's banish, and never
/// with ROCK THE BOAT's play damage riding along), and declining leaves the
/// battlefield untouched.
#[test]
fn tinker_bell_giant_fairy_banish_bonus_is_hers_alone_and_optional() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Accepted: the chosen opposing character takes exactly the printed 2.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("bell", p1, "tinker-bell-giant-fairy")
        .arrange_object("bell", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_play("bystander", p2, "maui-demigod")
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("bell"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["bystander"]),
        ])
        .challenge("bell", "defender");

    scenario
        .expect_in_zone("defender", Zone::Discard, p2)
        .expect_object_state("bystander", true, false, 2)
        .expect_object_state("bell", false, false, 3)
        .expect_event_order(&[EventKind::CharacterBanishedInChallenge, EventKind::DamageDealt]);

    // Declined: the optional answer ends the trigger without a target and
    // the bystander keeps its clean state.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("bell", p1, "tinker-bell-giant-fairy")
        .arrange_object("bell", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_play("bystander", p2, "maui-demigod")
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("bell"), ChoiceScript::decline()])
        .challenge("bell", "defender");

    scenario.expect_in_zone("defender", Zone::Discard, p2).expect_object_state(
        "bystander",
        true,
        false,
        0,
    );

    // Another character banishing is not her trigger: the Maui challenger
    // banishes the same defender and PUNY PIRATE never asks.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("bell", p1, "tinker-bell-giant-fairy")
        .card_in_play("rival", p1, "maui-demigod")
        .arrange_object("rival", ObjectArrangement::new().ready().dry())
        .card_in_play("defender", p2, "abu-mischievous-monkey")
        .arrange_object("defender", ObjectArrangement::new().exerted())
        .card_in_play("bystander", p2, "maui-demigod")
        .begin_behavior()
        .challenge("rival", "defender");

    scenario.expect_in_zone("defender", Zone::Discard, p2).expect_object_state(
        "bystander",
        true,
        false,
        0,
    );
}

/// Just in Time: "You may play a character with cost 5 or less for free."
/// The effect-initiated play moves the chosen hand character through the
/// normal play seam — a `PlayedCard` event and the same drying a turn play
/// applies, but no ink charged — and the played character's own play trigger
/// (Maximus' HORSE KICK) resolves as nested work on top of the action.
#[test]
fn just_in_time_plays_a_chosen_hand_character_for_free_and_its_play_trigger_fires() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .card_in_hand("action", p1, "just-in-time")
        .card_in_hand("maximus", p1, "maximus-relentless-pursuer")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([
            ChoiceScript::accept(),
            ChoiceScript::cards(&["maximus"]),
            ChoiceScript::bag_from_source("maximus"),
            ChoiceScript::cards(&["victim"]),
        ])
        .play_card("action");

    scenario
        .expect_in_play("maximus", p1)
        .expect_object_state("maximus", true, true, 0)
        .expect_characteristic("victim", Characteristic::Strength, 1)
        .expect_zone_count(Zone::Inkwell, p1, 3)
        .expect_behavior_event(
            EventExpectation::new()
                .kind(EventKind::PlayedCard)
                .affected(&["maximus"])
                .cause(EventCause::Ability),
        );

    // The only ink-charged payment is Just in Time's own action cost (the
    // PlayAction purpose); the effect-initiated play is free — any payment
    // recorded for it consumed no ink at all (CR 4.3.5 "for free").
    let mut action_payments = 0;
    for event in scenario.behavior_events() {
        let Some(payment) = event.payment else { continue };
        if payment.purpose == PaymentPurpose::PlayAction {
            action_payments += 1;
        } else {
            assert!(
                !payment.used_ink_cards && !payment.used_ink_drop_counters,
                "the effect-initiated play must be free; payment: {payment:?}"
            );
        }
    }
    assert_eq!(action_payments, 1, "only Just in Time itself was paid for");

    // Declined, no character is pulled from the hand and no ink moves.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("action", p1, "just-in-time")
        .card_in_hand("maximus", p1, "maximus-relentless-pursuer")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::decline()])
        .play_card("action");

    scenario.expect_in_zone("maximus", Zone::Hand, p1).expect_zone_count(Zone::Inkwell, p1, 3);
}
