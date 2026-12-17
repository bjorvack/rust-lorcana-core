//! Plays initiated by effects: free and normal effect plays, provenance, and typed restrictions.

use crate::support::{
    alternate_cost_character_play_action, arrange_in_play, character, character_reduction_action,
    deal_to_hand, free_character_play_action, inkwell, machine, normal_character_play_action,
    optional_free_play_action, pending_bag_entry, play_kind_watcher, player_ids,
    restricted_free_play_action,
};
use lorcana_core::expression::cost::PlayOptionKind;
use lorcana_core::expression::effects::EffectPlayRestrictions;
use lorcana_core::expression::values::{
    ComparisonOp, EventKind, KindFilter, PaymentPurpose, PlayerRef, PrintedCostFilter, Zone,
};
use lorcana_core::resolution::OptionalAnswer;
use lorcana_core::state::events::EventCause;
use lorcana_core::turn::TurnCommand;

// ----------------------------------------------------------------------
// Effect-initiated plays
// ----------------------------------------------------------------------

#[test]
fn an_effect_can_play_a_selected_character_for_free_without_rewriting_its_cost() {
    let (p1, _p2) = player_ids();
    let source = free_character_play_action("free-character-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    let object = machine.state().object_for_instance(target).expect("character entered play");
    assert!(machine.state().objects.get(&object).expect("object").drying);
    assert_eq!(f.bully.cost, 2, "printed cost remains independent of free payment");
    assert_eq!(
        machine.state().payments.history.len(),
        2,
        "the source play and free nested play each have payment provenance"
    );
    let free_payment = machine.state().payments.history.last().expect("free payment");
    assert_eq!(free_payment.purpose, PaymentPurpose::AlternateCost);
    assert_eq!(free_payment.paid_ink_cards.len(), 0, "free play paid no ink");
    let play_event = machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards == vec![target])
        .expect("play event");
    assert_eq!(play_event.cause, EventCause::Ability, "the play is effect-initiated");
    assert!(
        matches!(play_event.play_option, Some(PlayOptionKind::Free)),
        "the free effect play records the free option"
    );
}

#[test]
fn an_effect_initiated_play_pays_its_normal_cost_with_play_provenance() {
    let (p1, _p2) = player_ids();
    let source = normal_character_play_action("normal-character-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    assert_eq!(
        machine.state().payments.history.len(),
        2,
        "the source play and nested play each have payment provenance"
    );
    let nested = machine.state().payments.history.last().expect("nested payment");
    assert_eq!(
        nested.purpose,
        PaymentPurpose::PlayCard,
        "the nested play pays a normal play cost, not an alternate cost"
    );
    assert_eq!(nested.source_instance, Some(target), "provenance names the played card");
    assert_eq!(nested.declared_ink, 2, "the printed cost is declared unchanged");
    assert_eq!(nested.quoted_ink, 2, "no reduction applies");
    assert_eq!(nested.paid_ink_cards.len(), 2, "the nested play exerted real ink");
    let play_event = machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards == vec![target])
        .expect("play event");
    assert_eq!(play_event.cause, EventCause::Ability, "the play is effect-initiated");
    assert!(
        matches!(play_event.play_option, Some(PlayOptionKind::Normal)),
        "the normal effect play records its named option"
    );
}

#[test]
fn an_unnamed_alternate_cost_effect_play_records_no_named_option() {
    let (p1, _p2) = player_ids();
    let source = alternate_cost_character_play_action("alternate-cost-character-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");
    let object = machine.state().object_for_instance(target).expect("character entered play");
    assert!(machine.state().objects.get(&object).expect("object").is_in_play());

    // A configured alternate cost is not one of the card's named play
    // options, so no named-option filter may match the play.
    let play_event = machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards == vec![target])
        .expect("play event");
    assert_eq!(
        play_event.play_option, None,
        "an unnamed alternate cost records no named play option"
    );
}

