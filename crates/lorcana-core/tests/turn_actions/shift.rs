//! The enter-play pipeline, including shift onto stacked, drying, and dry targets.

use crate::support::{character, deal_to_hand, inkwell, machine, pending_bag_entry, player_ids};
use lorcana_core::expression::cost::{CostExpr, PlayOption, PlayOptionKind};
use lorcana_core::expression::values::{
    CardQuery, CardSelection, Chooser, Distinctness, EventKind, KindFilter, PlayerRef, Quantity,
    SelectionVisibility, Zone,
};
use lorcana_core::state::{CardInstanceId, Visibility};
use lorcana_core::turn::TurnCommand;

// ----------------------------------------------------------------------
// Task 2.5: enter-play pipeline
// ----------------------------------------------------------------------

#[test]
fn a_printed_entry_marker_exerts_a_ready_shift_stack() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let young = deal_to_hand(&mut machine, p1, &f.young_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: young,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    assert!(
        machine.state().objects.get(&stack).expect("stack").ready,
        "the shift target starts ready"
    );

    // The grown hero carries the entry marker on top of its Shift.
    let mut grown_def = f.grown_hero.clone();
    grown_def.abilities.push(crate::support::enters_play_exerted_marker("YAWN!"));
    machine.state_mut().add_definition(grown_def.clone());
    let grown = deal_to_hand(&mut machine, p1, &grown_def.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
        .expect("shift");

    assert!(
        !machine.state().objects.get(&stack).expect("stack").ready,
        "the marker character enters play exerted through the shift"
    );
}

#[test]
fn a_card_that_changes_zones_during_its_own_play_completes_from_the_new_zone() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // A play option paid entirely by discarding one hand card; the
    // announced card is the only card in hand, so the payment discards
    // the announced card itself (CR 4.3.2).
    let trade = {
        let mut definition =
            character("trade-pay-first", "Trade Pay", "First", 1, [1, 3, 1], vec![]);
        definition.inkable = true;
        definition.play_options = vec![PlayOption {
            kind: PlayOptionKind::Normal,
            cost: CostExpr::Discard(Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Hand,
                    owner: PlayerRef::You,
                    card_type: KindFilter::Any,
                    not_card_type: None,
                    classifications: None,
                    name: None,
                    inks: None,
                    cost: None,
                    state: None,
                    stack_position: None,
                    stat: None,
                    group: None,
                    filter_group: None,
                    exclude: None,
                    at_location: None,
                    dynamic_cost: None,
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            })),
        }];
        machine.state_mut().add_definition(definition.clone());
        definition
    };
    let card = deal_to_hand(&mut machine, p1, &trade.id, 1).remove(0);
    // The trade card must be the only hand card, so its own discard cost
    // can only select it.
    let hand: Vec<CardInstanceId> =
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
    for other in hand {
        if other != card {
            machine
                .state_mut()
                .move_card(other, Zone::Deck, p1, Visibility::FaceDown, None)
                .expect("return filler to the deck");
        }
    }

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: Some(1),
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");

    // The play completed from the card's re-derived current zone: the
    // announced card paid its own cost, left the hand, and entered play
    // from the discard.
    let object = machine.state().object_for_instance(card).expect("played object");
    assert!(machine.state().objects.get(&object).expect("object").is_in_play());
    assert_eq!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand"),
        &[],
        "the card paid its own cost"
    );
    let play_event = machine
        .state()
        .events
        .log
        .iter()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards.contains(&card))
        .expect("play event");
    assert_eq!(
        play_event.origin.map(|location| location.zone),
        Some(Zone::Discard),
        "the play was recorded from the card's new zone"
    );
    let record = machine.state().payments.history.last().expect("payment");
    assert_eq!(record.selected_cards, vec![card], "the payment discarded the announced card");
}

#[test]
fn shift_enters_with_the_stack_state_and_triggers_resolve_after() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let young = deal_to_hand(&mut machine, p1, &f.young_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: young,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    machine.state_mut().exert_object(stack).expect("exert");
    machine.state_mut().objects.get_mut(&stack).expect("object").damage = 1;

    // Shift the grown hero over the young one.
    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
        .expect("shift");

    // The shifted card entered with the covered stack's state: exerted and
    // damaged, with no observable intermediate ready state (CR 8.10).
    let object = machine.state().objects.get(&stack).expect("stack");
    assert_eq!(object.top_instance(), Some(grown));
    assert_eq!(object.stack.depth(), 2, "the stack kept both cards");
    assert!(!object.ready, "the shifted card is exerted like the card it covered");
    assert_eq!(object.damage, 1, "the shifted card kept the stack's damage");

    // On-play triggers resolve after the card entered play (CR 4.3.4.1).
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve play trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the play trigger resolved");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"), "the bag drained");
}

#[test]
fn shift_inherits_drying_from_a_drying_target() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let young = deal_to_hand(&mut machine, p1, &f.young_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: young,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    machine.state_mut().objects.get_mut(&stack).expect("object").drying = true;

    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
        .expect("shift");
    assert!(
        machine.state().objects.get(&stack).expect("object").drying,
        "the shifted card is drying like the card it covered (CR 8.10.4)"
    );
}

#[test]
fn shift_enters_dry_on_a_dry_target() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let young = deal_to_hand(&mut machine, p1, &f.young_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: young,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    // The just-played target is drying; make it dry as if a turn passed.
    machine.state_mut().objects.get_mut(&stack).expect("object").drying = false;

    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
        .expect("shift");
    assert!(
        !machine.state().objects.get(&stack).expect("object").drying,
        "the shifted character entered dry on a dry target (CR 8.10.4)"
    );
}
