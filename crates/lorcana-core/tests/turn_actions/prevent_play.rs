//! Continuous play prevention: "opponents can't play actions" (CR 1.2.2's
//! supersession example, Tiana – Celebrating Princess's shape). The denial
//! is a play limiter checked at declaration — the prevented kind cannot be
//! played, other kinds can, and the prevention ends with its source.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{
    action, arrange_in_play, character, clear_hand, deal_to_hand, inkwell, item, machine,
    player_ids, rejection,
};
use lorcana_core::expression::ability::{AbilityExpr, StaticAbility, StaticModifier};
use lorcana_core::expression::effects::{EffectExpr, EffectPlayCost, EffectPlayRestrictions};
use lorcana_core::expression::values::{
    BindingId, CardQuery, ConditionExpr, Duration, KindFilter, PlayerRef, Predicate, StateFilter,
    Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::state::CardInstanceId;
use lorcana_core::turn::{RejectionKind, TurnCommand, TurnError, TurnMachine};

/// An unconditioned "opponents can't play actions" static carrier.
fn action_locker(id: &str, players: PlayerRef, kind: KindFilter) -> CardDefinition {
    tiana_shaped(id, players, kind, None)
}

/// Tiana – Celebrating Princess's shape: the prevention applies only while
/// the source is exerted and its controller has no cards in hand.
fn tiana_shaped(
    id: &str,
    players: PlayerRef,
    kind: KindFilter,
    condition: Option<ConditionExpr>,
) -> CardDefinition {
    let mut def = character(id, "Tiana", "Celebrating Princess", 4, [1, 4, 2], vec![]);
    def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
        id: None,
        name: Some("WHAT YOU GIVE IS WHAT YOU GET".to_owned()),
        text: None,
        condition,
        duration: Duration::IndefiniteWhileSourceInPlay,
        modifier: StaticModifier::PreventPlay { players, kind },
    }))];
    def
}

/// "While this character is exerted and you have no cards in your hand."
fn exerted_with_empty_hand() -> ConditionExpr {
    ConditionExpr::All(vec![
        ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted)),
        ConditionExpr::Not(Box::new(ConditionExpr::Predicate(Predicate::CardExists(Box::new(
            CardQuery {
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
        ))))),
    ])
}

fn play_card(machine: &mut TurnMachine, card: CardInstanceId) {
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
}

#[test]
fn a_prevented_kind_cannot_be_played_while_the_source_is_in_play() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let locker = action_locker("tiana-lock", PlayerRef::Opponent, KindFilter::Action);
    machine.state_mut().add_definition(locker.clone());
    arrange_in_play(&mut machine, p1, &locker);
    inkwell(&mut machine, p2, &f.filler.id, 2);
    let trick = action("trick-locked", "Locked Trick", 1, false, vec![]);
    machine.state_mut().add_definition(trick.clone());
    let trick_card = deal_to_hand(&mut machine, p2, &trick.id, 1).remove(0);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card: trick_card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    assert!(
        matches!(rejection.kind, RejectionKind::PlayPrevented),
        "the prevented kind is refused as a play limiter: {rejection:?}"
    );

    // The rejection is the established prevent UX: nothing was paid or
    // moved — the action is still in the opponent's hand.
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p2).expect("hand").contains(&trick_card),
        "a prevented play left the hand untouched"
    );
}

#[test]
fn other_kinds_and_the_controllers_own_kind_still_play() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let locker = action_locker("tiana-lock", PlayerRef::Opponent, KindFilter::Action);
    machine.state_mut().add_definition(locker.clone());
    arrange_in_play(&mut machine, p1, &locker);
    inkwell(&mut machine, p2, &f.filler.id, 2);

    // The opponent's non-action kinds are untouched.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    let cadet = character("cadet-unlocked", "Unlocked Cadet", "Test", 1, [2, 2, 1], vec![]);
    machine.state_mut().add_definition(cadet.clone());
    let cadet_card = deal_to_hand(&mut machine, p2, &cadet.id, 1).remove(0);
    play_card(&mut machine, cadet_card);

    let trinket = item("trinket-unlocked", "Unlocked Trinket", 1);
    machine.state_mut().add_definition(trinket.clone());
    let trinket_card = deal_to_hand(&mut machine, p2, &trinket.id, 1).remove(0);
    play_card(&mut machine, trinket_card);

    // The controller's own actions are untouched: only the scoped players
    // are prevented.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let own_trick = action("own-trick", "Own Trick", 1, false, vec![]);
    machine.state_mut().add_definition(own_trick.clone());
    let own_trick_card = deal_to_hand(&mut machine, p1, &own_trick.id, 1).remove(0);
    play_card(&mut machine, own_trick_card);
}