#[test]
fn a_runtime_reduction_is_consumed_by_an_effect_initiated_normal_play() {
    let (p1, _p2) = player_ids();
    let reduction = character_reduction_action("create-character-reduction");
    let source = normal_character_play_action("normal-character-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(reduction.clone());
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 4);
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

    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    let nested = machine.state().payments.history.last().expect("nested payment");
    assert_eq!(nested.declared_ink, 2, "the printed cost is declared unchanged");
    assert_eq!(nested.quoted_ink, 1, "the runtime reduction applied to the nested play");
    assert_eq!(nested.consumed_modifiers.len(), 1, "the nested play consumed the runtime modifier");
    assert_eq!(nested.paid_ink_cards.len(), 1, "only the reduced amount was exerted");
    assert!(machine.state().payments.modifiers.is_empty(), "the modifier was consumed");
}

#[test]
fn an_effect_initiated_play_queues_play_triggers() {
    let (p1, _p2) = player_ids();
    let watcher =
        play_kind_watcher("watcher-effect-play", KindFilter::Character, PlayerRef::You, 2);
    let source = free_character_play_action("free-character-play-trigger");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(source.clone());
    arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        0,
        "the trigger waits in the bag instead of resolving inline"
    );
    machine
        .submit_bag_ability(pending_bag_entry(&machine))
        .expect("the effect-initiated play queued the play trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        2,
        "the watcher resolved for the effect-initiated play"
    );
}

#[test]
fn declining_an_optional_effect_play_leaves_no_payment_or_zone_trace() {
    let (p1, _p2) = player_ids();
    let source = optional_free_play_action("optional-free-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_optional(OptionalAnswer::Declined).expect("decline the optional play");

    assert_eq!(
        machine.state().payments.history.len(),
        1,
        "only the source play has payment provenance"
    );
    assert!(
        machine.state().object_for_instance(target).is_none(),
        "the declined candidate never entered play"
    );
    let location = machine
        .state()
        .instances
        .get(&target)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the candidate stayed in hand");
}

#[test]
fn an_unpayable_effect_initiated_normal_play_fails_loudly_without_partial_state() {
    let (p1, _p2) = player_ids();
    let source = normal_character_play_action("normal-character-play-unpayable");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    // The source action's cost leaves one ink short of the nested play's cost.
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    let outcome = machine.submit_cards(&[target]);

    assert!(outcome.is_err(), "an unpayable nested play must fail loudly: {outcome:?}");
    assert_eq!(
        machine.state().payments.history.len(),
        1,
        "the failed nested play left no payment record"
    );
    assert!(
        machine.state().object_for_instance(target).is_none(),
        "the unpayable candidate never entered play"
    );
    let location = machine
        .state()
        .instances
        .get(&target)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the candidate stayed in hand");
}

// ----------------------------------------------------------------------
// Typed effect-play restrictions (Genie / Just in Time shapes)
// ----------------------------------------------------------------------

#[test]
fn genie_shaped_restrictions_play_a_legal_action_for_free() {
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "genie-action-play",
        "Genie Action Play",
        EffectPlayRestrictions {
            kind: Some(KindFilter::Action),
            printed_cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 5 }),
            ..EffectPlayRestrictions::default()
        },
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the action");

    let object = machine.state().object_for_instance(target).expect("action entered play");
    assert!(machine.state().objects.contains_key(&object), "the action resolved in play");
    let nested = machine.state().payments.history.last().expect("nested payment");
    assert_eq!(nested.paid_ink_cards.len(), 0, "the restricted play was free");
    let play_event = machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards == vec![target])
        .expect("play event");
    assert_eq!(play_event.cause, EventCause::Ability, "the play is effect-initiated");
}

