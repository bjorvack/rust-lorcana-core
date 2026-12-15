//! Cross-card rule interactions: pairs of mechanics whose combination the
//! single-card suites do not exercise.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::values::{Characteristic, EventKind, PaymentPurpose};
use lorcana_core::resolution::ChoiceRequest;
use lorcana_core::state::{GameEndReason, ObjectInstanceId, PlayerId, Visibility, Zone};
use lorcana_core::turn::{RejectionKind, TurnCommand};
use support::{BehaviorScenario, ChoiceScript, ObjectArrangement};

/// Index of the first behavior event of `kind` sourced by `source`.
fn first_event_index(
    scenario: &BehaviorScenario,
    kind: EventKind,
    source: ObjectInstanceId,
) -> usize {
    scenario
        .behavior_events()
        .iter()
        .position(|event| event.kind == kind && event.source == Some(source))
        .unwrap_or_else(|| panic!("expected a {kind:?} event sourced by {source:?}"))
}

/// Moves every card of `player`'s deck into their discard, leaving the deck
/// empty for short-deck arrangements.
fn empty_deck(scenario: &mut BehaviorScenario, player: PlayerId) {
    let deck: Vec<_> =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, player).expect("deck").to_vec();
    for card in deck {
        scenario
            .machine_mut()
            .state_mut()
            .move_card(card, Zone::Discard, player, Visibility::FaceUp, None)
            .expect("clear deck");
    }
}

/// Ward only stops opponents from CHOOSING a card (CR 8.15.1); effects that
/// pick their targets without choosing — Grab Your Sword's damage and Be
/// Prepared's banish, both `AllMatching` — still hit a warded Aladdin, while a
/// chosen selection never offers him (CR 8.15.2).
#[test]
fn warded_characters_take_mass_damage_and_are_mass_banished() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Grab Your Sword deals 2 to each opposing character: the warded
    // Aladdin (Willpower 2) is banished like his unwarded neighbour.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("aladdin", p2, "aladdin-prince-ali")
        .card_in_play("neighbour", p2, "olaf-friendly-snowman")
        .card_in_hand("sword", p1, "grab-your-sword")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("sword");

    scenario.expect_in_zone("aladdin", Zone::Discard, p2).expect_object_state(
        "neighbour",
        true,
        false,
        2,
    );

    // Be Prepared banishes all characters; Ward is not a protection from
    // unchosen effects (CR 8.15.2).
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("aladdin", p2, "aladdin-prince-ali")
        .card_in_play("neighbour", p2, "olaf-friendly-snowman")
        .card_in_play("attacker", p1, "olaf-friendly-snowman")
        .card_in_hand("song", p1, "be-prepared")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .play_card("song");

    scenario
        .expect_in_zone("aladdin", Zone::Discard, p2)
        .expect_in_zone("neighbour", Zone::Discard, p2)
        .expect_in_zone("attacker", Zone::Discard, p1);

    // Contrast: a CHOSEN selection by Aladdin's opponent never offers him
    // (CR 8.15.1); the play still resolves onto the unwarded neighbour.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("aladdin", p2, "aladdin-prince-ali")
        .card_in_play("neighbour", p2, "olaf-friendly-snowman")
        .card_in_hand("sword-up", p1, "hes-got-a-sword")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior();

    let sword_up = scenario.card("sword-up");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: sword_up,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("scenario card play should be legal");
    let pending = scenario.machine().pending_choice().expect("chosen selection pending");
    let ChoiceRequest::Cards { candidates, .. } = pending.request else {
        panic!("expected a card choice, got {:?}", pending.request);
    };
    assert!(
        !candidates.contains(&scenario.card("aladdin")),
        "the warded character must not be offered to the opponent: {candidates:?}"
    );
    assert!(candidates.contains(&scenario.card("neighbour")));
    scenario.script([ChoiceScript::cards(&["neighbour"])]).pump().expect("resolution");

    scenario.expect_characteristic("neighbour", Characteristic::Strength, 3).expect_characteristic(
        "aladdin",
        Characteristic::Strength,
        2,
    );
}

