//! Generated rule modifiers, floating triggers, and controller-aware durations.

use crate::support::{
    arrange_in_play, character, deal_to_hand, inkwell, machine, pending_bag_entry, player_ids,
    quest_prevention_action, rejection,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ConditionTiming, Permission, TriggeredAbility,
};
use lorcana_core::expression::effects::{
    EffectExpr, ModifierCharacteristic, ModifierOperation, ObjectRef, ValueTiming,
};
use lorcana_core::expression::keyword::{Keyword, KeywordKind};
use lorcana_core::expression::values::{
    Characteristic, ConditionExpr, Duration, EventKind, PlayerRef, Predicate, TriggerExpr,
    UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::state::Visibility;
use lorcana_core::turn::{RejectionKind, TurnCommand};

// ----------------------------------------------------------------------
// Generated rule modifiers
// ----------------------------------------------------------------------

#[test]
fn apply_modifier_creates_a_typed_quest_prevention_checked_at_quest_declaration() {
    let (p1, _p2) = player_ids();
    let denial = quest_prevention_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(denial.clone());
    let (target_card, target) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, unaffected) = arrange_in_play(&mut machine, p1, &f.bully);
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let action_card = deal_to_hand(&mut machine, p1, &denial.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play denial");
    machine.submit_cards(&[target_card]).expect("choose target");
    assert_eq!(
        machine.state().modifier_registry.rule.len(),
        1,
        "the typed rule modifier was stored"
    );

    let rejected = rejection(machine.submit(TurnCommand::Quest { object: target }));
    assert!(
        matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the prevented character cannot quest, got {:?}",
        rejected.kind
    );
    machine.submit(TurnCommand::Quest { object: unaffected }).expect("unaffected character quests");
}

#[test]
fn a_generated_challenge_prevention_is_checked_at_challenge_declaration() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, prevented) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, unaffected) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");
    machine
        .state_mut()
        .add_rule_modifier(
            prevented,
            Permission::Challenge,
            None,
            Duration::ThisTurn,
            None,
            p1,
            None,
        )
        .expect("add challenge prevention");

    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger: prevented, defender }));
    assert!(
        matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the prevented character cannot challenge, got {:?}",
        rejected.kind
    );
    machine
        .submit(TurnCommand::Challenge { challenger: unaffected, defender })
        .expect("unaffected character challenges");
}

#[test]
fn a_generated_ready_prevention_skips_only_the_configured_ready_step() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, prevented) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, unaffected) = arrange_in_play(&mut machine, p1, &f.quester);
    machine.state_mut().exert_object(prevented).expect("exert prevented");
    machine.state_mut().exert_object(unaffected).expect("exert unaffected");
    machine
        .state_mut()
        .add_rule_modifier(
            prevented,
            Permission::Ready,
            None,
            Duration::DuringNextTurnOfTargetController,
            None,
            p1,
            None,
        )
        .expect("add ready prevention");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end first turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end second turn");

    assert!(
        !machine.state().objects.get(&prevented).expect("prevented").ready,
        "the prevented object stayed exerted through its controller's next ready step"
    );
    assert!(
        machine.state().objects.get(&unaffected).expect("unaffected").ready,
        "an unaffected object readied normally"
    );
}

// ----------------------------------------------------------------------
// Generated floating triggers
// ----------------------------------------------------------------------

#[test]
fn a_scoped_floating_quest_trigger_queues_each_matching_quest_and_ignores_opponents() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, source) = arrange_in_play(&mut machine, p1, &f.weakling);
    let (_, first) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, second) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, opposing) = arrange_in_play(&mut machine, p2, &f.quester);
    let trigger = TriggeredAbility {
        id: None,
        trigger: TriggerExpr::CharacterQuested { card: None, player: Some(PlayerRef::You) },
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(7)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    };
    machine
        .state_mut()
        .create_generated_effect(
            Some(source),
            p1,
            Duration::IndefiniteWhileSourceInPlay,
            Some(trigger),
            None,
        )
        .expect("create floating trigger");

    machine.submit(TurnCommand::Quest { object: first }).expect("first quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("first floating instance");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 9, "quest lore plus one trigger");
    machine.submit(TurnCommand::Quest { object: second }).expect("second quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("second floating instance");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        17,
        "each matching quest queues independently"
    );

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.submit(TurnCommand::Quest { object: opposing }).expect("opposing quest");
    assert!(
        machine.pending_choice().is_none(),
        "an opposing quest does not queue the controller-scoped trigger"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 17, "no floating trigger resolved");
}

