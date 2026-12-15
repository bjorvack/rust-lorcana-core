//! Rejected and unsupported actions: atomic rollback and stable diagnostics.

use crate::support::{arrange_in_play, deal_to_hand, inkwell, machine, player_ids, rejection};
use lorcana_core::expression::ability::AbilityId;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{PlayerRef, ValueExpr};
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