#[test]
fn a_candidate_violating_the_kind_restriction_is_refused_without_partial_state() {
    use lorcana_core::resolution::ResolutionError;
    use lorcana_core::turn::TurnError;
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "character-only-play",
        "Character Only Play",
        EffectPlayRestrictions {
            kind: Some(KindFilter::Character),
            ..EffectPlayRestrictions::default()
        },
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let candidate = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    match machine.submit_cards(&[candidate]) {
        Err(TurnError::Resolution(ResolutionError::PlayRestrictionViolation { card, reason })) => {
            assert_eq!(card, candidate, "the refusal names the illegal candidate");
            assert_eq!(reason, "card kind filter");
        }
        other => panic!("expected a play-restriction violation, got {other:?}"),
    }
    let location = machine
        .state()
        .instances
        .get(&candidate)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the refused candidate stayed in hand");
    assert_eq!(
        machine.state().payments.history.len(),
        1,
        "the refused candidate left no payment record"
    );
}

#[test]
fn a_printed_cost_bound_refuses_an_expensive_candidate_even_when_played_free() {
    use lorcana_core::resolution::ResolutionError;
    use lorcana_core::turn::TurnError;
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "cheap-only-play",
        "Cheap Only Play",
        EffectPlayRestrictions {
            printed_cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 3 }),
            ..EffectPlayRestrictions::default()
        },
    );
    let costly = character("colossus-pricey", "Colossus", "Pricey", 6, [4, 7, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    machine.state_mut().add_definition(costly.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let candidate = deal_to_hand(&mut machine, p1, &costly.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    match machine.submit_cards(&[candidate]) {
        Err(TurnError::Resolution(ResolutionError::PlayRestrictionViolation {
            reason, ..
        })) => {
            assert_eq!(reason, "printed-cost bound");
        }
        other => panic!("expected a printed-cost violation, got {other:?}"),
    }
    let location = machine
        .state()
        .instances
        .get(&candidate)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the refused candidate stayed in hand");
    assert!(
        machine.state().object_for_instance(candidate).is_none(),
        "the cost-6 card never entered play, free or otherwise"
    );
}

#[test]
fn a_classification_restriction_refuses_a_candidate_without_it() {
    use lorcana_core::resolution::ResolutionError;
    use lorcana_core::schema::Classification;
    use lorcana_core::turn::TurnError;
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "pirate-only-play",
        "Pirate Only Play",
        EffectPlayRestrictions {
            classifications: Some(vec![Classification::from_unchecked("Pirate".to_owned())]),
            ..EffectPlayRestrictions::default()
        },
    );
    let mut pirate = character("corsair-pirate", "Corsair", "Wave", 3, [2, 4, 1], vec![]);
    pirate.classifications = vec![Classification::from_unchecked("Pirate".to_owned())];
    let (mut accepting, f) = machine();
    accepting.state_mut().add_definition(source.clone());
    accepting.state_mut().add_definition(pirate.clone());
    inkwell(&mut accepting, p1, &f.filler.id, 4);
    let source_card = deal_to_hand(&mut accepting, p1, &source.id, 1).remove(0);
    let legal = deal_to_hand(&mut accepting, p1, &pirate.id, 1).remove(0);
    accepting
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    accepting.submit_cards(&[legal]).expect("the pirate matches the classification restriction");
    assert!(
        accepting.state().object_for_instance(legal).is_some(),
        "the classified candidate entered play"
    );

    let (mut refusing, f) = machine();
    refusing.state_mut().add_definition(source.clone());
    inkwell(&mut refusing, p1, &f.filler.id, 4);
    let source_card = deal_to_hand(&mut refusing, p1, &source.id, 1).remove(0);
    let illegal = deal_to_hand(&mut refusing, p1, &f.bully.id, 1).remove(0);
    refusing
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    match refusing.submit_cards(&[illegal]) {
        Err(TurnError::Resolution(ResolutionError::PlayRestrictionViolation {
            reason, ..
        })) => {
            assert_eq!(reason, "required classification");
        }
        other => panic!("expected a classification violation, got {other:?}"),
    }
    assert!(
        refusing.state().object_for_instance(illegal).is_none(),
        "the unclassified candidate never entered play"
    );
}