/// Ward limits an opponent's effect choices only (CR 8.15.1); challenges are
/// turn actions, so a plain character challenges a warded Aladdin normally
/// and both deal their challenge damage.
#[test]
fn a_warded_character_is_still_a_legal_challenge_target() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("challenger", p1, "olaf-friendly-snowman")
        .card_in_play("aladdin", p2, "aladdin-prince-ali")
        .arrange_object("aladdin", ObjectArrangement::new().exerted().dry())
        .active_player(p1)
        .begin_behavior()
        .challenge("challenger", "aladdin");

    // Strength 1 into Willpower 2 and Strength 2 back: both survive.
    scenario
        .expect_object_state("aladdin", false, false, 1)
        .expect_object_state("challenger", false, false, 2)
        .expect_in_play("aladdin", p2);
}

/// Two same-player triggers on one event resolve in the order the active
/// player picks (CR 7.7.4.2-7.7.4.3): Coconut Basket and Jasmine's CARETAKER
/// both queue on playing Jasmine. The scripted answers align with one
/// entry's choice chain (bag pick -> optional -> single-character select)
/// before the other entry is offered, so a passing run proves the chosen
/// order was respected; both orders must be legal.
#[test]
fn the_active_player_orders_two_same_player_triggers_from_the_bag() {
    let p1 = PlayerId::new(1);

    // Wounded characters: "a" at 2 damage, "b" at 1 damage. Basket first:
    // the basket heals "b" (1 -> 0), then CARETAKER heals the rest.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("basket", p1, "coconut-basket")
        .card_in_play("a", p1, "olaf-friendly-snowman")
        .arrange_object("a", ObjectArrangement::new().damage(2))
        .card_in_play("b", p1, "abu-mischievous-monkey")
        .arrange_object("b", ObjectArrangement::new().damage(1))
        .card_in_hand("jasmine", p1, "jasmine-queen-of-agrabah")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("basket"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["b"]),
            ChoiceScript::bag_from_source("jasmine"),
            ChoiceScript::accept(),
        ])
        .play_card("jasmine");

    scenario.expect_object_state("a", true, false, 0).expect_object_state("b", true, false, 0);

    // The reverse order is equally legal (CR 7.7.4.2): CARETAKER resolves
    // before the basket.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("basket", p1, "coconut-basket")
        .card_in_play("a", p1, "olaf-friendly-snowman")
        .arrange_object("a", ObjectArrangement::new().damage(2))
        .card_in_play("b", p1, "abu-mischievous-monkey")
        .arrange_object("b", ObjectArrangement::new().damage(1))
        .card_in_hand("jasmine", p1, "jasmine-queen-of-agrabah")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("jasmine"),
            ChoiceScript::accept(),
            ChoiceScript::bag_from_source("basket"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["b"]),
        ])
        .play_card("jasmine");

    scenario.expect_object_state("a", true, false, 0).expect_object_state("b", true, false, 0);
}

/// A ready Reckless character must challenge before the turn ends (CR 8.7.3),
/// and any challenge declaration must pick an able Bodyguard first
/// (CR 8.3.3): Te Kā may not hit the plain exerted defender while an exerted
/// Bodyguard exists.
#[test]
fn a_reckless_auto_challenge_respects_the_bodyguard_limiter() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("teka", p1, "te-ka-the-burning-one")
        .card_in_play("guard", p2, "hercules-true-hero")
        .arrange_object("guard", ObjectArrangement::new().exerted().dry())
        .card_in_play("plain", p2, "olaf-friendly-snowman")
        .arrange_object("plain", ObjectArrangement::new().exerted().dry())
        .active_player(p1)
        .begin_behavior();

    let end = scenario.expect_command_rejected(TurnCommand::EndTurn { player: p1 });
    assert!(
        matches!(end.kind, RejectionKind::RecklessChallengeRequired { .. }),
        "a ready Reckless character with a target blocks the end of turn"
    );

    let plain = scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("teka"),
        defender: scenario.object("plain"),
    });
    assert!(
        matches!(plain.kind, RejectionKind::IllegalTarget { .. }),
        "the Bodyguard must be challenged if able"
    );

    scenario.challenge("teka", "guard");

    // Te Kā's 8 strength banishes Hercules; 3 back stays under Willpower 6.
    scenario
        .expect_in_zone("guard", Zone::Discard, p2)
        .expect_object_state("teka", false, false, 3);

    // The Reckless obligation is met, so the turn may end.
    scenario.end_turn(p1);
}

