//! Set 2 Resist behavior: challenge-damage reduction, grant durations, and
//! Shift survival (CR 8.8.1–8.8.3, CR 8.10).

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{arrange_in_play, deal_to_hand, inkwell, machine, player_ids};
use lorcana_core::expression::cost::{
    CostExpr, PlayOption, PlayOptionKind, ShiftTargetRequirement,
};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::{Duration, PlayerRef, ValueExpr};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
use lorcana_core::turn::TurnCommand;

#[test]
fn challenge_damage_is_reduced_by_the_defenders_resist() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (defender_top, defender) = arrange_in_play(&mut machine, p2, &f.resist_bulwark);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // CR 8.8.1, CR 1.9.4.2: 3 dealt minus Resist +2 places 1 damage, and
    // the banishment check saw that reduced total (CR 1.8.1.4).
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 1);
    assert!(
        machine.state().object_for_instance(defender_top).is_some(),
        "1 damage stays below willpower 4"
    );
    // The defender's own strength is unreduced by its Resist.
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
}

#[test]
fn challenge_damage_reduced_to_zero_means_no_damage() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.weakling);
    let (defender_top, defender) = arrange_in_play(&mut machine, p2, &f.resist_bulwark);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // CR 8.8.2: 2 dealt minus Resist +2 is no damage at all — no counters,
    // and the game-state check has nothing to banish on.
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 0);
    assert!(machine.state().object_for_instance(defender_top).is_some());
}

#[test]
fn intrinsic_and_granted_resist_stack_in_a_challenge() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.resist_bulwark);
    machine.state_mut().exert_object(defender).expect("exert defender");
    machine
        .state_mut()
        .grant_keyword(defender, Keyword::Resist(1), None, Duration::ThisTurn, p2, None)
        .expect("grant resist");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // CR 8.1.2: the intrinsic +2 and the granted +1 both apply, so all 3
    // dealt damage is reduced to nothing.
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 0);
}

#[test]
fn a_this_turn_grant_expires_at_the_turn_boundary() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, bulwark) = arrange_in_play(&mut machine, p1, &f.resist_bulwark);
    machine
        .state_mut()
        .grant_keyword(bulwark, Keyword::Resist(1), None, Duration::ThisTurn, p1, None)
        .expect("grant resist this turn");
    assert_eq!(machine.state().resist_total(bulwark).expect("resist"), 3);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert_eq!(
        machine.state().resist_total(bulwark).expect("resist"),
        2,
        "the ThisTurn grant ended with the turn (CR 3.4.1.2)"
    );

    // Behaviorally: on the next turn only the intrinsic +2 reduces, so the
    // challenger's 3 damage leaves 1 rather than nothing.
    let (_, challenger) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(bulwark).expect("exert bulwark");
    machine.submit(TurnCommand::Challenge { challenger, defender: bulwark }).expect("challenge");
    assert_eq!(machine.state().objects.get(&bulwark).expect("object").damage, 1);
}

#[test]
fn an_until_start_of_next_turn_grant_outlives_the_interim_turn() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, bulwark) = arrange_in_play(&mut machine, p1, &f.resist_bulwark);
    machine
        .state_mut()
        .grant_keyword(
            bulwark,
            Keyword::Resist(1),
            None,
            Duration::UntilStartOfNextTurn(PlayerRef::You),
            p1,
            None,
        )
        .expect("grant resist until start of next turn");
    assert_eq!(machine.state().resist_total(bulwark).expect("resist"), 3);

    // During the interim turn (the opponent's), the grant still reduces.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    let (_, challenger) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(bulwark).expect("exert bulwark");
    machine
        .submit(TurnCommand::Challenge { challenger, defender: bulwark })
        .expect("challenge during the interim turn");
    assert_eq!(
        machine.state().objects.get(&bulwark).expect("object").damage,
        0,
        "the grant reduces through the interim turn"
    );

    // The grant ends inside the Start-of-Turn Phase of the granter's next
    // turn (CR 3.2.1.3): after that turn begins, only +2 remains.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end interim turn");
    assert_eq!(machine.state().resist_total(bulwark).expect("resist"), 2);
}

/// Two same-name Bulwarks: one carrying Resist, one carrying a same-name
/// Shift, so a Shift play can put either card on top of the other.
fn bulwark_pair() -> (CardDefinition, CardDefinition) {
    let shift = || Keyword::Shift {
        cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(1))),
        target_requirement: ShiftTargetRequirement::SameName,
    };
    let shift_option = || PlayOption {
        kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
        cost: CostExpr::Ink(ValueExpr::Fixed(1)),
    };
    let resistant = CardDefinition {
        id: "bulwark-resistant-shift".parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: "Bulwark".to_string(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("inks"),
        cost: 2,
        inkable: true,
        kind: CardKind::Character {
            version: "Resistant".to_string(),
            strength: 2,
            willpower: 4,
            lore: 1,
        },
        classifications: vec![],
        text: String::new(),
        keywords: vec![Keyword::Resist(1), shift()],
        abilities: vec![],
        effects: vec![],
        play_options: vec![shift_option()],
        deck_copy_limit: None,
    };
    let mut plain = resistant.clone();
    plain.id = "bulwark-plain-shift".parse::<CardDefinitionId>().expect("valid id");
    plain.kind =
        CardKind::Character { version: "Plain".to_string(), strength: 2, willpower: 4, lore: 1 };
    plain.keywords = vec![shift()];
    (resistant, plain)
}

#[test]
fn resist_survives_a_shift_that_puts_its_card_on_top() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (resistant, plain) = bulwark_pair();
    machine.state_mut().add_definition(resistant.clone());
    machine.state_mut().add_definition(plain.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);

    let (_, target) = arrange_in_play(&mut machine, p1, &plain);
    let shift_card = deal_to_hand(&mut machine, p1, &resistant.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: shift_card,
            option: Some(1),
            shift_target: Some(target),
            enter_exerted: false,
        })
        .expect("shift the resistant bulwark on top");

    let stack = machine.state().object_for_instance(shift_card).expect("stack object");
    assert_eq!(
        machine.state().resist_total(stack).expect("resist"),
        1,
        "the top card's Resist still reduces damage (CR 8.10, CR 8.8.1)"
    );
}

#[test]
fn a_shift_onto_a_resist_character_removes_its_reduction() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (resistant, plain) = bulwark_pair();
    machine.state_mut().add_definition(resistant.clone());
    machine.state_mut().add_definition(plain.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);

    let (_, target) = arrange_in_play(&mut machine, p1, &resistant);
    assert_eq!(machine.state().resist_total(target).expect("resist"), 1);
    let shift_card = deal_to_hand(&mut machine, p1, &plain.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: shift_card,
            option: Some(1),
            shift_target: Some(target),
            enter_exerted: false,
        })
        .expect("shift the plain bulwark on top");

    let stack = machine.state().object_for_instance(shift_card).expect("stack object");
    assert_eq!(
        machine.state().resist_total(stack).expect("resist"),
        0,
        "the covered card's Resist is no longer effective"
    );
}
