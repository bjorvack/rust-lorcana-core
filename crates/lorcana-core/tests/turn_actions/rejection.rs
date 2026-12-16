//! Rejected and unsupported actions: atomic rollback and stable diagnostics.

use crate::support::character;
use crate::support::{arrange_in_play, deal_to_hand, inkwell, machine, player_ids, rejection};
use lorcana_core::expression::ability::AbilityId;
use lorcana_core::expression::ability::{AbilityExpr, ActivatedAbility};
use lorcana_core::expression::cost::{CostExpr, CounterId, CounterSelection};
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{PlayerRef, Quantity, UsagePolicy, ValueExpr, Zone};
use lorcana_core::state::Visibility;
use lorcana_core::turn::{RejectionKind, TurnCommand};

// ----------------------------------------------------------------------
// Task 4.2: rollback
// ----------------------------------------------------------------------

#[test]
fn rejected_actions_leave_state_events_and_triggers_unchanged() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    // A pending trigger in the opponent's bag must survive rejections.
    let trigger = lorcana_core::state::BagEntry::new(
        machine.state_mut().next_effect_id().expect("id"),
        lorcana_core::state::QueuedPayload::Effect(Box::new(EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        })),
        lorcana_core::state::EffectContext::for_controller(p2),
    );
    machine.state_mut().zones.add_to_bag(trigger, p2).expect("queue trigger");
    let before = machine.state().clone();

    // Illegal quest: the character is exerted.
    machine.state_mut().exert_object(challenger).expect("exert");
    let exerted_before = machine.state().clone();
    let quest_rejected = rejection(machine.submit(TurnCommand::Quest { object: challenger }));
    assert!(matches!(quest_rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
    assert_eq!(*machine.state(), exerted_before, "the illegal quest rolled back");
    machine.state_mut().ready_object(challenger).expect("ready again");

    // Illegal challenge: the defender is ready.
    let challenge_rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(matches!(challenge_rejected.kind, RejectionKind::IllegalTarget { .. }));

    // Unpayable ability.
    let (_, greedy) = arrange_in_play(&mut machine, p1, &f.greedy);
    let ability_rejected = rejection(machine.submit(TurnCommand::ActivateAbility {
        object: greedy,
        ability: AbilityId::new("drain").expect("ability id"),
    }));
    assert!(matches!(ability_rejected.kind, RejectionKind::UnpayableCost { .. }));

    // A rejected action is never a silent no-op, and nothing above
    // changed state, events, payment resources, or pending triggers.
    let after = machine.state();
    assert_eq!(after.events.log.len(), before.events.log.len(), "no events committed");
    assert_eq!(after.payments.history.len(), before.payments.history.len(), "no payments applied");
    assert_eq!(
        after.zones.bag(p2).expect("bag").len(),
        before.zones.bag(p2).expect("bag").len(),
        "pending triggers unchanged"
    );
    assert_eq!(after.resources.lore, before.resources.lore, "lore unchanged");
}

// ----------------------------------------------------------------------
// Task 4.3: unsupported actions
// ----------------------------------------------------------------------

#[test]
fn moving_a_character_to_a_location_is_rejected_with_a_stable_diagnostic() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, character_object) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, location_object) = arrange_in_play(&mut machine, p1, &f.location);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::MoveCharacterToLocation {
        character: character_object,
        location: location_object,
    }));
    match rejection.kind {
        RejectionKind::Unsupported { action } => {
            assert_eq!(action, lorcana_core::turn::UnsupportedAction::CharacterMovement);
            assert_eq!(
                action.diagnostic(),
                "moving a character to a location is not implemented",
                "the diagnostic is stable"
            );
        }
        other => panic!("expected an unsupported rejection, got {other:?}"),
    }
    assert_eq!(*machine.state(), before, "nothing moved");
}

#[test]
fn playing_a_location_is_rejected_as_unsupported() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let card = deal_to_hand(&mut machine, p1, &f.location.id, 1).remove(0);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    match rejection.kind {
        RejectionKind::Unsupported { action } => {
            assert_eq!(action.diagnostic(), "playing a location is not implemented");
        }
        other => panic!("expected an unsupported rejection, got {other:?}"),
    }
    assert_eq!(*machine.state(), before, "the location never entered play");
}