#[test]
fn the_condition_gates_the_prevention() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let tiana = tiana_shaped(
        "tiana-conditional",
        PlayerRef::Opponent,
        KindFilter::Action,
        Some(exerted_with_empty_hand()),
    );
    machine.state_mut().add_definition(tiana.clone());
    let (_, tiana_object) = arrange_in_play(&mut machine, p1, &tiana);
    let trick = action("trick-gated", "Gated Trick", 1, false, vec![]);
    machine.state_mut().add_definition(trick.clone());
    inkwell(&mut machine, p2, &f.filler.id, 2);

    // Tiana is ready: the condition does not hold, actions play.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    let free_card = deal_to_hand(&mut machine, p2, &trick.id, 1).remove(0);
    play_card(&mut machine, free_card);

    // Exert Tiana and empty the controller's hand: the prevention applies.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");
    clear_hand(&mut machine, p1);
    machine.submit(TurnCommand::Quest { object: tiana_object }).expect("quest exerts Tiana");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 3");
    inkwell(&mut machine, p2, &f.filler.id, 1);
    let locked_card = deal_to_hand(&mut machine, p2, &trick.id, 1).remove(0);
    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card: locked_card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    assert!(
        matches!(rejection.kind, RejectionKind::PlayPrevented),
        "the exerted source with an empty hand prevents opponent plays: {rejection:?}"
    );

    // A hand card ends the "you have no cards in your hand" part.
    let refill = character("refill-blank", "Refill", "Blank", 1, [1, 1, 1], vec![]);
    machine.state_mut().add_definition(refill.clone());
    let _ = deal_to_hand(&mut machine, p1, &refill.id, 1);
    let released_card = deal_to_hand(&mut machine, p2, &trick.id, 1).remove(0);
    play_card(&mut machine, released_card);
}

#[test]
fn the_prevention_expires_with_its_source() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let locker = action_locker("tiana-lock", PlayerRef::Opponent, KindFilter::Action);
    machine.state_mut().add_definition(locker.clone());
    let (locker_card, _) = arrange_in_play(&mut machine, p1, &locker);
    inkwell(&mut machine, p2, &f.filler.id, 2);
    let trick = action("trick-released", "Released Trick", 1, false, vec![]);
    machine.state_mut().add_definition(trick.clone());

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    // Remove the source: the continuous prevention has no existence left.
    let locker_object = machine.state().object_for_instance(locker_card).expect("object");
    machine
        .state_mut()
        .apply_command(&lorcana_core::state::events::Command::MoveObject {
            object_id: locker_object,
            destination: Zone::Discard,
            destination_owner: p1,
            visibility: lorcana_core::state::Visibility::FaceUp,
        })
        .expect("banish the locker");
    let trick_card = deal_to_hand(&mut machine, p2, &trick.id, 1).remove(0);
    play_card(&mut machine, trick_card);
}

#[test]
fn effect_initiated_plays_honor_the_prevention() {
    use lorcana_core::expression::ability::{AbilityId, ActivatedAbility};
    use lorcana_core::expression::cost::CostExpr;
    use lorcana_core::expression::values::UsagePolicy;
    use lorcana_core::expression::values::{
        CardSelection, Chooser, Distinctness, Quantity, ReferenceExpr, SelectionVisibility,
    };
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // The controller's own actions are prevented, so an effect cannot
    // launder an action play either.
    let locker = action_locker("tiana-lock-own", PlayerRef::You, KindFilter::Action);
    machine.state_mut().add_definition(locker.clone());
    arrange_in_play(&mut machine, p1, &locker);
    let trick = action("trick-effect", "Effect Trick", 1, false, vec![]);
    machine.state_mut().add_definition(trick.clone());
    let trick_card = deal_to_hand(&mut machine, p1, &trick.id, 1).remove(0);

    // An item with an activated free-play clause: the play it initiates is
    // still a play, so the prevention denies it (CR 1.5.5.3 with CR 1.2.2).
    let mut enabler = item("effect-enabler", "Effect Enabler", 1);
    enabler.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
        id: AbilityId::new("free_play").expect("ability id"),
        name: None,
        text: None,
        cost: CostExpr::None,
        usage_policy: UsagePolicy::Unlimited,
        effect: EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Hand,
                        owner: PlayerRef::You,
                        card_type: KindFilter::Action,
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
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosen").expect("binding"),
            },
            EffectExpr::PlayCards {
                cards: ReferenceExpr::Binding(BindingId::new("chosen").expect("binding")),
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions: EffectPlayRestrictions::default(),
                enter_exerted: false,
            },
        ]),
    }))];
    machine.state_mut().add_definition(enabler.clone());
    let (_, enabler_object) = arrange_in_play(&mut machine, p1, &enabler);

    // The selection asks first; the chosen card's play then hits the
    // prevention.
    machine
        .submit(TurnCommand::ActivateAbility {
            object: enabler_object,
            ability: AbilityId::new("free_play").expect("ability id"),
        })
        .expect("the activation starts and asks for the card to play");
    let error = machine
        .submit_cards(&[trick_card])
        .expect_err("the effect play of a prevented action must fail");
    assert!(
        matches!(error, TurnError::Resolution(_)),
        "the effect play hits the prevention: {error:?}"
    );
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&trick_card),
        "the prevented action never entered play"
    );
}
