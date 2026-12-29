//! Ready triggers: whenever an object is readied (CR 3.2.1.1 Ready step,
//! CR 3.2.2.3 Set-step bag drain).

use crate::support::{
    action, arrange_in_play, character, deal_to_hand, inkwell, machine, pending_bag_entry,
    player_ids,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility,
};
use lorcana_core::expression::effects::{EffectExpr, ObjectRef};
use lorcana_core::expression::values::{
    CardQuery, CardSelection, Chooser, ComparisonOp, ConditionExpr, CountSource, Distinctness,
    EventKind, KindFilter, PlayerRef, Predicate, Quantity, ReferenceExpr, SelectionVisibility,
    TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::TurnCommand;

/// "Whenever you ready this character, if you have 2 or more other
/// characters in play, gain 2 lore." (Christopher Robin – Adventurer)
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn christopher_robin(condition: Option<ConditionExpr>) -> CardDefinition {
    character(
        "robin-adventurer",
        "Christopher Robin",
        "Adventurer",
        6,
        [2, 6, 2],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("always_together").expect("ability id")),
            trigger: TriggerExpr::ObjectReadied {
                card: Some(Box::new(ReferenceExpr::ThisCard)),
                player: Some(PlayerRef::You),
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(2)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    )
}

/// "if you have 2 or more other characters in play"
fn two_other_characters() -> ConditionExpr {
    ConditionExpr::Predicate(Predicate::ValueComparison {
        left: Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
            keyword: None,
            zone: Zone::Play,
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
            exclude: Some(Box::new(ReferenceExpr::Source)),
            at_location: None,
            dynamic_cost: None,
        }))))),
        op: ComparisonOp::GreaterOrEqual,
        right: Box::new(ValueExpr::Fixed(2)),
    })
}

/// A "ready a chosen character" action: an inline selection of one
/// character in play, readied when the effect resolves.
fn ready_chosen_action() -> CardDefinition {
    action(
        "ready-chosen",
        "Ready Chosen",
        1,
        false,
        vec![EffectExpr::Ready {
            target: ObjectRef::Select(Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Play,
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
            })),
        }],
    )
}

#[test]
fn a_ready_trigger_fires_when_the_readied_character_readies_during_the_ready_step() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let robin = christopher_robin(Some(two_other_characters()));
    machine.state_mut().add_definition(robin.clone());
    arrange_in_play(&mut machine, p1, &f.quester);
    arrange_in_play(&mut machine, p1, &f.bully);
    let (robin_card, robin_object) = arrange_in_play(&mut machine, p1, &robin);
    machine.state_mut().exert_object(robin_object).expect("exert robin");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end first turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end second turn");

    // The trigger queued during the Ready step's game-state check and
    // waits in the bag for the Set-step drain (CR 3.2.1.4, CR 3.2.2.3).
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve ready trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 2, "the readying gained 2 lore");
    assert!(
        machine.state().zones.bag_is_empty(p1).expect("bag"),
        "exactly one trigger queued for the readying"
    );
    assert!(
        machine.state().events.log.iter().any(|event| {
            event.kind == EventKind::ObjectReadied && event.affected_cards.contains(&robin_card)
        }),
        "the readying was recorded"
    );
}

#[test]
fn a_ready_trigger_condition_gates_queueing() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    // Only ONE other character in play: "2 or more other characters" fails
    // at trigger time, so the guard blocks queueing entirely.
    let robin = christopher_robin(Some(two_other_characters()));
    machine.state_mut().add_definition(robin.clone());
    arrange_in_play(&mut machine, p1, &f.quester);
    let (_, robin_object) = arrange_in_play(&mut machine, p1, &robin);
    machine.state_mut().exert_object(robin_object).expect("exert robin");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end first turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end second turn");

    assert!(machine.pending_choice().is_none(), "the condition blocked queueing the ready trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
    assert!(
        machine.state().objects.get(&robin_object).expect("object").ready,
        "the readying itself still happened"
    );
}

#[test]
fn an_effect_ready_fires_the_trigger_and_an_already_ready_object_records_nothing() {
    let (p1, _p2) = player_ids();
    let ready_action = ready_chosen_action();

    // An effect ready of an exerted object fires the trigger.
    let (mut effect_machine, effect_f) = machine();
    let robin = christopher_robin(Some(two_other_characters()));
    effect_machine.state_mut().add_definition(robin.clone());
    effect_machine.state_mut().add_definition(ready_action.clone());
    arrange_in_play(&mut effect_machine, p1, &effect_f.quester);
    arrange_in_play(&mut effect_machine, p1, &effect_f.bully);
    let (robin_card, robin_object) = arrange_in_play(&mut effect_machine, p1, &robin);
    effect_machine.state_mut().exert_object(robin_object).expect("exert robin");
    inkwell(&mut effect_machine, p1, &effect_f.filler.id, 2);
    let action_card = deal_to_hand(&mut effect_machine, p1, &ready_action.id, 1).remove(0);
    effect_machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the ready action");
    effect_machine.submit_cards(&[robin_card]).expect("ready the robin");
    effect_machine
        .submit_bag_ability(pending_bag_entry(&effect_machine))
        .expect("resolve ready trigger");
    assert_eq!(
        effect_machine.state().lore_of(p1).expect("lore"),
        2,
        "the effect ready fired the trigger"
    );

    // Readying an already-ready object records no event and fires nothing.
    let (mut machine, f) = machine();
    let robin = christopher_robin(None);
    machine.state_mut().add_definition(robin.clone());
    machine.state_mut().add_definition(ready_action.clone());
    let (robin_card, _) = arrange_in_play(&mut machine, p1, &robin);
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let action_card = deal_to_hand(&mut machine, p1, &ready_action.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the ready action");
    machine.submit_cards(&[robin_card]).expect("choose the ready robin");
    assert!(
        machine.pending_choice().is_none(),
        "readying an already-ready object fires no trigger"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
    assert_eq!(
        machine
            .state()
            .events
            .log
            .iter()
            .filter(|event| event.kind == EventKind::ObjectReadied)
            .count(),
        0,
        "readying an already-ready object records no event"
    );
}

#[test]
fn a_ready_trigger_does_not_fire_for_another_objects_readying() {
    let (p1, _p2) = player_ids();
    let ready_action = ready_chosen_action();
    let (mut machine, f) = machine();
    let robin = christopher_robin(None);
    machine.state_mut().add_definition(robin.clone());
    machine.state_mut().add_definition(ready_action.clone());
    arrange_in_play(&mut machine, p1, &robin);
    let (quester_card, quester_object) = arrange_in_play(&mut machine, p1, &f.quester);
    machine.state_mut().exert_object(quester_object).expect("exert quester");
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let action_card = deal_to_hand(&mut machine, p1, &ready_action.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the ready action");
    machine.submit_cards(&[quester_card]).expect("ready the quester");
    assert!(
        machine.pending_choice().is_none(),
        "another object's readying does not match the source-scoped trigger"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
    assert!(
        machine.state().objects.get(&quester_object).expect("object").ready,
        "the quester's readying really happened"
    );
}
