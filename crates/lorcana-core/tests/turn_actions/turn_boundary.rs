//! Turn-boundary trigger tests (openspec change `add-turn-boundary-triggers`).
//!
//! Step 0 of the change's expressiveness probe pinned that the measured
//! turn-boundary wordings are expressible with the existing vocabulary:
//! the bare [`TriggerExpr::StartOfTurn`] / [`TriggerExpr::EndOfTurn`]
//! triggers watch every player's boundary, and the documented
//! `ControllerIsActive` composition scopes them to a player relative to
//! the trigger's controller — `ControllerIsActive` for "your turn" (the
//! Beast – Tragic Hero pattern) and `Not(ControllerIsActive)` for "each
//! opponent's turn" (the Dopey – Always Playful pattern, whose negation
//! the predicate docs define as an opponent's turn). These tests pin each
//! spec scenario's behaviour through that canonical composition, plus the
//! per-turn count condition the proposal rides on the existing event
//! query machinery.

use crate::support::{
    arrange_in_play, character, deal_to_hand, inkwell, machine, pending_bag_entry, player_ids,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility,
};
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{
    ComparisonOp, ConditionExpr, EventKind, EventQuery, KindFilter, PlayerRef, Predicate,
    StateFilter, TriggerExpr, UsagePolicy, ValueExpr,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::TurnCommand;

/// A character watching a turn boundary: "At the end of [the scoped] turn,
/// [if the condition holds], gain `gain` lore." The condition carries the
/// player scoping and any wording condition, exactly as the canonical
/// composition encodes them.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn boundary_watch(
    id: &str,
    trigger: TriggerExpr,
    condition: Option<ConditionExpr>,
    gain: i32,
) -> CardDefinition {
    character(
        id,
        "Boundary Watch",
        "Watch",
        2,
        [2, 2, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new(&id.replace('-', "_")).expect("ability id")),
            trigger,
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
                amount: Box::new(ValueExpr::Fixed(gain)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    )
}

/// The controller's own turn scoping: `ControllerIsActive` on the boundary
/// trigger (spec scenario "Your end step triggers").
#[test]
fn a_your_turn_end_of_turn_trigger_queues_when_the_controllers_end_step_begins() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    let definition = boundary_watch(
        "your-turn-boundary",
        TriggerExpr::EndOfTurn,
        Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
        1,
    );
    machine.state_mut().add_definition(definition.clone());
    arrange_in_play(&mut machine, p1, &definition);

    let lore_before = machine.state().lore_of(p1).expect("lore");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert!(
        machine.pending_choice().is_some(),
        "the controller's end step queues the your-turn trigger"
    );
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), lore_before + 1);
    assert!(
        machine
            .state()
            .events
            .log
            .iter()
            .any(|event| event.kind == EventKind::EndOfTurnStarted && event.controller == p1),
        "the trigger watched the controller's own end-of-turn boundary event"
    );
}

/// The opponent-turn scoping across two full cycles: the trigger queues
/// exactly once per opponent turn and never on the controller's own
/// boundary (spec scenarios "Each opponent's end step triggers" and
/// "Other players' turns do not trigger a your-turn trigger", mirrored).
#[test]
fn an_opponent_turn_end_of_turn_trigger_queues_once_per_opponent_turn_and_never_on_the_controllers_own(
) {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    let definition = boundary_watch(
        "opponent-turn-boundary",
        TriggerExpr::EndOfTurn,
        Some(ConditionExpr::Not(Box::new(ConditionExpr::Predicate(Predicate::ControllerIsActive)))),
        1,
    );
    machine.state_mut().add_definition(definition.clone());
    arrange_in_play(&mut machine, p1, &definition);

    let lore_before = machine.state().lore_of(p1).expect("lore");

    // Cycle 1: the controller's own end step does not queue.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end own turn");
    assert!(
        machine.pending_choice().is_none(),
        "the controller's own end step does not queue an opponent-scoped trigger"
    );

    // The opponent's end step queues exactly one instance.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end opponent turn");
    assert!(
        machine.pending_choice().is_some(),
        "an opponent's end step queues the opponent-scoped trigger"
    );
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        lore_before + 1,
        "one opponent turn queues exactly one instance"
    );

    // Cycle 2: the scoping survives the next full turn rotation.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end own turn");
    assert!(
        machine.pending_choice().is_none(),
        "the controller's own end step still does not queue"
    );
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end opponent turn");
    assert!(machine.pending_choice().is_some(), "the next opponent turn queues again");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        lore_before + 2,
        "exactly one queue per opponent turn across two cycles"
    );
}

