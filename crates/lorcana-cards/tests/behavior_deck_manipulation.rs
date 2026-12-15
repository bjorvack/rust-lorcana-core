//! Deck-manipulation card effects: private looks, public reveals, ordering
//! choices, and the "the rest" semantics of moving part of a looked-at group.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::ability::AbilityId;
use lorcana_core::expression::values::EventKind;
use lorcana_core::state::{CardInstanceId, PlayerId, Visibility, Zone};
use lorcana_core::turn::TurnCommand;
use support::{BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement};

/// The contents of `player`'s deck, bottom first: the last entry is the top
/// card the next draw takes.
fn deck_of(scenario: &BehaviorScenario, player: PlayerId) -> Vec<CardInstanceId> {
    scenario
        .machine()
        .state()
        .zones
        .cards_in_zone(Zone::Deck, player)
        .expect("deck contents")
        .to_vec()
}

/// Reveal events that made at least one card publicly known. Private looks
/// record no reveal event (CR 1.9), and an empty reveal names no card.
fn public_reveals(scenario: &BehaviorScenario) -> usize {
    scenario
        .behavior_events()
        .iter()
        .filter(|event| event.kind == EventKind::CardRevealed && !event.affected_cards.is_empty())
        .count()
}

/// BE OUR GUEST accepted: the look at the top 4 stays private, the chosen
/// character is revealed publicly and taken into the hand, and the rest of
/// the looked group goes under the deck in the chosen order.
#[test]
fn be_our_guest_reveals_a_chosen_character_and_orders_the_rest_under_the_deck() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("guest", p1, "be-our-guest")
        .card_in_deck("chill", p1, "sudden-chill")
        .card_in_deck("again", p1, "do-it-again")
        .card_in_deck("cannons", p1, "fire-the-cannons")
        .card_in_deck("olaf", p1, "olaf-friendly-snowman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([
            ChoiceScript::cards(&["olaf"]),
            ChoiceScript::ordering(&["chill", "cannons", "again"]),
        ])
        .play_card("guest")
        .expect_in_zone("olaf", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 1);

    // The reveal is public and names exactly the taken character; the other
    // three looked cards stay private.
    scenario.expect_behavior_event(
        EventExpectation::new().kind(EventKind::CardRevealed).affected(&["olaf"]),
    );
    assert_eq!(public_reveals(&scenario), 1, "only the taken character is revealed");

    // The rest landed under the deck in the submitted bottom-to-top order.
    let deck = deck_of(&scenario, p1);
    assert_eq!(deck.len(), 43, "no card was lost or duplicated");
    assert_eq!(
        &deck[..3],
        &[scenario.card("chill"), scenario.card("cannons"), scenario.card("again")],
        "the rest went to the bottom in the chosen order"
    );
}

/// BE OUR GUEST reveals nothing when the player takes no character despite
/// one being available ("you may"), and offers no character choice at all
/// when the looked four contain none; both ways all four looked cards go to
/// the bottom of the deck.
#[test]
fn be_our_guest_reveals_nothing_when_declined_or_when_no_character_is_looked_at() {
    let p1 = PlayerId::new(1);

    // A character is available but the player takes none: no reveal event,
    // and every looked card goes under the deck.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("guest", p1, "be-our-guest")
        .card_in_deck("chill", p1, "sudden-chill")
        .card_in_deck("again", p1, "do-it-again")
        .card_in_deck("cannons", p1, "fire-the-cannons")
        .card_in_deck("olaf", p1, "olaf-friendly-snowman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([
            ChoiceScript::cards(&[]),
            ChoiceScript::ordering(&["chill", "again", "cannons", "olaf"]),
        ])
        .play_card("guest")
        .expect_zone_count(Zone::Hand, p1, 0);
    assert_eq!(public_reveals(&scenario), 0, "declining the reveal reveals nothing");
    let deck = deck_of(&scenario, p1);
    assert_eq!(
        &deck[..4],
        &[
            scenario.card("chill"),
            scenario.card("again"),
            scenario.card("cannons"),
            scenario.card("olaf"),
        ],
        "all four looked cards went to the bottom in the chosen order"
    );

    // No character among the looked four: no character choice is offered at
    // all, and the whole look goes to the bottom.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("guest", p1, "be-our-guest")
        .card_in_deck("chill", p1, "sudden-chill")
        .card_in_deck("again", p1, "do-it-again")
        .card_in_deck("cannons", p1, "fire-the-cannons")
        .card_in_deck("dingle", p1, "dinglehopper")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::ordering(&["dingle", "chill", "again", "cannons"])])
        .play_card("guest")
        .expect_zone_count(Zone::Hand, p1, 0);
    assert_eq!(public_reveals(&scenario), 0, "nothing was revealed");
    let deck = deck_of(&scenario, p1);
    assert_eq!(
        &deck[..4],
        &[
            scenario.card("dingle"),
            scenario.card("chill"),
            scenario.card("again"),
            scenario.card("cannons"),
        ],
        "the whole look went to the bottom in the chosen order"
    );
}