#[test]
fn an_end_of_turn_generated_trigger_resolves_after_its_source_leaves_play() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, source) = arrange_in_play(&mut machine, p1, &f.weakling);
    let trigger = TriggeredAbility {
        id: None,
        trigger: TriggerExpr::EndOfTurn,
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(7)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    };
    let generated = machine
        .state_mut()
        .create_generated_effect(Some(source), p1, Duration::ThisTurn, Some(trigger), None)
        .expect("create delayed trigger");
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves play");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve delayed trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 7);
    let lore_event = machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::LoreGained)
        .expect("lore event");
    assert_eq!(lore_event.effect, Some(generated), "the event carries generated-effect provenance");
}

// ----------------------------------------------------------------------
// Controller-aware next-turn durations
// ----------------------------------------------------------------------

#[test]
fn a_reckless_grant_during_the_targets_next_turn_is_inactive_now_active_next_turn_then_expires() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, target) = arrange_in_play(&mut machine, p2, &f.quester);
    machine
        .state_mut()
        .grant_keyword(
            target,
            Keyword::Reckless,
            None,
            Duration::DuringNextTurnOfTargetController,
            p1,
            None,
        )
        .expect("grant reckless");

    assert!(
        !machine.state().has_keyword(target, KeywordKind::Reckless).expect("keyword now"),
        "the grant is inactive during the creation turn"
    );
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end creation turn");
    assert_eq!(machine.state().turn.active_player, p2);
    assert!(
        machine.state().has_keyword(target, KeywordKind::Reckless).expect("keyword next"),
        "the grant is active during the target controller's next turn"
    );
    let quest = rejection(machine.submit(TurnCommand::Quest { object: target }));
    assert!(
        matches!(quest.kind, RejectionKind::CharacterNotAvailable { .. }),
        "Reckless behavior applies during that turn, got {:?}",
        quest.kind
    );
    let (_, defender) = arrange_in_play(&mut machine, p1, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");
    let blocked = rejection(machine.submit(TurnCommand::EndTurn { player: p2 }));
    assert!(
        matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }),
        "the granted keyword also creates Reckless challenge pressure, got {:?}",
        blocked.kind
    );
    machine.state_mut().exert_object(target).expect("remove the pressure");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end target turn");
    assert!(
        !machine.state().has_keyword(target, KeywordKind::Reckless).expect("keyword after"),
        "the grant expires after the target controller's next turn"
    );
}

// ----------------------------------------------------------------------
// Effect-controller duration anchoring (CR 3.2.1.3, CR 6.1.13)
// ----------------------------------------------------------------------

/// Dopey – Always Playful's shape: "Whenever an opponent's turn starts,
/// this character gets +1 {S} until the start of your next turn."
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn dopey_always_playful() -> CardDefinition {
    character(
        "dopey-always-playful",
        "Dopey",
        "Always Playful",
        3,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("always_playful").expect("ability id")),
            trigger: TriggerExpr::StartOfTurn,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: Some(ConditionExpr::Not(Box::new(ConditionExpr::Predicate(
                Predicate::ControllerIsActive,
            )))),
            resolution_condition: None,
            effect: EffectExpr::ApplyModifier {
                target: ObjectRef::Source,
                characteristic: ModifierCharacteristic::Strength,
                amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
                operation: ModifierOperation::Add,
                duration: Duration::UntilStartOfNextTurn(PlayerRef::You),
                unless: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    )
}

#[test]
fn a_boost_granted_during_the_opponents_turn_expires_at_the_controllers_next_turn() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    let dopey = dopey_always_playful();
    machine.state_mut().add_definition(dopey.clone());
    let (_, dopey_object) = arrange_in_play(&mut machine, p1, &dopey);

    // Turn 2 begins with the opponent active: the start-of-turn trigger
    // queues for Dopey's controller and resolves from the bag.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end first turn");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve boost");
    let boosted = machine.state().effective_characteristic(dopey_object, Characteristic::Strength);
    assert_eq!(boosted, Ok(3), "the boost applies during the opponent's turn");

    // The controller's next turn begins at turn 3: the boost ends there
    // (CR 3.2.1.3) instead of persisting through it.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end second turn");
    let after = machine.state().effective_characteristic(dopey_object, Characteristic::Strength);
    assert_eq!(after, Ok(2), "the boost ended at the start of its controller's next turn");
}
