//! Challenge-damage replacement: "Whenever one of your other characters
//! would be dealt damage, put that many damage counters on this character
//! instead" must fire for challenge damage (beast-selfless-protector's
//! shape), not only for resolver-proposed effect damage.

use crate::support::{arrange_in_play, character, machine, player_ids};
use lorcana_core::expression::ability::TriggeredAbility;
use lorcana_core::expression::effects::{AmountSpec, EffectExpr, ObjectRef, ObjectTarget};
use lorcana_core::expression::values::{
    CardQuery, ChallengeDeclarationParticipation, ChallengeRole, ConditionExpr, Duration,
    EventKind, KindFilter, NameFilter, NameMatchMode, PlayerRef, Predicate, StateFilter,
    TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::expression::AbilityExpr;
use lorcana_core::resolution::ChoiceRequest;
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::{TurnCommand, TurnOutcome};

/// A controller-owned character with enough willpower to survive.
fn survivor(id: &str) -> CardDefinition {
    let mut def = character(id, "Survivor", "Test", 2, [1, 9, 1], vec![]);
    def.abilities.clear();
    def
}

fn yours_query() -> CardQuery {
    CardQuery {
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
    }
}

/// The challenge gate's defender query: an opposing damaged character.
fn opposing_damaged_query() -> CardQuery {
    CardQuery { state: Some(StateFilter::Damaged), owner: PlayerRef::Opponent, ..yours_query() }
}

#[test]
fn challenge_damage_is_rewritten_by_a_replacement() {
    // Beast – Selfless Protector's shape: the replacement reads "that
    // many" from the proposal and puts that many counters on the
    // replacement source instead. The damage is dealt by the challenge
    // process, outside the resolver pipeline.
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();

    let mut protector_def =
        character("test-protector", "Selfless", "Protector", 2, [1, 9, 1], vec![]);
    protector_def.abilities.clear();
    machine.state_mut().add_definition(protector_def.clone());
    let (_, protector) = arrange_in_play(&mut machine, p2, &protector_def);

    let victim_def = survivor("test-victim");
    machine.state_mut().add_definition(victim_def.clone());
    let (_, victim) = arrange_in_play(&mut machine, p2, &victim_def);
    machine.state_mut().exert_object(victim).expect("exert victim");

    machine
        .state_mut()
        .create_replacement(
            Some(protector),
            p2,
            ConditionExpr::Predicate(Predicate::ProposedEvent {
                kind: EventKind::DamageDealt,
                victim: Some(Box::new(yours_query())),
            }),
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::ProposedEventAmount)),
                bind: None,
            },
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create replacement");

    // Player one's challenger attacks player two's victim: the challenge
    // damage to the victim is dealt by the challenge process, outside the
    // resolver pipeline, yet the replacement must still rewrite it.
    let challenger = arrange_in_play(&mut machine, p1, &f.bully).1;
    machine
        .submit(TurnCommand::Challenge { challenger, defender: victim })
        .expect("challenge resolves");

    let victim_damage = machine.state().objects.get(&victim).map_or(0, |object| object.damage);
    let protector_damage =
        machine.state().objects.get(&protector).map_or(0, |object| object.damage);
    assert_eq!(victim_damage, 0, "the challenge damage was rewritten away");
    assert_eq!(
        protector_damage, 3,
        "the rewrite put that many counters on the replacement source instead"
    );
    let _ = f;
}

/// A Raya-shaped gate: the challenger takes no damage from challenges
/// against damaged characters. The rewrite is empty because an applied
/// replacement never places the proposed damage.
fn damaged_defender_gate() -> (ConditionExpr, EffectExpr) {
    (
        ConditionExpr::All(vec![
            ConditionExpr::Predicate(Predicate::ProposedEvent {
                kind: EventKind::DamageDealt,
                victim: Some(Box::new(yours_query())),
            }),
            ConditionExpr::Predicate(Predicate::ProposedEventChallenge {
                role: ChallengeRole::Challenger,
                other: Box::new(opposing_damaged_query()),
            }),
        ]),
        EffectExpr::Sequence(vec![]),
    )
}

#[test]
fn a_replacement_gated_on_a_damaged_defender_rewrites_only_that_challenge() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();

    let challenger_def =
        character("test-gated-challenger", "Gated", "Challenger", 3, [3, 9, 1], vec![]);
    machine.state_mut().add_definition(challenger_def.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &challenger_def);

    let defender_def = survivor("test-defender");
    machine.state_mut().add_definition(defender_def.clone());
    let (_, defender) = arrange_in_play(&mut machine, p2, &defender_def);
    machine.state_mut().exert_object(defender).expect("exert defender");
    // "a damaged character": the pre-challenge damage the gate reads.
    machine.state_mut().objects.get_mut(&defender).expect("defender").damage = 1;

    let (applies_to, effect) = damaged_defender_gate();
    machine
        .state_mut()
        .create_replacement(
            Some(challenger),
            p1,
            applies_to,
            effect,
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create replacement");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge resolves");

    let challenger_damage =
        machine.state().objects.get(&challenger).map_or(0, |object| object.damage);
    let defender_damage = machine.state().objects.get(&defender).map_or(0, |object| object.damage);
    assert_eq!(challenger_damage, 0, "she takes no damage from the challenge");
    assert_eq!(
        defender_damage, 4,
        "the defender still takes its challenge damage (1 pre-existing + 3 dealt)"
    );
}