/// DEVELOP YOUR BRAIN splits the looked pair: one card into the hand, the
/// other under the deck, and the cards below the look stay where they were.
#[test]
fn develop_your_brain_puts_one_in_hand_and_the_other_on_the_bottom() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("brain", p1, "develop-your-brain")
        .card_in_deck("keeper", p1, "abu-mischievous-monkey")
        .card_in_deck("handone", p1, "olaf-friendly-snowman")
        .card_in_deck("bottomone", p1, "sudden-chill")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::cards(&["handone"])])
        .play_card("brain")
        .expect_in_zone("handone", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 1);
    assert_eq!(public_reveals(&scenario), 0, "the look stays private (CR 1.9)");

    let deck = deck_of(&scenario, p1);
    assert_eq!(deck.len(), 42, "both looked cards stay in the deck's owner's zones");
    assert_eq!(deck[0], scenario.card("bottomone"), "the other card went to the bottom");
    assert_eq!(
        *deck.last().expect("deck top"),
        scenario.card("keeper"),
        "the cards below the look stayed put"
    );

    // The printed split is mandatory ("Put one into your hand", no "may"):
    // an empty answer is rejected at the choice seam instead of burying both
    // looked cards. Regression for the former UpTo(1) encoding.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("brain", p1, "develop-your-brain")
        .card_in_deck("handone", p1, "olaf-friendly-snowman")
        .card_in_deck("bottomone", p1, "sudden-chill")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1);
    scenario.begin_behavior();
    let brain = scenario.card("brain");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: brain,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the play is legal");
    scenario.script([ChoiceScript::cards(&[])]);
    let error = scenario.pump().expect_err("an empty answer cannot satisfy the mandatory split");
    assert!(error.contains("card answer rejected"), "{error}");
    let deck = deck_of(&scenario, p1);
    assert_eq!(
        &deck[deck.len() - 2..],
        &[scenario.card("handone"), scenario.card("bottomone")],
        "the looked cards stay on top until the split is answered"
    );
}

/// REFLECTION returns the looked three to the top of the deck in the chosen
/// order (the last submitted card becomes the deck's top card), nothing is
/// revealed, and the cards below the look stay where they were.
#[test]
fn reflection_returns_the_looked_cards_to_the_top_in_the_chosen_order() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("mirror-song", p1, "reflection")
        .card_in_deck("keeper", p1, "abu-mischievous-monkey")
        .card_in_deck("first", p1, "sudden-chill")
        .card_in_deck("second", p1, "do-it-again")
        .card_in_deck("third", p1, "fire-the-cannons")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::ordering(&["third", "first", "second"])])
        .play_card("mirror-song");

    assert_eq!(public_reveals(&scenario), 0, "the look stays private (CR 1.9)");
    let deck = deck_of(&scenario, p1);
    assert_eq!(deck.len(), 44, "the same three cards returned to the deck");
    assert_eq!(
        &deck[deck.len() - 3..],
        &[scenario.card("third"), scenario.card("first"), scenario.card("second")],
        "the submitted order is preserved bottom to top"
    );
    assert_eq!(
        *deck.last().expect("deck top"),
        scenario.card("second"),
        "the last submitted card is the new top of the deck"
    );
    assert_eq!(deck[deck.len() - 4], scenario.card("keeper"), "the cards below stayed put");
}

