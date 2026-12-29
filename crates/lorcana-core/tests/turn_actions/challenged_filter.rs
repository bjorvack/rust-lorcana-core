//! The `ChallengedThisTurn` state filter behind "Banish chosen character
//! who was challenged this turn" (openspec change
//! `2026-12-17-encoding-round-4-engine-gaps`).

use crate::support::{arrange_in_play, deal_to_hand, inkwell, machine, player_ids};
use lorcana_core::expression::effects::{EffectExpr, ObjectRef, ObjectTarget};
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, Chooser, Distinctness, KindFilter, PlayerRef, Quantity,
    SelectionVisibility, StateFilter, Zone,
};
use lorcana_core::resolution::ChoiceRequest;
use lorcana_core::schema::{CardDefinition, CardKind};
use lorcana_core::turn::TurnCommand;

/// An action banishing one chosen character who was challenged this turn.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn last_stand_action() -> CardDefinition {
    CardDefinition {
        id: "last-stand-test".parse::<lorcana_core::schema::CardDefinitionId>().expect("id"),
        name: lorcana_core::schema::CardName { name: "Last Stand".to_string(), also_named: vec![] },
        inks: lorcana_core::schema::InkSet::from_vec(vec![lorcana_core::schema::Ink::Amber])
            .expect("inks"),
        cost: 2,
        inkable: false,
        kind: CardKind::Action { song: false },
        classifications: vec![],
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Character,
                        not_card_type: None,
                        classifications: None,
                        name: None,
                        inks: None,
                        cost: None,
                        state: Some(StateFilter::ChallengedThisTurn),
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                        at_location: None,
                        dynamic_cost: None,
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosen").expect("binding"),
            },
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                    BindingId::new("chosen").expect("binding"),
                ))),
                bind: None,
            },
        ])],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

#[expect(clippy::expect_used, reason = "test driver; failures stay loud by design")]
fn play_action(
    machine: &mut lorcana_core::turn::TurnMachine,
    action_card: &CardDefinition,
    p1: lorcana_core::state::PlayerId,
) {
    let card = deal_to_hand(machine, p1, &action_card.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the action");
}

fn offered_candidates(
    machine: &lorcana_core::turn::TurnMachine,
) -> Option<Vec<lorcana_core::state::CardInstanceId>> {
    match machine.pending_choice() {
        Some(lorcana_core::resolution::PendingChoice {
            request: ChoiceRequest::Cards { candidates, .. },
            ..
        }) => Some(candidates),
        _ => None,
    }
}

#[test]
fn banish_challenged_this_turn_offers_only_the_challenged_defender() {
    let (p1, p2) = player_ids();
    let action_card = last_stand_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(action_card.clone());
    inkwell(&mut machine, p1, &f.filler.id, 4);
    // The challenger dies in the challenge, which is fine: the filter only
    // needs the defender to survive it.
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.pinger);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.supporter);
    let (_, bystander) = arrange_in_play(&mut machine, p2, &f.quester);
    machine.state_mut().exert_object(defender).expect("exert defender");

    // Before any challenge the filter matches nothing, so the action
    // resolves without a choice.
    play_action(&mut machine, &action_card, p1);
    assert!(
        machine.pending_choice().is_none(),
        "no character was challenged this turn, so there is no target"
    );

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // Only the challenged defender is offered, not the other characters.
    play_action(&mut machine, &action_card, p1);
    let candidates = offered_candidates(&machine).expect("the filter offers the defender");
    assert_eq!(candidates.len(), 1, "only the challenged defender is offered");
    let defender_card = machine
        .state()
        .objects
        .get(&defender)
        .and_then(lorcana_core::state::stack::Object::top_instance)
        .expect("defender still in play");
    assert_eq!(candidates[0], defender_card);
    assert!(
        !candidates.contains(
            &machine
                .state()
                .objects
                .get(&bystander)
                .and_then(lorcana_core::state::stack::Object::top_instance)
                .expect("bystander card")
        ),
        "a character not challenged this turn is not offered"
    );
    machine.submit_cards(&[candidates[0]]).expect("banish the defender");
    assert!(!machine.state().objects.contains_key(&defender), "the chosen defender was banished");
}

#[test]
fn the_challenged_this_turn_record_clears_at_the_next_turn() {
    let (p1, p2) = player_ids();
    let action_card = last_stand_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(action_card.clone());
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.pinger);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.supporter);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    assert!(!machine.state().objects.contains_key(&challenger));

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");

    play_action(&mut machine, &action_card, p1);
    assert!(
        machine.pending_choice().is_none(),
        "the turn boundary cleared the challenged-this-turn record"
    );
}