/// The Bodyguard limiter binds every challenger, Evasive included
/// (CR 8.3.3): Goofy may not challenge the plain exerted defender while an
/// exerted Bodyguard is able to be challenged.
#[test]
fn an_evasive_attacker_is_still_forced_into_the_bodyguard() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("goofy", p1, "goofy-daredevil")
        .card_in_play("guard", p2, "simba-protective-cub")
        .arrange_object("guard", ObjectArrangement::new().exerted().dry())
        .card_in_play("plain", p2, "olaf-friendly-snowman")
        .arrange_object("plain", ObjectArrangement::new().exerted().dry())
        .active_player(p1)
        .begin_behavior();

    let plain = scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("goofy"),
        defender: scenario.object("plain"),
    });
    assert!(
        matches!(plain.kind, RejectionKind::IllegalTarget { .. }),
        "the Bodyguard must be challenged if able, even by an Evasive attacker"
    );

    scenario.challenge("goofy", "guard");

    // Strength 3 banishes the cub; Strength 2 back stays under Willpower 4.
    scenario
        .expect_in_zone("guard", Zone::Discard, p2)
        .expect_object_state("goofy", false, false, 2);
}

/// Support adds the questing character's Strength for the turn
/// (CR 8.13.1) and a `ThisTurn` stat modifier stacks with it additively; both
/// expire together at the turn boundary (CR 3.4.1.2).
#[test]
fn support_and_this_turn_strength_modifiers_stack_then_expire() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tui", p1, "chief-tui-respected-leader")
        .card_in_play("target", p1, "olaf-friendly-snowman")
        .card_in_hand("sword-up", p1, "hes-got-a-sword")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("tui"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["target"]),
        ])
        .quest("tui")
        .script([ChoiceScript::cards(&["target"])])
        .play_card("sword-up");

    // Support (+3) and the sword (+2) sum on top of Olaf's printed 1.
    scenario.expect_characteristic("target", Characteristic::Strength, 6);

    scenario.end_turn(p1);
    scenario.expect_characteristic("target", Characteristic::Strength, 1);
}

/// Challenger +N stacks with other Challenger effects (CR 8.5.1). Set 1's
/// only Challenger grant is Tinker Bell – Peter Pan's Ally (+1 to characters
/// named Peter Pan, while she is in play); no Set 1 Peter Pan carries a
/// printed Challenger, so the stacked pair is grant over the zero baseline,
/// and the bonus disappears when the granting source leaves play.
#[test]
fn a_granted_challenger_stacks_and_expires_with_its_source() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // With the grant: Peter Pan challenges for 3 + 1 and banishes Zeus
    // (Willpower 4).
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tink", p1, "tinker-bell-peter-pans-ally")
        .card_in_play("pan", p1, "peter-pan-never-landing")
        .card_in_play("zeus", p2, "zeus-god-of-lightning")
        .arrange_object("zeus", ObjectArrangement::new().exerted().dry())
        .active_player(p1)
        .begin_behavior()
        .challenge("pan", "zeus");

    scenario.expect_in_zone("zeus", Zone::Discard, p2).expect_in_play("pan", p1);

    // Without the grant the same attack deals only the printed 3: Zeus
    // survives at 3 damage.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("pan", p1, "peter-pan-never-landing")
        .card_in_play("zeus", p2, "zeus-god-of-lightning")
        .arrange_object("zeus", ObjectArrangement::new().exerted().dry())
        .active_player(p1)
        .begin_behavior()
        .challenge("pan", "zeus");

    scenario.expect_object_state("zeus", false, false, 3).expect_in_play("zeus", p2);

    // The grant expires with its source: Tinker Bell trades herself into
    // Hercules (both Willpower 3), and Peter Pan's next challenge is back to
    // the definition-only 3.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tink", p1, "tinker-bell-peter-pans-ally")
        .card_in_play("pan", p1, "peter-pan-never-landing")
        .card_in_play("zeus", p2, "zeus-god-of-lightning")
        .arrange_object("zeus", ObjectArrangement::new().exerted().dry())
        .card_in_play("guard", p2, "hercules-true-hero")
        .arrange_object("guard", ObjectArrangement::new().exerted().dry())
        .active_player(p1)
        .begin_behavior()
        .challenge("tink", "guard");

    scenario.expect_in_zone("tink", Zone::Discard, p1).expect_in_zone("guard", Zone::Discard, p2);
    scenario
        .challenge("pan", "zeus")
        .expect_object_state("zeus", false, false, 3)
        .expect_in_play("zeus", p2);
}

