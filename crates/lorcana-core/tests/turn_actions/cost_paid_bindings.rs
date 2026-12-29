//! Cost-paid bindings: a `DiscardBound` cost part records the cards it paid
//! under its binding name, and the paying ability's effect reads them with
//! `PaidWith` — The Queen – Disguised Peddler's "gain lore equal to the
//! discarded character's {L}".

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{
    arrange_in_play, character, clear_hand, deal_to_hand, inkwell, item, machine, player_ids,
};
use lorcana_core::expression::ability::{AbilityExpr, AbilityId, ActivatedAbility};
use lorcana_core::expression::cost::CostExpr;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, Characteristic, Chooser, Distinctness, KindFilter,
    PlayerRef, Quantity, ReferenceExpr, SelectionVisibility, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::state::events::EventCause;
use lorcana_core::state::Visibility;
use lorcana_core::turn::{TurnCommand, TurnError};

/// "Gain lore equal to the discarded character's {L}": an activation whose
/// cost exerts the source and discards one card of `kind` from the hand,
/// binding the paid card as `discarded`.
fn queen_shaped(kind: KindFilter) -> CardDefinition {
    let mut def = character("test-queen", "The Queen", "Disguised Peddler", 3, [2, 3, 0], vec![]);
    def.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
        id: AbilityId::new("a_perfect_disguise").expect("ability id"),
        name: Some("A PERFECT DISGUISE".to_owned()),
        text: Some("{E} — Gain lore equal to the discarded character's {L}.".to_owned()),
        cost: CostExpr::All(vec![
            CostExpr::ExertSource,
            CostExpr::DiscardBound {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Hand,
                        owner: PlayerRef::You,
                        card_type: kind,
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
                }),
                bind: BindingId::new("discarded").expect("binding"),
            },
        ]),
        usage_policy: UsagePolicy::Unlimited,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Stat {
                characteristic: Characteristic::Lore,
                of: Box::new(ReferenceExpr::PaidWith(
                    BindingId::new("discarded").expect("binding"),
                )),
            }),
            bind: None,
        },
    }))];
    def
}

#[test]
fn activation_discards_the_chosen_character_and_gains_its_printed_lore() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // A lore-2 character is the only candidate the cost can discard.
    let quester = character("test-quester-rich", "Rich Quester", "Test", 1, [2, 3, 2], vec![]);
    let queen = queen_shaped(KindFilter::Character);
    machine.state_mut().add_definition(queen.clone());
    machine.state_mut().add_definition(quester.clone());
    clear_hand(&mut machine, p1);
    let (_, object) = arrange_in_play(&mut machine, p1, &queen);
    let paid = deal_to_hand(&mut machine, p1, &quester.id, 1).remove(0);

    machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("a_perfect_disguise").expect("ability id"),
        })
        .expect("activate");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        2,
        "the gained lore equals the discarded character's printed lore"
    );
    assert!(
        machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard").contains(&paid),
        "the cost-paid character moved to the discard"
    );
    assert!(
        !machine.state().objects.get(&object).expect("object").ready,
        "the exert part of the cost was paid"
    );
}

#[test]
fn a_zero_lore_character_gains_zero() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    let flat = character("test-quester-flat", "Flat Quester", "Test", 1, [2, 3, 0], vec![]);
    let queen = queen_shaped(KindFilter::Character);
    machine.state_mut().add_definition(queen.clone());
    machine.state_mut().add_definition(flat.clone());
    clear_hand(&mut machine, p1);
    let (_, object) = arrange_in_play(&mut machine, p1, &queen);
    let paid = deal_to_hand(&mut machine, p1, &flat.id, 1).remove(0);

    machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("a_perfect_disguise").expect("ability id"),
        })
        .expect("activate");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        0,
        "a 0-lore character gains 0, not an absence"
    );
    assert!(
        machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard").contains(&paid),
        "the cost was still paid in full"
    );
}