#[test]
fn unpayable_plans_reject_with_stable_cost_diagnostics() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();

    // Playing without enough ready ink names the unpayable obligation
    // (CR 4.1.4, CR 4.3.2.4).
    let card = deal_to_hand(&mut machine, p1, &f.filler.id, 1).remove(0);
    let rejected = rejection(machine.submit(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::UnpayableCost {
            reason: "not enough ready ink cards and ink drop counters to pay the ink obligation"
        }
    ));
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&card),
        "the unpayable card stayed in hand"
    );

    // A cost paid from ink drop counters names the missing resource
    // (CR 1.13.1.2).
    let counter_drain = character(
        "counter-drain",
        "Counter Drain",
        "Costly",
        1,
        [2, 2, 1],
        vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("drain_counters").expect("ability id"),
            name: None,
            text: None,
            cost: CostExpr::RemoveCounters(CounterSelection {
                counter: CounterId::new("ink_drop").expect("valid counter id"),
                quantity: Quantity::Exactly(1),
            }),
            usage_policy: UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        }))],
    );
    machine.state_mut().add_definition(counter_drain.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &counter_drain);
    let rejected = rejection(machine.submit(TurnCommand::ActivateAbility {
        object,
        ability: AbilityId::new("drain_counters").expect("ability id"),
    }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::UnpayableCost { reason: "not enough ready ink to pay the cost" }
    ));
}

#[test]
fn card_actions_name_cards_that_are_not_in_the_hand() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();

    // An instance that was never placed is not in hand (CR 4.2.1, CR 4.3.1.2).
    let unplaced = machine.state_mut().create_instance(f.filler.id.clone(), p1).expect("create");
    let rejected = rejection(machine.submit(TurnCommand::Ink { card: unplaced }));
    assert!(matches!(rejected.kind, RejectionKind::CardNotInHand { card } if card == unplaced));
    let rejected = rejection(machine.submit(TurnCommand::PlayCard {
        card: unplaced,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    assert!(matches!(rejected.kind, RejectionKind::CardNotInHand { .. }));

    // A Shift play without its target character fails loudly (CR 8.10).
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    let rejected = rejection(machine.submit(TurnCommand::PlayCard {
        card: grown,
        option: Some(1),
        shift_target: None,
        enter_exerted: false,
    }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::IllegalTarget { reason: "a Shift play requires a target character" }
    ));
}

#[test]
fn turn_machine_guards_reject_mistimed_commands() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    // Only the active player may act (CR 4.1.2).
    let rejected = rejection(machine.submit(TurnCommand::EndTurn { player: p2 }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::NotActivePlayer { player } if player == p2
    ));

    // An object that left play is no longer a legal quest target.
    machine
        .state_mut()
        .move_object(challenger, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish challenger");
    let challenger_card = machine
        .state()
        .objects
        .get(&challenger)
        .and_then(lorcana_core::state::Object::top_instance);
    assert!(challenger_card.is_none(), "the challenger left play");
    let challenger_object = challenger;
    let rejected = rejection(machine.submit(TurnCommand::Quest { object: challenger_object }));
    assert!(matches!(rejected.kind, RejectionKind::InvalidObject { .. }));

    let _ = machine; // the machine stays unused beyond the guards above
}

#[test]
fn a_pending_bag_decision_blocks_new_commands() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.challenger_trigger);
    machine.state_mut().exert_object(defender).expect("exert defender");
    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    assert!(machine.pending_choice().is_some(), "the declaration trigger waits");

    // A pending resolution decision blocks new commands until it is
    // answered (CR 3.3.2.2). The bag's declaration trigger is what the
    // machine is waiting on here.
    let rejected = rejection(machine.submit(TurnCommand::Quest { object: challenger }));
    assert!(
        matches!(rejected.kind, RejectionKind::BagNotEmpty | RejectionKind::TurnStructurePending),
        "the pending decision blocks new commands, got {:?}",
        rejected.kind
    );
}