/// URSULA'S CAULDRON peers at the top 2 for the price of exerting itself:
/// the chosen card goes on top, the other to the bottom, and the unlimited
/// ability can be used again once the cauldron readies on a later turn.
#[test]
fn ursulas_cauldron_peers_one_card_to_the_top_and_one_to_the_bottom() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cauldron", p1, "ursulas-cauldron")
        .card_in_deck("next-one", p1, "do-it-again")
        .card_in_deck("next-two", p1, "fire-the-cannons")
        .card_in_deck("top-one", p1, "olaf-friendly-snowman")
        .card_in_deck("bottom-one", p1, "sudden-chill")
        .begin_behavior()
        .script([ChoiceScript::cards(&["top-one"])])
        .activate_ability("cauldron", "peer_into_the_depths")
        .expect_object_state("cauldron", false, false, 0)
        .expect_in_play("cauldron", p1);

    assert_eq!(public_reveals(&scenario), 0, "the look stays private (CR 1.9)");
    let deck = deck_of(&scenario, p1);
    assert_eq!(deck[0], scenario.card("bottom-one"), "the other card went to the bottom");
    assert_eq!(
        *deck.last().expect("deck top"),
        scenario.card("top-one"),
        "the chosen card is the new top of the deck"
    );
    assert_eq!(deck[deck.len() - 3], scenario.card("next-one"), "the cards below stayed put");
    assert_eq!(deck[deck.len() - 2], scenario.card("next-two"), "the cards below stayed put");

    // After a round of turns the cauldron readied (the start-of-turn draw
    // took the old top card) and peers again.
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_object_state("cauldron", true, false, 0).expect_in_zone(
        "top-one",
        Zone::Hand,
        p1,
    );
    scenario
        .script([ChoiceScript::cards(&["next-one"])])
        .activate_ability("cauldron", "peer_into_the_depths");
    scenario.expect_object_state("cauldron", false, false, 0);
    let deck = deck_of(&scenario, p1);
    assert_eq!(deck[0], scenario.card("next-two"), "the other card went to the bottom again");
    assert_eq!(deck[1], scenario.card("bottom-one"), "the first burial stays at the bottom");
    assert_eq!(*deck.last().expect("deck top"), scenario.card("next-one"));
}