/// A "next action" payment modifier applies to the next action played even
/// when an alternate cost pays for it (CR 4.3.6): Dr. Facilier's Cards' −1 is
/// consumed by Sebastian singing Friends on the Other Side, where nothing ink
/// is paid, and the following action pays in full.
#[test]
fn the_next_action_reduction_is_consumed_by_a_sung_play() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("cards", p1, "dr-faciliers-cards")
        .card_in_play("sebastian", p1, "sebastian-court-composer")
        .card_in_hand("song", p1, "friends-on-the-other-side")
        .card_in_hand("sword-up", p1, "hes-got-a-sword")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .activate_ability("cards", "the_cards_will_tell")
        .play_card_with("song", Some(1), None);

    // The sung play: Sebastian exerted, no ink paid, but the modifier gone.
    // The unplayed sword stays in hand beside the two drawn cards.
    scenario
        .expect_object_state("sebastian", false, false, 0)
        .expect_in_zone("song", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 3);

    let sung = scenario
        .machine()
        .state()
        .payment_history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card("song")))
        .expect("sung play payment record");
    assert_eq!(sung.purpose, PaymentPurpose::AlternateCost, "singing is an alternate cost");
    assert_eq!((sung.declared_ink, sung.quoted_ink), (0, 0), "singing pays no ink");
    assert_eq!(sung.modifier_adjustment, -1, "the modifier is attached to the play");
    assert_eq!(sung.consumed_modifiers.len(), 1, "the reduction is consumed even when free");

    // The next action therefore pays its full printed cost. It still makes
    // its own chosen-character selection.
    scenario.script([ChoiceScript::cards(&["sebastian"])]).play_card("sword-up");
    let later = scenario
        .machine()
        .state()
        .payment_history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card("sword-up")))
        .expect("later action payment record");
    assert_eq!((later.declared_ink, later.quoted_ink), (1, 1), "the reduction is spent");
    assert_eq!(later.consumed_modifiers.len(), 0);
}

/// Deck-out is only checked at game-state checkpoints (CR 1.8.1.2, CR 1.8.5):
/// drawing from an empty (or short) deck mid-effect resolves as far as
/// possible (CR 1.2.3) without ending the game, and the loss is recorded at
/// the end-of-turn check.
#[test]
fn drawing_from_an_empty_deck_resolves_and_loses_at_the_checkpoint() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // An empty deck: both draws no-op, the game keeps going.
    let mut scenario = BehaviorScenario::new();
    empty_deck(&mut scenario, p1);
    scenario
        .card_in_hand("song", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .play_card("song");

    scenario.expect_zone_count(Zone::Hand, p1, 0).expect_zone_count(Zone::Deck, p1, 0);
    assert!(
        scenario.machine().state().result.is_none(),
        "no game result may be recorded mid-resolution"
    );

    // The checkpoint at the end of the turn records the deck-out loss.
    scenario.end_turn(p1);
    let result = scenario.machine().state().result.expect("game ended at the checkpoint");
    assert_eq!(result.winner, p2);
    assert!(matches!(result.reason, GameEndReason::DeckOut));
    // A one-card deck draws its last card and only then loses.
    let mut scenario = BehaviorScenario::new();
    empty_deck(&mut scenario, p1);
    scenario
        .card_in_deck("last", p1, "sudden-chill")
        .card_in_hand("song", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .play_card("song");

    scenario
        .expect_in_zone("last", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_zone_count(Zone::Deck, p1, 0);
    assert!(
        scenario.machine().state().result.is_none(),
        "a partial draw does not end the game either"
    );

    scenario.end_turn(p1);
    let result = scenario.machine().state().result.expect("game ended at the checkpoint");
    assert_eq!(result.winner, p2);
}

/// Each "next item you play this turn" reduction instance applies to the next
/// item played (CR 4.3.6): Maurice questing twice stacks two −2 instances on
/// the same Eye of the Fates play, and both are consumed by it.
#[test]
fn two_quest_reductions_apply_to_the_same_next_item() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("maurice", p1, "maurice-world-famous-inventor")
        .card_in_hand("fates", p1, "eye-of-the-fates")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("maurice")])
        .quest("maurice");

    // A second quest in the same turn queues a second reduction instance.
    scenario
        .arrange_object("maurice", ObjectArrangement::new().ready().dry())
        .script([ChoiceScript::bag_from_source("maurice")])
        .quest("maurice")
        .script([ChoiceScript::bag_from_source("maurice"), ChoiceScript::decline()])
        .play_card("fates");

    scenario.expect_in_play("fates", p1);
    let item = scenario
        .machine()
        .state()
        .payment_history
        .iter()
        .find(|record| record.source_instance == Some(scenario.card("fates")))
        .expect("item play payment record");
    assert_eq!((item.declared_ink, item.quoted_ink), (4, 0), "both reductions apply");
    assert_eq!(item.modifier_adjustment, -4);
    assert_eq!(item.consumed_modifiers.len(), 2, "each instance is consumed once");
}

