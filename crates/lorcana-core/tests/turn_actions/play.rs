//! The play-card process: payment before entry, exerted entry, and resolution in the play zone.

use crate::support::{character, deal_to_hand, inkwell, machine, player_ids, rejection};
use lorcana_core::expression::values::{EventKind, PaymentPurpose, Zone};
use lorcana_core::resolution::OptionalAnswer;
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::{RejectionKind, TurnCommand};

// ----------------------------------------------------------------------
// Task 2.2: the play-card process
// ----------------------------------------------------------------------

#[test]
fn playing_a_character_pays_before_it_enters_play() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");

    // The card is in play under its controller.
    let object = machine.state().object_for_instance(card).expect("played object");
    let played = machine.state().objects.get(&object).expect("object");
    assert!(played.is_in_play());
    assert_eq!(played.controller, p1);
    assert!(played.drying, "a character enters play drying (CR 5.1.1.11)");

    // Cost-produced context is available to later effects: the payment
    // record carries purpose, source, and the exerted ink (CR 4.3.2.4).
    let record = machine.state().payments.history.last().expect("payment");
    assert_eq!(record.source_instance, Some(card));
    assert_eq!(record.quoted_ink, 2);
    assert_eq!(record.paid_ink_cards.len(), 2);
    assert_eq!(record.purpose, PaymentPurpose::PlayCard);

    // The payment committed before the card entered play (CR 4.3.2.4).
    let events: Vec<_> = machine.state().events.log.iter().map(|event| event.kind).collect();
    let payment_index =
        events.iter().position(|kind| *kind == EventKind::PaymentApplied).expect("payment event");
    let played_index =
        events.iter().position(|kind| *kind == EventKind::PlayedCard).expect("play event");
    assert!(payment_index < played_index, "costs are paid before the card enters play");
}

#[test]
fn bodyguard_played_without_exerted_entry_enters_ready() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.bodyguard.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play Bodyguard ready");

    let object = machine.state().object_for_instance(card).expect("played object");
    let played = machine.state().objects.get(&object).expect("object");
    assert!(played.ready, "declining Bodyguard's optional exerted entry enters ready");
    assert!(played.drying, "the ordinary drying rule still applies");
}

/// The Sleepy – Nodding Off shape: a character whose printed static marks
/// it to enter play exerted.
fn yawn_character() -> CardDefinition {
    let mut def = character("test-yawn", "Sleepy Test", "Nodding", 2, [2, 3, 2], vec![]);
    def.abilities = vec![crate::support::enters_play_exerted_marker("YAWN!")];
    def
}

#[test]
fn a_printed_enters_play_exerted_marker_exerts_the_played_character() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let marker_def = yawn_character();
    machine.state_mut().add_definition(marker_def.clone());
    let plain_card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    let card = deal_to_hand(&mut machine, p1, &marker_def.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card: plain_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play plain character");
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play marker character");

    let plain = machine
        .state()
        .objects
        .get(&machine.state().object_for_instance(plain_card).expect("plain object"))
        .expect("plain object");
    assert!(plain.ready, "a character without the marker enters ready");
    let object = machine.state().object_for_instance(card).expect("marker object");
    let played = machine.state().objects.get(&object).expect("marker object");
    assert!(!played.ready, "the printed marker enters the character exerted");
    assert!(played.drying, "the ordinary drying rule still applies");
    // CR 8.3.2's enter-play state, not a separate exert action: the entry
    // records no exert event.
    assert!(
        !machine
            .state()
            .events
            .log
            .iter()
            .any(|event| event.kind == EventKind::ObjectExerted
                && event.affected_cards.contains(&card)),
        "an exerted entry is not an exert action"
    );

    // The ready step readies it like any other exerted character
    // (CR 3.2.1.1): the ready step readies the active player's objects, so
    // the character readies when its controller's next turn starts.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn one");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn two");
    assert!(
        machine.state().objects.get(&object).expect("marker object").ready,
        "the ready step readies the marker character"
    );
}

#[test]
fn exerted_entry_without_bodyguard_is_rejected() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    let before = machine.state().clone();

    let rejected = rejection(machine.submit(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: true,
    }));

    assert!(matches!(
        rejected.kind,
        RejectionKind::ExertedEntryRequiresBodyguard { card: rejected_card }
            if rejected_card == card
    ));
    assert_eq!(*machine.state(), before, "the rejected play committed nothing");
}

#[test]
fn an_unaffordable_play_is_rejected_without_losing_resources() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    assert!(matches!(rejection.kind, RejectionKind::UnpayableCost { .. }));
    assert_eq!(*machine.state(), before, "the failed play preserved all resources");
}

// ----------------------------------------------------------------------
// Task 2.3: actions resolve in the Play zone
// ----------------------------------------------------------------------

#[test]
fn an_action_stays_in_the_play_zone_while_resolving() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let card = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    // The optional clause parks the resolution; the action is still in the
    // Play zone and does not count itself in the discard (CR 5.4.1.2).
    let object = machine.state().object_for_instance(card).expect("action object");
    assert!(machine.state().objects.get(&object).expect("object").is_in_play());
    assert_eq!(
        machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard").len(),
        0,
        "the action is excluded from discard checks during its own resolution"
    );

    // Declining continues the resolution: the discard count reads zero
    // because the action itself is not in the discard yet.
    machine.submit_optional(OptionalAnswer::Declined).expect("decline");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the action did not count itself");

    // After the process completed, the action moved to the discard
    // (CR 4.3.3.2).
    assert_eq!(machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard"), &[card]);
    assert!(machine.state().object_for_instance(card).is_none(), "the play-zone object ended");
}
