//! The quest action: exerting for lore and atomic rejection of illegal quests.

use crate::support::{
    arrange_in_play, character, machine, pending_bag_entry, player_ids, rejection,
};
use lorcana_core::expression::values::EventKind;
use lorcana_core::turn::{RejectionKind, TurnCommand};

// ----------------------------------------------------------------------
// Task 3.1: quest
// ----------------------------------------------------------------------

#[test]
fn quest_exerts_gains_lore_then_resolves_triggers() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, object) = arrange_in_play(&mut machine, p1, &f.singer);

    machine.submit(TurnCommand::Quest { object }).expect("quest");
    // The quest trigger waits in the bag (CR 4.5.2); resolve it.
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");

    let quest_object = machine.state().objects.get(&object).expect("object");
    assert!(!quest_object.ready, "the questing character exerted");
    // Two lore events: the quest's gain first, then the trigger's gain.
    let lore_events: Vec<usize> = machine
        .state()
        .events
        .log
        .iter()
        .enumerate()
        .filter(|(_, event)| event.kind == EventKind::LoreGained)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(lore_events.len(), 2, "quest lore and trigger lore both recorded");
    assert!(
        lore_events[0] < lore_events[1],
        "lore is gained before quest triggers resolve (CR 4.5.2)"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 3, "2 quest lore plus 1 trigger lore");
    // The quest action resolved its own bag: nothing pends (CR 4.5.2).
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
}

#[test]
fn an_illegal_quest_is_rejected_atomically() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, object) = arrange_in_play(&mut machine, p1, &f.singer);
    machine.state_mut().exert_object(object).expect("exert");
    let before = machine.state().clone();

    let quest_rejected = rejection(machine.submit(TurnCommand::Quest { object }));
    assert!(matches!(quest_rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
    assert_eq!(*machine.state(), before, "no exertion, lore, or events changed");

    // A drying character cannot quest either (CR 1.7.5).
    machine.state_mut().ready_object(object).expect("ready");
    machine.state_mut().objects.get_mut(&object).expect("object").drying = true;
    let before = machine.state().clone();
    let drying_quest_rejected = rejection(machine.submit(TurnCommand::Quest { object }));
    assert!(matches!(drying_quest_rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
    assert_eq!(*machine.state(), before);
}

#[test]
fn only_characters_quest_and_zero_lore_gains_nothing() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();

    // A location is not a character and cannot quest (CR 4.5.1.1).
    let (_, location) = arrange_in_play(&mut machine, p1, &f.location);
    let rejected = rejection(machine.submit(TurnCommand::Quest { object: location }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::IllegalTarget { reason: "only characters can quest" }
    ));

    // A zero-Lore character quests, exerts, and gains nothing (CR 4.5.1.4).
    let zero_lore = character("zero-lore", "Zero", "Loreless", 1, [2, 2, 0], vec![]);
    machine.state_mut().add_definition(zero_lore.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &zero_lore);
    machine.submit(TurnCommand::Quest { object }).expect("quest");
    assert!(!machine.state().objects.get(&object).expect("object").ready);
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0);
    assert!(
        !machine.state().events.log.iter().any(|event| event.kind == EventKind::LoreGained),
        "a zero-Lore quest records no lore event"
    );
}
