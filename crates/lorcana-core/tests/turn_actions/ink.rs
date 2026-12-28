//! The ink action: facing cards down, the once-per-turn limit, inkwell entry, and extra ink permission.

use crate::support::{
    action, additional_ink_character, arrange_in_play, deal_to_hand, exerted_inkwell_move_action,
    hand_inkable_character, hand_inkable_characteristic_character, inkwell, machine, player_ids,
    rejection,
};
use lorcana_core::expression::values::Zone;
use lorcana_core::state::Visibility;
use lorcana_core::turn::{RejectionKind, TurnCommand};

// ----------------------------------------------------------------------
// Task 2.1: the ink action
// ----------------------------------------------------------------------

#[test]
fn inking_moves_the_card_facedown_and_is_limited_to_once_per_turn() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let mut dealt = deal_to_hand(&mut machine, p1, &f.quester.id, 2);
    let not_inkable = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    let inkable = dealt.remove(0);
    let second_inkable = dealt.remove(0);

    machine.submit(TurnCommand::Ink { card: inkable }).expect("ink");
    let instance = machine.state().instances.get(&inkable).expect("instance");
    assert_eq!(
        instance.location.map(|location| location.zone),
        Some(Zone::Inkwell),
        "the card moved to the inkwell"
    );
    assert_eq!(instance.visibility, Visibility::FaceDown, "ink enters facedown");

    // A rejected action changes nothing: state, events, and resources.
    let before = machine.state().clone();
    let ink_rejected = rejection(machine.submit(TurnCommand::Ink { card: not_inkable }));
    assert!(matches!(ink_rejected.kind, RejectionKind::NotInkable));
    assert_eq!(*machine.state(), before, "a rejected ink commits nothing");

    let second_ink_rejected = rejection(machine.submit(TurnCommand::Ink { card: second_inkable }));
    assert!(matches!(second_ink_rejected.kind, RejectionKind::AlreadyInkedThisTurn));
    assert_eq!(*machine.state(), before, "the second ink attempt commits nothing");
}

#[test]
fn a_hand_inkable_static_lets_a_non_inkable_card_be_inked() {
    // "All cards in your hand count as having ◉" (CR 4.2.2): the ink
    // action's inkable check consults the continuous hand-inkable grant.
    let (p1, _p2) = player_ids();
    let source = hand_inkable_character("hand-inkable-source");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let not_inkable = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);

    // Without the grant the tale stays rejected.
    let rejected = rejection(machine.submit(TurnCommand::Ink { card: not_inkable }));
    assert!(matches!(rejected.kind, RejectionKind::NotInkable));

    // With the static in play the same card passes the check.
    arrange_in_play(&mut machine, p1, &source);
    machine.submit(TurnCommand::Ink { card: not_inkable }).expect("ink through the grant");
    let instance = machine.state().instances.get(&not_inkable).expect("instance");
    assert_eq!(
        instance.location.map(|location| location.zone),
        Some(Zone::Inkwell),
        "the granted ink lands in the inkwell"
    );
}