/// "Whenever one of your characters quests" is scoped to the trigger's
/// controller (CR 1.3.3): Steal from the Rich ignores the opponent's quests
/// and fires on the controller's own.
#[test]
fn a_quest_floating_trigger_ignores_the_opponents_quests() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("quester", p1, "abu-mischievous-monkey")
        .card_in_play("their-quester", p2, "abu-mischievous-monkey")
        .card_in_hand("steal", p1, "steal-from-the-rich")
        .lore(p1, 2)
        .lore(p2, 3)
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("steal")
        .active_player(p2)
        .quest("their-quester");

    // The opponent's quest: no trigger queued, only their quest lore.
    scenario.expect_lore(p1, 2).expect_lore(p2, 5);

    // The controller's own quest fires the floating trigger once; its entry
    // comes from the action's generated effect, not an in-play object.
    scenario.active_player(p1).script([ChoiceScript::FirstBag]).quest("quester");

    scenario.expect_lore(p1, 4).expect_lore(p2, 4);
}

/// A Reckless character may still be exerted to sing (CR 8.7.4), and singing
/// is the alternate cost "exert a character with cost N or greater"
/// (CR 5.4.4.2) — so a ready Te Kā sings, becomes exerted, and no longer
/// blocks the end of turn (CR 8.7.3).
#[test]
fn a_ready_reckless_character_sings_to_unblock_the_end_of_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("teka", p1, "te-ka-the-burning-one")
        .card_in_play("bait", p2, "abu-mischievous-monkey")
        .arrange_object("bait", ObjectArrangement::new().exerted().dry())
        .card_in_hand("song", p1, "friends-on-the-other-side")
        .begin_behavior();

    let end = scenario.expect_command_rejected(TurnCommand::EndTurn { player: p1 });
    assert!(
        matches!(end.kind, RejectionKind::RecklessChallengeRequired { .. }),
        "before singing, the ready Reckless character blocks the end of turn"
    );

    // Te Kā has no Singer keyword, so they sing as their printed cost 6.
    scenario.play_card_with("song", Some(1), None);

    scenario
        .expect_object_state("teka", false, false, 0)
        .expect_zone_count(Zone::Hand, p1, 2)
        .expect_in_zone("song", Zone::Discard, p1);

    // Exerted, Te Kā can no longer challenge, so the turn ends.
    scenario.end_turn(p1);
}

/// Doing as much as possible (CR 1.2.3): a Look at the top 3 with only two
/// deck cards looks at both and puts them back; the CR's own example uses
/// Reflection with a two-card deck.
#[test]
fn a_short_deck_look_resolves_with_what_is_there() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    empty_deck(&mut scenario, p1);
    scenario
        .card_in_deck("under", p1, "abu-mischievous-monkey")
        .card_in_deck("over", p1, "sudden-chill")
        .card_in_hand("mirror-song", p1, "reflection")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .script([ChoiceScript::ordering(&["under", "over"])])
        .play_card("mirror-song");

    let deck: Vec<_> =
        scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec();
    assert_eq!(deck, vec![scenario.card("under"), scenario.card("over")]);
    scenario.expect_zone_count(Zone::Hand, p1, 0).expect_in_zone("mirror-song", Zone::Discard, p1);
}