#[test]
fn a_paid_card_without_the_read_stat_fails_loudly() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // The cost can discard any card; the paid trinket has no printed lore,
    // so the amount read fails instead of silently paying 0.
    let trinket = item("trinket-discardable", "Discardable Trinket", 1);
    let queen = queen_shaped(KindFilter::Any);
    machine.state_mut().add_definition(queen.clone());
    machine.state_mut().add_definition(trinket.clone());
    clear_hand(&mut machine, p1);
    let (_, object) = arrange_in_play(&mut machine, p1, &queen);
    let paid = deal_to_hand(&mut machine, p1, &trinket.id, 1).remove(0);

    let error = machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("a_perfect_disguise").expect("ability id"),
        })
        .expect_err("a non-character payment cannot answer a lore read");
    assert!(
        matches!(error, TurnError::Resolution(_)),
        "the unanswerable characteristic read fails loudly: {error:?}"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the failed read gained nothing");
    assert!(
        machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard").contains(&paid),
        "the discard payment itself applied before the loud failure"
    );
}

#[test]
fn a_missing_payment_binding_fails_loudly() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    // A mis-authored ability reads a payment the cost never declared; the
    // evaluation fails loudly instead of resolving to some default.
    let mut def = character("test-queen-unpaid", "Unpaid Queen", "Test", 3, [2, 3, 0], vec![]);
    def.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
        id: AbilityId::new("a_perfect_disguise").expect("ability id"),
        name: Some("A PERFECT DISGUISE".to_owned()),
        text: None,
        cost: CostExpr::Ink(ValueExpr::Fixed(1)),
        usage_policy: UsagePolicy::Unlimited,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Stat {
                characteristic: Characteristic::Lore,
                of: Box::new(ReferenceExpr::PaidWith(
                    BindingId::new("discarded").expect("binding"),
                )),
            }),
            bind: None,
        },
    }))];
    machine.state_mut().add_definition(def.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let (_, object) = arrange_in_play(&mut machine, p1, &def);

    let error = machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("a_perfect_disguise").expect("ability id"),
        })
        .expect_err("no cost bound the referenced payment");
    assert!(
        matches!(error, TurnError::Resolution(_)),
        "the unknown payment reference fails loudly: {error:?}"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "nothing was gained");
}

#[test]
fn a_planned_discard_bound_records_its_paid_card() {
    use lorcana_core::expression::values::PaymentPurpose;
    use lorcana_core::state::planner::{plan_payment, DeterministicChoices, PaymentContext};
    use lorcana_core::state::GameState;

    // The plan-level seam: the planner records the cards a DiscardBound
    // paid under its binding, before any commit or effect runs.
    let (p1, _p2) = player_ids();
    let mut state = GameState::new(7, &[lorcana_core::state::Player::new(p1)]).expect("state");
    let quester = character("test-quester-plan", "Plan Quester", "Test", 1, [2, 3, 2], vec![]);
    state.add_definition(quester.clone());
    let paid = state.create_instance(quester.id.clone(), p1).expect("create");
    state.place_card(paid, Zone::Hand, p1, Visibility::FaceDown, None).expect("deal");

    let cost = CostExpr::DiscardBound {
        selection: Box::new(CardSelection {
            query: CardQuery {
                keyword: None,
                zone: Zone::Hand,
                owner: PlayerRef::You,
                card_type: KindFilter::Character,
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
        }),
        bind: BindingId::new("discarded").expect("binding"),
    };
    let ctx =
        PaymentContext::for_effect(PaymentPurpose::ActivateAbility, p1, None, EventCause::Command);
    let plan = plan_payment(&state, &cost, &ctx, &mut DeterministicChoices).expect("plan");
    let binding = plan
        .payment_bindings
        .get(&BindingId::new("discarded").expect("binding"))
        .expect("the planned payment records the card it will discard");
    assert_eq!(binding.cards, vec![paid]);
    // A hand card has no effective characteristics: its record is the
    // printed definition (CR 6.7.7 for a card that was never in play).
    assert_eq!(
        binding.last_known.get(&(paid, Characteristic::Lore)),
        Some(&2),
        "the record carries the printed lore of the hand card"
    );
}
