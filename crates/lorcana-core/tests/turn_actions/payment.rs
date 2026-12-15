//! Payment reductions: runtime-created and continuous cost modifiers.

use crate::support::{
    arrange_in_play, broom_discount_source, character, character_reduction_action, deal_to_hand,
    inkwell, machine, player_ids, self_discount_character,
};
use lorcana_core::expression::values::Zone;
use lorcana_core::resolution::OptionalAnswer;
use lorcana_core::schema::Classification;
use lorcana_core::state::Visibility;
use lorcana_core::turn::TurnCommand;

// ----------------------------------------------------------------------
// Runtime-created payment reductions
// ----------------------------------------------------------------------

#[test]
fn a_runtime_payment_reduction_waits_for_a_matching_play_and_is_consumed_without_rewriting_cost() {
    let (p1, _p2) = player_ids();
    let reduction = character_reduction_action("create-character-reduction");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(reduction.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let reduction_card = deal_to_hand(&mut machine, p1, &reduction.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: reduction_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the reduction action");
    assert_eq!(machine.state().payments.modifiers.len(), 1, "the modifier was created");

    let action_card = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("a noncharacter play still works");
    assert_eq!(
        machine.state().payments.modifiers.len(),
        1,
        "the nonmatching play did not consume it"
    );
    machine.submit_optional(OptionalAnswer::Declined).expect("decline tale");

    let character_card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: character_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the matching character plays at a reduced amount");
    assert!(
        machine.state().payments.modifiers.is_empty(),
        "the matching play consumed the modifier"
    );
    assert_eq!(f.bully.cost, 2, "the fixture's printed cost is unchanged input data");
    let payment = machine.state().payments.history.last().expect("payment record");
    assert_eq!(
        payment.consumed_modifiers.len(),
        1,
        "payment provenance names the consumed modifier"
    );
}

// ----------------------------------------------------------------------
// Continuous and self-referential payment reductions
// ----------------------------------------------------------------------

#[test]
fn a_continuous_payment_reduction_applies_to_matching_cards_and_ends_with_its_source() {
    let (p1, _p2) = player_ids();
    let source = broom_discount_source("broom-discount-source");
    let mut broom = character("test-broom", "Broom", "Test", 3, [2, 3, 1], vec![]);
    broom.classifications = vec![Classification::from_unchecked("Broom".to_owned())];
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    machine.state_mut().add_definition(broom.clone());
    let (_, source_object) = arrange_in_play(&mut machine, p1, &source);
    let broom_card = deal_to_hand(&mut machine, p1, &broom.id, 1).remove(0);
    let other_card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);

    assert_eq!(machine.state().quoted_cost(p1, broom_card, &broom).expect("broom quote"), 2);
    assert_eq!(
        machine.state().quoted_cost(p1, other_card, &f.bully).expect("other quote"),
        2,
        "non-Broom cards do not receive the reduction"
    );
    machine
        .state_mut()
        .move_object(source_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves");
    assert_eq!(machine.state().quoted_cost(p1, broom_card, &broom).expect("broom quote"), 3);
}

#[test]
fn a_self_referential_payment_reduction_applies_only_to_its_own_card_while_condition_holds() {
    let (p1, _p2) = player_ids();
    let lefou = self_discount_character("lefou-like");
    let gaston = character("gaston-test", "Gaston", "Test", 3, [3, 3, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(lefou.clone());
    machine.state_mut().add_definition(gaston.clone());
    let lefou_card = deal_to_hand(&mut machine, p1, &lefou.id, 1).remove(0);
    let other_card = deal_to_hand(&mut machine, p1, &f.weakling.id, 1).remove(0);

    assert_eq!(machine.state().quoted_cost(p1, lefou_card, &lefou).expect("initial quote"), 2);
    let (_, gaston_object) = arrange_in_play(&mut machine, p1, &gaston);
    assert_eq!(machine.state().quoted_cost(p1, lefou_card, &lefou).expect("conditional quote"), 1);
    assert_eq!(
        machine.state().quoted_cost(p1, other_card, &f.weakling).expect("other quote"),
        1,
        "another card cannot use the self-referential reduction"
    );
    machine
        .state_mut()
        .move_object(gaston_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("gaston leaves");
    assert_eq!(machine.state().quoted_cost(p1, lefou_card, &lefou).expect("final quote"), 2);
}
