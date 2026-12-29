//! Activated abilities: payment atomicity, printed replacements, and the action barrier.

use crate::support::{
    arrange_in_play, character, deal_to_hand, gain_lore_trigger, inkwell, machine,
    pending_bag_entry, player_ids, rejection,
};
use lorcana_core::expression::ability::{AbilityExpr, AbilityId, ActivatedAbility};
use lorcana_core::expression::cost::{CostExpr, Placement};
use lorcana_core::expression::effects::{DestinationOwner, EffectExpr};
use lorcana_core::expression::values::{
    CardQuery, CardSelection, Chooser, Distinctness, KindFilter, PaymentPurpose, PlayerRef,
    Quantity, SelectionVisibility, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::state::{CardInstanceId, Visibility};
use lorcana_core::turn::{RejectionKind, TurnCommand};

// ----------------------------------------------------------------------
// Task 2.4: activated abilities
// ----------------------------------------------------------------------

#[test]
fn an_unpayable_ability_is_rejected_without_partial_application() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.greedy);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::ActivateAbility {
        object,
        ability: AbilityId::new("drain").expect("ability id"),
    }));
    assert!(matches!(rejection.kind, RejectionKind::UnpayableCost { .. }));
    assert_eq!(*machine.state(), before, "nothing was applied");
    assert_eq!(machine.state().payments.history.len(), before.payments.history.len());
}

#[test]
fn a_payable_ability_pays_then_resolves() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.pinger);

    machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("ping").expect("ability id"),
        })
        .expect("activate");

    let record = machine.state().payments.history.last().expect("payment");
    assert_eq!(record.purpose, PaymentPurpose::ActivateAbility);
    assert_eq!(record.paid_ink_cards.len(), 1);
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the effect resolved after paying");
}

#[test]
fn f10_printed_replacement_rewrites_an_effect_after_its_card_is_played() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    // Regression: F-10. Playing the definition instantiates its printed
    // replacement, which then rewrites a later proposed effect.
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.replacer.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    assert_eq!(machine.state().durations.replacements.len(), 1);

    let (_, pinger) = arrange_in_play(&mut machine, p1, &f.pinger);
    machine
        .submit(TurnCommand::ActivateAbility {
            object: pinger,
            ability: AbilityId::new("ping").expect("ability id"),
        })
        .expect("activate");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        3,
        "the printed replacement rewrote 1 lore to 3"
    );
    assert!(
        machine.state().durations.replacements.is_empty(),
        "the node-scoped replacement was consumed"
    );
}

#[test]
fn f10_printed_replacement_ends_when_its_source_leaves_play() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    // Regression: F-10. A printed replacement is bound to its source's
    // in-play lifetime and cannot affect events after that lifetime ends.
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.replacer.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    assert_eq!(machine.state().durations.replacements.len(), 1);
    let source = machine.state().object_for_instance(card).expect("replacement source");
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("remove replacement source");
    assert!(machine.state().durations.replacements.is_empty());

    let (_, pinger) = arrange_in_play(&mut machine, p1, &f.pinger);
    machine
        .submit(TurnCommand::ActivateAbility {
            object: pinger,
            ability: AbilityId::new("ping").expect("ability id"),
        })
        .expect("activate");

    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the original effect is unchanged");
}

#[test]
fn an_ability_trigger_waits_for_the_action_barrier() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    // A "deploy" ability whose effect moves a hand card into play; the
    // moved card's own play trigger queues at the ability's post-effect
    // game-state check and resolves through the bag, never interrupting
    // the costed action (CR 4.4.4, CR 4.4.5).
    let deployer = {
        let definition = character(
            "commander-deploying",
            "Commander",
            "Deploying",
            2,
            [2, 4, 1],
            vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
                id: AbilityId::new("deploy").expect("ability id"),
                name: None,
                text: None,
                cost: CostExpr::Ink(ValueExpr::Fixed(1)),
                usage_policy: UsagePolicy::Unlimited,
                effect: EffectExpr::MoveCards {
                    selection: Box::new(CardSelection {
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
                    }),
                    destination: Zone::Play,
                    placement: Placement::Top,
                    destination_owner: DestinationOwner::CardOwner,
                    enter_exerted: false,
                    bind: None,
                },
            }))],
        );
        machine.state_mut().add_definition(definition.clone());
        definition
    };
    let recruit = {
        let definition = character(
            "recruit-arriving",
            "Recruit",
            "Arriving",
            1,
            [1, 2, 1],
            vec![gain_lore_trigger("arrived_lore", TriggerExpr::ThisCardPlayed)],
        );
        machine.state_mut().add_definition(definition.clone());
        definition
    };
    let (_, commander) = arrange_in_play(&mut machine, p1, &deployer);
    let moved = deal_to_hand(&mut machine, p1, &recruit.id, 1).remove(0);
    // The recruit must be the only hand card so the deterministic
    // selection moves it.
    let hand: Vec<CardInstanceId> =
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
    for other in hand {
        if other != moved {
            machine
                .state_mut()
                .move_card(other, Zone::Deck, p1, Visibility::FaceDown, None)
                .expect("return filler to the deck");
        }
    }

    machine
        .submit(TurnCommand::ActivateAbility {
            object: commander,
            ability: AbilityId::new("deploy").expect("id"),
        })
        .expect("activate");
    // The ability's effect selects the card to move; the only candidate is
    // the recruit.
    machine.submit_cards(&[moved]).expect("select the recruit");

    // The costed action completed — ink paid, recruit in play — and the
    // trigger it created waits in the bag at the action barrier.
    let record = machine.state().payments.history.last().expect("payment");
    assert_eq!(record.purpose, PaymentPurpose::ActivateAbility);
    let object = machine.state().object_for_instance(moved).expect("moved into play");
    assert!(machine.state().objects.get(&object).expect("object").is_in_play());
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the trigger has not resolved yet");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the trigger resolved from the bag");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
}

#[test]
fn once_per_turn_abilities_reject_reuse_and_resolve_printed_name_ids() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let once = character(
        "once-pinger",
        "Once Pinger",
        "Turnly",
        1,
        [2, 2, 1],
        vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("ping").expect("ability id"),
            name: Some("Ping".to_string()),
            text: None,
            cost: CostExpr::None,
            usage_policy: UsagePolicy::OncePerTurn,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        }))],
    );
    machine.state_mut().add_definition(once.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &once);

    machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("ping").expect("ability id"),
        })
        .expect("first activation");
    let rejected = rejection(machine.submit(TurnCommand::ActivateAbility {
        object,
        ability: AbilityId::new("ping").expect("ability id"),
    }));
    assert!(matches!(rejected.kind, RejectionKind::AbilityAlreadyUsed));

    // The printed name derives an equivalent ability id (CR 1.6.2); the
    // usage receipt still blocks the reuse this turn.
    machine.state_mut().ready_object(object).expect("ready");
    let rejected = rejection(machine.submit(TurnCommand::ActivateAbility {
        object,
        ability: AbilityId::from_name("Ping").expect("derived ability id"),
    }));
    assert!(matches!(rejected.kind, RejectionKind::AbilityAlreadyUsed));
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "activated exactly once");
}