/// The bag passes in turn order after the active player empties their own
/// entries (CR 7.7.4.2–7.7.4.4): one Be Prepared banishes both players'
/// Bodyguards, and each Musketeer Tabard draws for its controller in the
/// active player's order.
#[test]
fn a_mass_banish_passes_the_bag_between_players_in_turn_order() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Player 1 is active: their Tabard draws first.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tab1", p1, "musketeer-tabard")
        .card_in_play("guard1", p1, "donald-duck-musketeer")
        .card_in_play("tab2", p2, "musketeer-tabard")
        .card_in_play("guard2", p2, "hercules-true-hero")
        .card_in_hand("song", p1, "be-prepared")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("tab1"),
            ChoiceScript::accept(),
            ChoiceScript::bag_from_source("tab2"),
            ChoiceScript::accept(),
        ])
        .play_card("song");

    scenario
        .expect_in_zone("guard1", Zone::Discard, p1)
        .expect_in_zone("guard2", Zone::Discard, p2)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_zone_count(Zone::Hand, p2, 1);
    let first = first_event_index(&scenario, EventKind::CardDrawn, scenario.object("tab1"));
    let second = first_event_index(&scenario, EventKind::CardDrawn, scenario.object("tab2"));
    assert!(first < second, "the active player's bag entries resolve first");

    // Player 2 is active: the order flips with the turn-order pass.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tab1", p1, "musketeer-tabard")
        .card_in_play("guard1", p1, "donald-duck-musketeer")
        .card_in_play("tab2", p2, "musketeer-tabard")
        .card_in_play("guard2", p2, "hercules-true-hero")
        .card_in_hand("song", p2, "be-prepared")
        .cards_in_inkwell(p2, "abu-mischievous-monkey", 7)
        .active_player(p2)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("tab2"),
            ChoiceScript::accept(),
            ChoiceScript::bag_from_source("tab1"),
            ChoiceScript::accept(),
        ])
        .play_card("song");

    scenario.expect_zone_count(Zone::Hand, p1, 1).expect_zone_count(Zone::Hand, p2, 1);
    let first = first_event_index(&scenario, EventKind::CardDrawn, scenario.object("tab2"));
    let second = first_event_index(&scenario, EventKind::CardDrawn, scenario.object("tab1"));
    assert!(first < second, "the active player's bag entries resolve first");
}

/// The end-of-turn Reckless check only blocks while the character CAN
/// challenge (CR 8.7.3): Frying Pan's CLANG! forbids Te Kā from challenging
/// during their controller's next turn, so the ready Reckless Te Kā no longer
/// blocks it.
#[test]
fn challenge_prevention_lets_a_ready_reckless_character_end_the_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Turn 1: Te Kā is ready but the only opposing character is also ready,
    // so there is no legal challenge target and the turn ends.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("pan", p2, "frying-pan")
        .card_in_play("teka", p1, "te-ka-the-burning-one")
        .card_in_play("bait", p2, "abu-mischievous-monkey")
        .begin_behavior()
        .end_turn(p1);

    // Turn 2: the opponent baits Te Kā exerted and shuts them down with
    // CLANG! before their next turn.
    scenario
        .arrange_object("bait", ObjectArrangement::new().exerted().dry())
        .script([ChoiceScript::cards(&["teka"])])
        .activate_ability("pan", "clang");
    scenario.expect_in_zone("pan", Zone::Discard, p2);
    scenario.end_turn(p2);

    // Turn 3 (Te Kā's controller's next turn): the prevention holds...
    let swing = scenario.expect_command_rejected(TurnCommand::Challenge {
        challenger: scenario.object("teka"),
        defender: scenario.object("bait"),
    });
    assert!(
        matches!(swing.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the prevention keeps Te Kā from challenging: {swing:?}"
    );

    // ...and a ready Reckless character that cannot challenge does not block
    // the end of the turn.
    scenario.end_turn(p1);

    // Without the prevention the same board state blocks the end of turn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("teka", p1, "te-ka-the-burning-one")
        .card_in_play("bait", p2, "abu-mischievous-monkey")
        .begin_behavior()
        .end_turn(p1);

    scenario.arrange_object("bait", ObjectArrangement::new().exerted().dry()).end_turn(p2);

    let end = scenario.expect_command_rejected(TurnCommand::EndTurn { player: p1 });
    assert!(
        matches!(end.kind, RejectionKind::RecklessChallengeRequired { .. }),
        "without prevention the ready Reckless character blocks the end of turn"
    );
}
