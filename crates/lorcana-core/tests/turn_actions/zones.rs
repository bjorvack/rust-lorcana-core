//! Zone movement and visibility: owner-relative shuffles and reveal provenance.

use crate::support::{
    action, broom_shuffle_action, deal_to_hand, deck_cards, inkwell, look_to_inkwell_action,
    machine, player_ids, run_broom_scenario,
};
use lorcana_core::expression::effects::{EffectExpr, RevealSource};
use lorcana_core::expression::values::{EventKind, PlayerRef, SelectionVisibility, Zone};
use lorcana_core::state::events::EventCause;
use lorcana_core::state::Visibility;
use lorcana_core::turn::TurnCommand;

// ----------------------------------------------------------------------
// Owner-relative shuffle destinations (CR 1.4.3, CR 7.2)
// ----------------------------------------------------------------------

#[test]
fn a_moved_card_shuffles_into_its_owners_deck_with_deterministic_provenance() {
    let (p1, p2) = player_ids();
    let source = broom_shuffle_action("broom-shuffle");

    let (p1_deck_a, p2_deck_a, before_len) = run_broom_scenario(p1, p2, &source);
    let (p1_deck_b, p2_deck_b, _) = run_broom_scenario(p1, p2, &source);

    assert_eq!(p2_deck_a, p2_deck_b, "the same commands shuffle to the same deck order");
    assert_eq!(p1_deck_a, p1_deck_b, "the controller's deck order is stable too");
    assert_eq!(p2_deck_a.len(), before_len + 1, "the moved card joined the owner's deck");
}

// ----------------------------------------------------------------------
// Reveal provenance and private looks (CR 1.9)
// ----------------------------------------------------------------------

#[test]
fn a_private_look_does_not_make_the_looked_cards_public() {
    let (p1, _p2) = player_ids();
    let source = look_to_inkwell_action("look-to-inkwell");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let top = deck_cards(&machine, p1).pop().expect("deck top");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    // The look bound the card, moved it to the inkwell exerted, and the
    // card was never made public along the way.
    let location = machine
        .state()
        .instances
        .get(&top)
        .and_then(|instance| instance.location)
        .expect("the looked card has a location");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1));
    assert_eq!(
        machine.state().instances.get(&top).expect("instance").visibility,
        Visibility::FaceDown,
        "a private look and a hidden move never publish the card"
    );
    assert!(
        machine.state().resources.exerted_ink.contains(&top),
        "the looked card entered the inkwell exerted"
    );
    let reveals = machine
        .state()
        .events
        .log
        .iter()
        .filter(|event| event.kind == EventKind::CardRevealed)
        .count();
    assert_eq!(reveals, 0, "a private look records no reveal event");
}

#[test]
fn an_explicit_reveal_marks_the_cards_and_records_provenance() {
    let (p1, _p2) = player_ids();
    let source = action(
        "reveal-top",
        "Reveal Top",
        1,
        false,
        vec![EffectExpr::Reveal {
            from: RevealSource::TopOfDeck { count: 1, owner: PlayerRef::You },
            visibility: SelectionVisibility::Public,
            bind: None,
            per_player_bind: None,
        }],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let top = deck_cards(&machine, p1).pop().expect("deck top");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    assert_eq!(
        machine.state().instances.get(&top).expect("instance").visibility,
        Visibility::Revealed,
        "an explicit public reveal publishes the card"
    );
    let reveals: Vec<_> = machine
        .state()
        .events
        .log
        .iter()
        .filter(|event| event.kind == EventKind::CardRevealed)
        .collect();
    assert_eq!(reveals.len(), 1, "exactly one reveal event was recorded");
    assert_eq!(reveals[0].affected_cards, vec![top], "the reveal names the revealed card");
    assert_eq!(reveals[0].cause, EventCause::Ability);
}