#[test]
fn an_undamaged_defender_does_not_trigger_the_challenge_gate() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();

    let challenger_def =
        character("test-gated-challenger", "Gated", "Challenger", 3, [3, 9, 1], vec![]);
    machine.state_mut().add_definition(challenger_def.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &challenger_def);

    let defender_def = survivor("test-defender");
    machine.state_mut().add_definition(defender_def.clone());
    let (_, defender) = arrange_in_play(&mut machine, p2, &defender_def);
    machine.state_mut().exert_object(defender).expect("exert defender");

    let (applies_to, effect) = damaged_defender_gate();
    machine
        .state_mut()
        .create_replacement(
            Some(challenger),
            p1,
            applies_to,
            effect,
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create replacement");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge resolves");

    let challenger_damage =
        machine.state().objects.get(&challenger).map_or(0, |object| object.damage);
    let defender_damage = machine.state().objects.get(&defender).map_or(0, |object| object.damage);
    assert_eq!(challenger_damage, 1, "an undamaged defender does not trigger the gate");
    assert_eq!(defender_damage, 3, "the defender still takes its challenge damage");
}

#[test]
fn the_challenge_gate_requires_the_source_to_hold_the_role() {
    // The gate is pinned to the replacement's own source: a bystander's
    // gated replacement must not rewrite another character's challenge,
    // and effect damage during the challenge is not challenge damage.
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();

    // A declaration trigger deals effect damage to the challenger while
    // the challenge is in progress; its proposal carries no challenge
    // context, so the gate must never rewrite it.
    let challenger_def = character(
        "test-gated-challenger",
        "Gated",
        "Challenger",
        3,
        [3, 9, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: None,
            text: None,
            trigger: TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Challenger,
            },
            triggers: Vec::new(),
            origin: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    machine.state_mut().add_definition(challenger_def.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &challenger_def);

    // The bystander carries the gate but never challenges.
    let bystander_def = character("test-gate-bystander", "Bystander", "Gate", 2, [1, 9, 1], vec![]);
    machine.state_mut().add_definition(bystander_def.clone());
    let (_, bystander) = arrange_in_play(&mut machine, p1, &bystander_def);

    let defender_def = survivor("test-defender");
    machine.state_mut().add_definition(defender_def.clone());
    let (_, defender) = arrange_in_play(&mut machine, p2, &defender_def);
    machine.state_mut().exert_object(defender).expect("exert defender");
    machine.state_mut().objects.get_mut(&defender).expect("defender").damage = 1;

    let (applies_to, effect) = damaged_defender_gate();
    machine
        .state_mut()
        .create_replacement(
            Some(bystander),
            p1,
            applies_to,
            effect,
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create replacement");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge starts");
    // The declaration trigger parks in the bag; resolving it lets the
    // challenge continue into the damage step.
    machine
        .submit_bag_ability(crate::support::pending_bag_entry(&machine))
        .expect("resolve declaration trigger");

    let challenger_damage =
        machine.state().objects.get(&challenger).map_or(0, |object| object.damage);
    assert_eq!(
        challenger_damage, 3,
        "the bystander's gate rewrote neither the effect damage nor the challenge damage"
    );
    let _ = f;
}

/// The selfless-protector shape as a replacement condition and rewrite:
/// "if a character of yours would be dealt damage, put that many damage
/// counters on this character instead."
fn shield_pair() -> (ConditionExpr, EffectExpr) {
    (
        ConditionExpr::Predicate(Predicate::ProposedEvent {
            kind: EventKind::DamageDealt,
            victim: Some(Box::new(yours_query())),
        }),
        EffectExpr::PutDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::ProposedEventAmount)),
            bind: None,
        },
    )
}