#[test]
fn a_hand_inkable_characteristic_static_inks_while_held_and_stops_when_the_source_leaves() {
    // The generic inkable rule characteristic over the YourHand query:
    // "All cards in your hand count as having ◉" (CR 4.2.2) expressed as a
    // static modifier characteristic instead of the dedicated grant. The
    // scope must end exactly when the source leaves play.
    let (p1, _p2) = player_ids();
    let source = hand_inkable_characteristic_character("hand-inkable-characteristic-source");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let mut dealt = deal_to_hand(&mut machine, p1, &f.tale.id, 2);
    let first = dealt.remove(0);
    let second = dealt.remove(0);

    // Without the source in play the tale stays rejected and commits
    // nothing.
    let before = machine.state().clone();
    let rejected = rejection(machine.submit(TurnCommand::Ink { card: first }));
    assert!(matches!(rejected.kind, RejectionKind::NotInkable));
    assert_eq!(*machine.state(), before, "a rejected ink commits nothing");

    // With the static in play the same card passes the check.
    let (_, source_object) = arrange_in_play(&mut machine, p1, &source);
    machine.submit(TurnCommand::Ink { card: first }).expect("ink under the characteristic");

    // The scope ends with the source: after it leaves play the second
    // tale is no longer inkable. NotInkable — not AlreadyInkedThisTurn —
    // proves the once-per-turn limiter is not what rejects it.
    machine
        .state_mut()
        .move_object(source_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves play");
    let after = machine.state().clone();
    let stopped = rejection(machine.submit(TurnCommand::Ink { card: second }));
    assert!(
        matches!(stopped.kind, RejectionKind::NotInkable),
        "the inkable scope must end with its source, got {:?}",
        stopped.kind
    );
    assert_eq!(*machine.state(), after, "a rejected ink commits nothing");
}

#[test]
fn a_hand_inkable_static_stops_inking_when_its_source_leaves_play() {
    // The dedicated whole-hand grant expires with its source exactly like
    // the characteristic shape: after the source leaves play the same
    // mismatched-ink hand card is rejected again.
    let (p1, _p2) = player_ids();
    let source = hand_inkable_character("hand-inkable-leaves");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let mut dealt = deal_to_hand(&mut machine, p1, &f.tale.id, 2);
    let first = dealt.remove(0);
    let second = dealt.remove(0);

    let (_, source_object) = arrange_in_play(&mut machine, p1, &source);
    machine.submit(TurnCommand::Ink { card: first }).expect("ink under the dedicated grant");

    machine
        .state_mut()
        .move_object(source_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves play");
    let after = machine.state().clone();
    let stopped = rejection(machine.submit(TurnCommand::Ink { card: second }));
    assert!(
        matches!(stopped.kind, RejectionKind::NotInkable),
        "the dedicated grant must end with its source, got {:?}",
        stopped.kind
    );
    assert_eq!(*machine.state(), after, "a rejected ink commits nothing");
}

#[test]
fn an_opponent_s_hand_inkable_static_does_not_cover_your_hand() {
    // "All cards in YOUR hand count as having ◉": the grant reads the
    // source's controller, so a source on the opponent's board never
    // covers the active player's own hand.
    let (p1, p2) = player_ids();
    let source = hand_inkable_character("hand-inkable-opponent");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let not_inkable = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);

    arrange_in_play(&mut machine, p2, &source);
    let rejected = rejection(machine.submit(TurnCommand::Ink { card: not_inkable }));
    assert!(
        matches!(rejected.kind, RejectionKind::NotInkable),
        "an opponent-controlled grant must not cover the active player's hand, got {:?}",
        rejected.kind
    );
}

// ----------------------------------------------------------------------
// Ink obligations and the payment planner
// ----------------------------------------------------------------------

#[test]
fn an_ink_obligation_is_paid_from_the_inkwell_while_a_hand_inkable_static_holds() {
    // Ink-cost planning has no hand-inkability read: an ink obligation is
    // paid by exerting ready inkwell cards, which are inkable by
    // construction (docs/costs-and-payments.md). The plan must exert the
    // inkwell ink and never draft a hand card — inkable or not.
    let (p1, _p2) = player_ids();
    let source = hand_inkable_character("hand-inkable-payment");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let ink_card = machine
        .state()
        .ready_ink_cards(p1)
        .expect("ready ink")
        .next()
        .expect("the inkwell holds ready ink");
    arrange_in_play(&mut machine, p1, &source);
    let not_inkable = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    let cheap_card = deal_to_hand(&mut machine, p1, &f.quester.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card: cheap_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the ink obligation is paid from the inkwell");

    let payment = machine.state().payments.history.last().expect("payment record");
    assert_eq!(
        payment.paid_ink_cards,
        vec![ink_card],
        "the plan exerted the inkwell ink, never a hand card"
    );
    assert!(
        machine.state().resources.exerted_ink.contains(&ink_card),
        "the exerted inkwell ink is recorded"
    );
    let instance = machine.state().instances.get(&not_inkable).expect("instance");
    assert_eq!(
        instance.location.map(|location| location.zone),
        Some(Zone::Hand),
        "the non-inkable hand card stayed in hand"
    );
}

#[test]
fn an_ink_obligation_ignores_hand_cards_even_under_a_hand_inkable_static() {
    // Hand cards under an any-ink modifier are not payment candidates:
    // ink obligations are planned from ready inkwell cards only, so with
    // an empty inkwell the play is unpayable however many hand cards
    // "count as inkable".
    let (p1, _p2) = player_ids();
    let source = hand_inkable_character("hand-inkable-unpayable");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    arrange_in_play(&mut machine, p1, &source);
    let not_inkable = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    let cheap_card = deal_to_hand(&mut machine, p1, &f.quester.id, 1).remove(0);

    let before = machine.state().clone();
    let rejected = rejection(machine.submit(TurnCommand::PlayCard {
        card: cheap_card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    match rejected.kind {
        RejectionKind::UnpayableCost { .. } => {}
        other => panic!("expected an unpayable cost, got {other:?}"),
    }
    assert_eq!(*machine.state(), before, "a failed payment commits nothing");
    let instance = machine.state().instances.get(&not_inkable).expect("instance");
    assert_eq!(
        instance.location.map(|location| location.zone),
        Some(Zone::Hand),
        "the non-inkable hand card was never drafted as payment"
    );
}

// ----------------------------------------------------------------------
// Inkwell movement facedown and exerted (CR 7.5.6)
// ----------------------------------------------------------------------

#[test]
fn moving_a_character_into_the_inkwell_enters_it_facedown_and_exerted() {
    let (p1, _p2) = player_ids();
    let source = exerted_inkwell_move_action("exerted-inkwell-move");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.quester);
    let quester_card = machine
        .state()
        .objects
        .get(&object)
        .and_then(lorcana_core::state::Object::top_instance)
        .expect("quester card");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[quester_card]).expect("choose the character");

    let location = machine
        .state()
        .instances
        .get(&quester_card)
        .and_then(|instance| instance.location)
        .expect("the moved card has a location");
    assert_eq!(location.zone, Zone::Inkwell, "the card entered the inkwell");
    assert_eq!(location.owner, p1, "the card entered its owner's inkwell");
    assert_eq!(
        machine.state().instances.get(&quester_card).expect("instance").visibility,
        Visibility::FaceDown,
        "moved ink stays facedown even from its owner"
    );
    assert!(
        machine.state().resources.exerted_ink.contains(&quester_card),
        "the moved ink entered exerted"
    );
    let ready = machine.state().ready_ink_cards(p1).expect("ready ink").count();
    assert_eq!(ready, 1, "only the untouched ink is ready; the moved ink cannot pay");
}

#[test]
fn moved_exerted_ink_cannot_pay_until_legally_readied() {
    let (p1, p2) = player_ids();
    let source = exerted_inkwell_move_action("exerted-inkwell-move-pay");
    let costly = action("expensive-tome", "Expensive Tome", 2, false, vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    machine.state_mut().add_definition(costly.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.quester);
    let quester_card = machine
        .state()
        .objects
        .get(&object)
        .and_then(lorcana_core::state::Object::top_instance)
        .expect("quester card");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let costly_card = deal_to_hand(&mut machine, p1, &costly.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[quester_card]).expect("choose the character");

    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card: costly_card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    match rejection.kind {
        RejectionKind::UnpayableCost { .. } => {}
        other => panic!("expected an unpayable cost, got {other:?}"),
    }

    // The next ready step legally readies the moved ink.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");
    assert!(
        !machine.state().resources.exerted_ink.contains(&quester_card),
        "the ready step readied the moved ink"
    );
    let costly_card = deal_to_hand(&mut machine, p1, &costly.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: costly_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the readied ink can pay");
}

// ----------------------------------------------------------------------
// Additional normal ink permission
// ----------------------------------------------------------------------

#[test]
fn additional_ink_permission_counts_command_inking_without_resetting_for_replay_or_duplicates() {
    let (p1, _p2) = player_ids();
    let belle = additional_ink_character("additional-ink-source");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(belle.clone());
    let (_, first_source) = arrange_in_play(&mut machine, p1, &belle);
    let inked = deal_to_hand(&mut machine, p1, &f.filler.id, 4);

    machine.submit(TurnCommand::Ink { card: inked[0] }).expect("first normal ink");
    machine.submit(TurnCommand::Ink { card: inked[1] }).expect("additional normal ink");
    let third = rejection(machine.submit(TurnCommand::Ink { card: inked[2] }));
    assert!(
        matches!(third.kind, RejectionKind::AlreadyInkedThisTurn),
        "one copy grants exactly one additional ink, got {:?}",
        third.kind
    );

    machine
        .state_mut()
        .move_object(first_source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves play");
    arrange_in_play(&mut machine, p1, &belle);
    let replayed = rejection(machine.submit(TurnCommand::Ink { card: inked[2] }));
    assert!(
        matches!(replayed.kind, RejectionKind::AlreadyInkedThisTurn),
        "replaying the source does not reset ink already used this turn, got {:?}",
        replayed.kind
    );

    arrange_in_play(&mut machine, p1, &belle);
    machine
        .submit(TurnCommand::Ink { card: inked[2] })
        .expect("two active copies add a second additional ink");
    let fourth = rejection(machine.submit(TurnCommand::Ink { card: inked[3] }));
    assert!(
        matches!(fourth.kind, RejectionKind::AlreadyInkedThisTurn),
        "duplicate copies do not grant unbounded ink, got {:?}",
        fourth.kind
    );
}