/// DREAMS MADE REAL fires only on the controller's songs: accepted, the
/// looked pair splits one onto the top and one to the bottom after the
/// song's own draw; declined, the deck is untouched; a character play
/// triggers nothing.
#[test]
fn dr_facilier_dreams_made_real_splits_a_looked_pair_when_a_song_is_played() {
    let p1 = PlayerId::new(1);

    // Accepted: the song's two draws resolve first, then the trigger looks
    // at the new top 2.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("facilier", p1, "dr-facilier-remarkable-gentleman")
        .card_in_deck("keeper", p1, "abu-mischievous-monkey")
        .card_in_deck("top-choice", p1, "olaf-friendly-snowman")
        .card_in_deck("bottom-choice", p1, "sudden-chill")
        .card_in_deck("drawn-one", p1, "do-it-again")
        .card_in_deck("drawn-two", p1, "fire-the-cannons")
        .card_in_hand("song", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("facilier"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["top-choice"]),
        ])
        .play_card("song")
        .expect_in_zone("drawn-one", Zone::Hand, p1)
        .expect_in_zone("drawn-two", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 2)
        .expect_in_play("facilier", p1);

    assert_eq!(public_reveals(&scenario), 0, "the look stays private (CR 1.9)");
    let deck = deck_of(&scenario, p1);
    assert_eq!(deck.len(), 43, "no card was lost or duplicated");
    assert_eq!(deck[0], scenario.card("bottom-choice"), "the other card went to the bottom");
    assert_eq!(*deck.last().expect("deck top"), scenario.card("top-choice"));
    assert_eq!(deck[deck.len() - 2], scenario.card("keeper"), "the cards below stayed put");

    // Declined: the song still resolved, but the deck was never touched.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("facilier", p1, "dr-facilier-remarkable-gentleman")
        .card_in_deck("keeper", p1, "abu-mischievous-monkey")
        .card_in_deck("top-choice", p1, "olaf-friendly-snowman")
        .card_in_deck("bottom-choice", p1, "sudden-chill")
        .card_in_deck("drawn-one", p1, "do-it-again")
        .card_in_deck("drawn-two", p1, "fire-the-cannons")
        .card_in_hand("song", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("facilier"), ChoiceScript::decline()])
        .play_card("song")
        .expect_zone_count(Zone::Hand, p1, 2);
    assert_eq!(public_reveals(&scenario), 0, "declining never looks");
    let deck = deck_of(&scenario, p1);
    assert_eq!(deck.len(), 43);
    assert_eq!(
        &deck[deck.len() - 3..],
        &[scenario.card("keeper"), scenario.card("top-choice"), scenario.card("bottom-choice")],
        "the top of the deck is untouched"
    );

    // A character play never triggers DREAMS MADE REAL.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("facilier", p1, "dr-facilier-remarkable-gentleman")
        .card_in_deck("keeper", p1, "abu-mischievous-monkey")
        .card_in_deck("top-choice", p1, "olaf-friendly-snowman")
        .card_in_deck("bottom-choice", p1, "sudden-chill")
        .card_in_hand("lilo", p1, "lilo-making-a-wish")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior();
    let deck_before = deck_of(&scenario, p1);
    scenario.play_card("lilo");
    assert_eq!(deck_of(&scenario, p1), deck_before, "a non-song play triggers nothing");
    assert_eq!(public_reveals(&scenario), 0, "no look happened");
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

/// PEER INTO THE DEPTHS (ursulas-cauldron): an exerted cauldron cannot peer
/// (CR 4.4.2.1); on a one-card deck the chosen top card and the "other" card
/// collapse onto the same instance and the deck is left as it was; on an
/// empty deck the mandatory choice resolves with no effect (CR 6.1.5.2).
#[test]
fn ursulas_cauldron_rejects_exerted_activation_and_collapses_on_a_short_deck() {
    let p1 = PlayerId::new(1);

    // Exerted: the activation is rejected and changes nothing.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cauldron", p1, "ursulas-cauldron")
        .arrange_object("cauldron", ObjectArrangement::new().exerted().dry())
        .begin_behavior();
    let cauldron = scenario.object("cauldron");
    scenario.expect_command_rejected(TurnCommand::ActivateAbility {
        object: cauldron,
        ability: AbilityId::new("peer_into_the_depths").expect("valid ability id"),
    });

    // One-card deck: the choice offers the single looked card, and putting
    // it on the top leaves the deck as it was — there is no "other" card.
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_play("cauldron", p1, "ursulas-cauldron").card_in_deck(
        "only",
        p1,
        "do-it-again",
    );
    let only = scenario.card("only");
    strip_deck_except(&mut scenario, p1, &[only]);
    scenario
        .begin_behavior()
        .script([ChoiceScript::cards(&["only"])])
        .activate_ability("cauldron", "peer_into_the_depths")
        .expect_object_state("cauldron", false, false, 0)
        .expect_in_play("cauldron", p1);
    let deck = deck_of(&scenario, p1);
    assert_eq!(deck, vec![only], "the single card is its own top and bottom");

    // Empty deck: the mandatory choice has no candidates — no choice is
    // offered, nothing moves, and the exert cost is still paid.
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_play("cauldron", p1, "ursulas-cauldron");
    strip_deck_except(&mut scenario, p1, &[]);
    scenario
        .begin_behavior()
        .activate_ability("cauldron", "peer_into_the_depths")
        .expect_object_state("cauldron", false, false, 0);
    assert!(scenario.machine().pending_choice().is_none(), "no impossible choice is offered");
    assert!(deck_of(&scenario, p1).is_empty(), "the empty deck stayed empty");
}