#[test]
fn the_affected_player_chooses_among_applicable_challenge_replacements() {
    // Two instances of one replacement effect — identical condition,
    // clause, and duration — from two different protectors: the victim's
    // controller chooses which rewrites the deal (CR 6.5.3), and the
    // unchosen instance ceases to exist (CR 6.5.8).
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();

    let mut warden_def = character("test-protector-a", "Protector", "A", 2, [1, 9, 1], vec![]);
    warden_def.abilities.clear();
    machine.state_mut().add_definition(warden_def.clone());
    let (_, warden) = arrange_in_play(&mut machine, p2, &warden_def);

    let mut guardian_def = character("test-protector-b", "Protector", "B", 2, [1, 9, 1], vec![]);
    guardian_def.abilities.clear();
    machine.state_mut().add_definition(guardian_def.clone());
    let (_, guardian) = arrange_in_play(&mut machine, p2, &guardian_def);

    let victim_def = survivor("test-victim");
    machine.state_mut().add_definition(victim_def.clone());
    let (_, victim) = arrange_in_play(&mut machine, p2, &victim_def);
    machine.state_mut().exert_object(victim).expect("exert victim");

    let (applies_to, effect) = shield_pair();
    let first = machine
        .state_mut()
        .create_replacement(
            Some(warden),
            p2,
            applies_to.clone(),
            effect.clone(),
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create first instance");
    let second = machine
        .state_mut()
        .create_replacement(
            Some(guardian),
            p2,
            applies_to,
            effect,
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create second instance");

    let challenger = arrange_in_play(&mut machine, p1, &f.bully).1;
    let outcome = machine
        .submit(TurnCommand::Challenge { challenger, defender: victim })
        .expect("the challenge parks a choice");
    let pending = match outcome {
        TurnOutcome::AwaitingChoice(pending) => pending,
        other => panic!("expected the affected player's choice, got {other:?}"),
    };
    assert_eq!(pending.chooser, p2, "the victim's controller chooses");
    let ChoiceRequest::Replacement { options } = pending.request else {
        panic!("expected a replacement choice");
    };
    assert_eq!(options, vec![first, second], "both instances are offered, in stable order");

    machine.submit_replacement(second).expect("choose the second instance");

    let damage_of = |object: lorcana_core::state::ObjectInstanceId| {
        machine.state().objects.get(&object).map_or(0, |object| object.damage)
    };
    assert_eq!(damage_of(victim), 0, "the challenge damage was rewritten away");
    assert_eq!(damage_of(guardian), 3, "the chosen instance's rewrite landed");
    assert_eq!(damage_of(warden), 0, "the unchosen instance never applied");
    assert!(
        machine.state().durations.replacements.is_empty(),
        "the unchosen duplicate ceased and the chosen instance was spent"
    );
    let _ = f;
}

#[test]
fn an_unoffered_answer_to_the_challenge_choice_fails_loudly() {
    // No default first pick: the machine waits for the affected player,
    // an answer outside the offered options fails loudly, and a
    // legitimate answer completes the challenge (CR 6.5.3).
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();

    let mut protector_def =
        character("test-protector-loud", "Protector", "Loud", 2, [1, 9, 1], vec![]);
    protector_def.abilities.clear();
    machine.state_mut().add_definition(protector_def.clone());
    let (_, protector) = arrange_in_play(&mut machine, p2, &protector_def);

    let mut bystander_def =
        character("test-bystander-loud", "Bystander", "Loud", 2, [1, 9, 1], vec![]);
    bystander_def.abilities.clear();
    machine.state_mut().add_definition(bystander_def.clone());
    let (_, bystander) = arrange_in_play(&mut machine, p2, &bystander_def);

    let victim_def = survivor("test-victim-loud");
    machine.state_mut().add_definition(victim_def.clone());
    let (_, victim) = arrange_in_play(&mut machine, p2, &victim_def);
    machine.state_mut().exert_object(victim).expect("exert victim");

    let (applies_to, effect) = shield_pair();
    let first = machine
        .state_mut()
        .create_replacement(
            Some(protector),
            p2,
            applies_to.clone(),
            effect.clone(),
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create first instance");
    let second = machine
        .state_mut()
        .create_replacement(
            Some(bystander),
            p2,
            applies_to,
            effect,
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create second instance");

    let challenger = arrange_in_play(&mut machine, p1, &f.bully).1;
    let outcome = machine
        .submit(TurnCommand::Challenge { challenger, defender: victim })
        .expect("the challenge parks a choice");
    assert!(matches!(outcome, TurnOutcome::AwaitingChoice(_)));

    // A matching replacement created after the choice was presented is
    // not among the offered options: the machine does not re-present. Its
    // victim query names the original victim, so the chosen shield's
    // redirect (a fresh proposal onto the protector) stays untouched.
    let stranger = machine
        .state_mut()
        .create_replacement(
            None,
            p2,
            ConditionExpr::Predicate(Predicate::ProposedEvent {
                kind: EventKind::DamageDealt,
                victim: Some(Box::new(CardQuery {
                    name: Some(NameFilter {
                        name: "Survivor".to_string(),
                        mode: NameMatchMode::PrintedName,
                    }),
                    ..yours_query()
                })),
            }),
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            Duration::IndefiniteWhileSourceInPlay,
        )
        .expect("create stranger");

    // The illegal answer changes nothing: the machine still waits.
    assert!(machine.submit_replacement(stranger).is_err(), "an unoffered answer fails loudly");
    assert!(machine.pending_choice().is_some(), "the choice is still pending");
    assert_eq!(
        machine.state().objects.get(&victim).map_or(0, |object| object.damage),
        0,
        "no damage was committed while the choice waits"
    );

    machine.submit_replacement(first).expect("choose the first instance");
    assert_eq!(
        machine.state().objects.get(&protector).map_or(0, |object| object.damage),
        3,
        "the chosen instance's rewrite landed once the answer arrived"
    );
    assert_eq!(
        machine.state().objects.get(&victim).map_or(0, |object| object.damage),
        0,
        "the challenge damage was rewritten away"
    );
    let _ = second;
    let _ = f;
}