/// The per-turn count condition holds at the boundary: "At the end of your
/// turn, if you played 2 or more characters this turn, …" (spec scenario
/// "Condition holds"), read from the play events the log already records.
#[test]
fn a_per_turn_count_condition_holds_at_the_boundary_and_queues_the_ability() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let definition = boundary_watch(
        "count-boundary",
        TriggerExpr::EndOfTurn,
        Some(ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::EventCount(EventQuery::CountKindPlayedThisTurn {
                kind: KindFilter::Character,
            })),
            op: ComparisonOp::GreaterOrEqual,
            right: Box::new(ValueExpr::Fixed(2)),
        })),
        1,
    );
    machine.state_mut().add_definition(definition.clone());
    arrange_in_play(&mut machine, p1, &definition);

    let bully = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    let weakling = deal_to_hand(&mut machine, p1, &f.weakling.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: bully,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play bully");
    machine
        .submit(TurnCommand::PlayCard {
            card: weakling,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play weakling");

    let lore_before = machine.state().lore_of(p1).expect("lore");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert!(
        machine.pending_choice().is_some(),
        "the per-turn count condition holds and queues the ability"
    );
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), lore_before + 1);
}

/// The same boundary with the count condition unmet: one character played
/// is not two, so the ability does not queue (spec scenario "Condition
/// fails").
#[test]
fn a_per_turn_count_condition_that_fails_at_the_boundary_does_not_queue_the_ability() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let definition = boundary_watch(
        "count-boundary-failing",
        TriggerExpr::EndOfTurn,
        Some(ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::EventCount(EventQuery::CountKindPlayedThisTurn {
                kind: KindFilter::Character,
            })),
            op: ComparisonOp::GreaterOrEqual,
            right: Box::new(ValueExpr::Fixed(2)),
        })),
        1,
    );
    machine.state_mut().add_definition(definition.clone());
    arrange_in_play(&mut machine, p1, &definition);

    let weakling = deal_to_hand(&mut machine, p1, &f.weakling.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: weakling,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play weakling");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert!(
        machine.pending_choice().is_none(),
        "one character play does not meet the 2-or-more count, so nothing queues"
    );
}

/// The exerted-state condition holds at the boundary: "At the end of your
/// turn, if this character is exerted, …" (the Simba – Pride Protector
/// family), read through the source-state predicate.
#[test]
fn an_exerted_state_condition_holds_at_the_boundary_and_queues_the_ability() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    let definition = boundary_watch(
        "exerted-boundary",
        TriggerExpr::EndOfTurn,
        Some(ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted))),
        1,
    );
    machine.state_mut().add_definition(definition.clone());
    let (_card, object) = arrange_in_play(&mut machine, p1, &definition);
    machine.state_mut().exert_object(object).expect("exert the watcher");

    let lore_before = machine.state().lore_of(p1).expect("lore");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert!(
        machine.pending_choice().is_some(),
        "the exerted state holds at the boundary and queues the ability"
    );
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), lore_before + 1);
}

/// Boundary ordering determinism: two of the controller's characters watch
/// the same boundary, and the two queued instances resolve in one stable
/// order across identical runs (change task 3.1).
#[test]
fn boundary_triggers_resolve_in_a_deterministic_order() {
    /// Runs one boundary with two same-controller triggers and returns the
    /// lore gains in resolution order; the distinct gains identify which
    /// trigger resolved each step.
    fn run_once() -> Vec<u32> {
        let (p1, _p2) = player_ids();
        let (mut machine, _f) = machine();
        let first = boundary_watch(
            "order-first",
            TriggerExpr::EndOfTurn,
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
            1,
        );
        let second = boundary_watch(
            "order-second",
            TriggerExpr::EndOfTurn,
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
            4,
        );
        machine.state_mut().add_definition(first.clone());
        machine.state_mut().add_definition(second.clone());
        arrange_in_play(&mut machine, p1, &first);
        arrange_in_play(&mut machine, p1, &second);

        machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
        let mut order = Vec::new();
        while machine.pending_choice().is_some() {
            let before = machine.state().lore_of(p1).expect("lore");
            machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve");
            order.push(machine.state().lore_of(p1).expect("lore") - before);
        }
        assert_eq!(order.len(), 2, "both boundary triggers queued");
        order
    }

    let first_run = run_once();
    let second_run = run_once();
    assert_eq!(
        first_run, second_run,
        "the boundary resolution order is deterministic across identical runs"
    );
}
