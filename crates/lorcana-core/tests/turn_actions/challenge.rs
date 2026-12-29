//! The challenge action: declaration triggers, simultaneous damage, and relational protection.

use crate::support::{
    action, arrange_in_play, character, deal_to_hand, inkwell, machine, pending_bag_entry,
    player_ids, rejection, self_protecting_character, team_protecting_character,
};
use lorcana_core::expression::ability::{AbilityExpr, AbilityId, TriggeredAbility};
use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
use lorcana_core::expression::effects::{
    EffectExpr, ModifierCharacteristic, ModifierOperation, ObjectRef, ObjectTarget, ValueTiming,
};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, ChallengeDeclarationParticipation, ChallengeRole, Chooser,
    ConditionExpr, Distinctness, Duration, EventKind, KindFilter, PlayerRef, Predicate, Quantity,
    SelectionVisibility, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, CardName};
use lorcana_core::state::Visibility;
use lorcana_core::turn::{RejectionKind, TurnCommand};

/// A character with one static ability conditioned on challenge
/// participation, for the in-progress-challenge window tests.
fn challenge_conditional(
    id: &str,
    name: &str,
    stats: [i32; 3],
    role: ChallengeRole,
    characteristic: ModifierCharacteristic,
    amount: i32,
) -> CardDefinition {
    character(
        id,
        name,
        "1",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("UNEXPECTED JUDGE".to_owned()),
            text: None,
            condition: Some(ConditionExpr::Predicate(Predicate::InChallenge(role))),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(amount)),
            },
        }))],
    )
}

// ----------------------------------------------------------------------
// Tasks 3.2–3.4: challenges
// ----------------------------------------------------------------------

#[test]
fn declaration_triggers_resolve_before_challenge_damage() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.challenger_trigger);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    // The declaration trigger waits in the bag; no damage exists yet
    // (CR 4.6.5).
    assert!(machine.pending_choice().is_some(), "the declaration trigger awaits the bag");
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 0);
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 0);

    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    // The trigger resolved before the damage step.
    assert_eq!(machine.state().lore_of(p2).expect("lore"), 1, "the declaration trigger resolved");
    let challenge_damage = machine.state().objects.get(&defender).expect("object").damage;
    assert_eq!(challenge_damage, 3, "challenge damage followed the declaration triggers");
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
    assert!(machine.state().zones.bag_is_empty(p2).expect("bag"));
}

#[test]
fn defender_side_challenge_triggers_do_not_fire_for_the_challenger() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.challenger_trigger);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        0,
        "the defender-only trigger did not fire"
    );
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 2);
}

#[test]
fn defender_side_challenge_triggers_can_reference_the_challenging_player() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let mut defender_definition = f.weakling.clone();
    defender_definition.id =
        CardDefinitionId::from_full_name("Challenging Player Watcher").expect("card id");
    defender_definition.name =
        CardName { name: "Challenging Player Watcher".to_string(), also_named: vec![] };
    defender_definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new("challenging_player_discards").expect("ability id")),
        trigger: TriggerExpr::ChallengeDeclared {
            participation: ChallengeDeclarationParticipation::Defender,
        },
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::Discard {
            selection: Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Hand,
                    owner: PlayerRef::Any,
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
                chooser: Chooser::TriggeringPlayer,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    }))];
    machine.state_mut().add_definition(defender_definition.clone());
    let chosen = deal_to_hand(&mut machine, p1, &f.filler.id, 1).remove(0);
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &defender_definition);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    let pending = machine.pending_choice().expect("discard choice");
    assert_eq!(pending.chooser, p1, "the challenging player chooses");
    machine.submit_cards(&[chosen]).expect("discard chosen card");

    assert!(
        machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard").contains(&chosen),
        "the challenging player's chosen card was discarded"
    );
}

#[test]
fn challenge_damage_is_simultaneous_and_checked() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (defender_top, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // Simultaneous damage, then the game-state check banished the
    // defender (CR 4.6.6.2, CR 4.6.6.3, CR 1.8.1.4).
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
    assert!(
        machine.state().object_for_instance(defender_top).is_none(),
        "the defender left play through the post-damage check"
    );
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p2)
            .expect("discard")
            .contains(&defender_top),
        "the banished defender is in the discard"
    );
    // Both damage events exist and the banish happened after them.
    let events: Vec<_> = machine.state().events.log.iter().map(|event| event.kind).collect();
    let damage_positions: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, kind)| **kind == EventKind::DamageDealt)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(damage_positions.len(), 2, "both participants took damage");
    let banish_position = events
        .iter()
        .position(|kind| {
            *kind == EventKind::Banished || *kind == EventKind::CharacterBanishedInChallenge
        })
        .expect("banish event");
    assert!(
        damage_positions.iter().all(|position| *position < banish_position),
        "damage applied before the post-damage game-state check"
    );
}

#[test]
fn a_challenge_damage_trigger_fires_for_the_challenger_dealing_damage() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    // "Whenever this character deals damage to another character in a
    // challenge" (CR 4.6.6): the challenger's own deal queues the trigger;
    // the defender's return damage does not, because that deal's source is
    // the defender, not the watcher.
    let striker = character(
        "challenge-damage-striker",
        "Striker",
        "1",
        2,
        [3, 4, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("challenge_damage_lore").expect("ability id")),
            trigger: TriggerExpr::ChallengeDamageDealt { victim: None },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    // A defender that survives the 3 damage, so no banishment trigger
    // muddies the bag.
    let survivor = character("challenge-damage-survivor", "Survivor", "1", 2, [1, 5, 0], vec![]);
    machine.state_mut().add_definition(striker.clone());
    machine.state_mut().add_definition(survivor.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &striker);
    let (_, defender) = arrange_in_play(&mut machine, p2, &survivor);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // The challenger dealt 3 damage to the survivor, which lives; the
    // challenge-damage trigger is in the bag.
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 3);
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the challenger's challenge-damage trigger resolved"
    );
}

#[test]
fn removing_a_participant_before_damage_prevents_it() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (defender_top, defender) = arrange_in_play(&mut machine, p2, &f.self_banisher);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");

    // The declaration trigger banished the defender; the challenge ended
    // with no damage dealt (CR 4.6.9).
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 0);
    assert!(machine.state().object_for_instance(defender_top).is_none());
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p2)
            .expect("discard")
            .contains(&defender_top),
        "the banished defender is in the discard"
    );
    let events: Vec<_> = machine.state().events.log.iter().map(|event| event.kind).collect();
    assert!(!events.contains(&EventKind::DamageDealt), "no damage was dealt");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
}

#[test]
fn readying_a_challenger_does_not_remove_it() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    // The challenger's own declaration trigger readies it mid-challenge.
    let challenger_definition = {
        let mut definition = f.bully.clone();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("brace").expect("ability id")),
            trigger: TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Challenger,
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Ready { target: ObjectRef::Source },
            usage_policy: UsagePolicy::Unlimited,
        }))];
        definition
    };
    machine.state_mut().add_definition(challenger_definition.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &challenger_definition);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");

    // The challenger stayed in the challenge and took the defender's
    // damage despite being readied (CR 4.6.4.4).
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
    assert!(machine.state().objects.get(&challenger).expect("object").ready);
}

#[test]
fn challenge_legality_rejects_illegal_participants_with_stable_diagnostics() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, own_character) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");
    let stranger = lorcana_core::state::ObjectInstanceId::new(999);

    // An unknown object is not an opposing object in play.
    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender: stranger }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::InvalidObject { reason: "not an opposing object in play", .. }
    ));

    // A character cannot challenge itself or its controller's other
    // characters (CR 4.6.4.1).
    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender: challenger }));
    assert!(matches!(rejected.kind, RejectionKind::IllegalTarget { .. }));
    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender: own_character }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::IllegalTarget {
            reason: "the challenged character must be an opposing character"
        }
    ));

    // Locations are legal challenge targets (CR 4.6.8); the success path
    // is covered by the location tests in `locations.rs`.

    // The challenger must be a character the acting player controls.
    let (_, foreign) = arrange_in_play(&mut machine, p2, &f.quester);
    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger: foreign, defender }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::InvalidObject { reason: "not a character you control in play", .. }
    ));

    // An exerted challenger cannot declare a challenge (CR 4.6.4.1).
    machine.state_mut().exert_object(challenger).expect("exert challenger");
    let rejected = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::CharacterNotAvailable { reason: "challenger is exerted" }
    ));
}

#[test]
fn a_drying_challenger_without_rush_cannot_challenge() {
    // CR 8.9.1 with CR 4.6.4.1: a character that dried this turn cannot
    // challenge; Rush overrides exactly this restriction.
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");
    machine.state_mut().objects.get_mut(&challenger).expect("object").drying = true;

    let rejected = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::CharacterNotAvailable { reason: "challenger is drying" }
    ));
}

// ----------------------------------------------------------------------
// Relational challenge prevention
// ----------------------------------------------------------------------

#[test]
fn a_low_cost_challenger_cannot_target_the_protected_source_but_can_challenge_elsewhere() {
    let (p1, p2) = player_ids();
    let protector = self_protecting_character("self-protector", 3);
    let high_cost =
        character("high-cost-challenger", "High Cost", "Challenger", 4, [3, 4, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(protector.clone());
    machine.state_mut().add_definition(high_cost.clone());
    let (_, low_cost) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, high_cost_id) = arrange_in_play(&mut machine, p1, &high_cost);
    let (_, protected) = arrange_in_play(&mut machine, p2, &protector);
    let (_, unprotected) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(protected).expect("exert protected");
    machine.state_mut().exert_object(unprotected).expect("exert unprotected");

    let rejected = rejection(
        machine.submit(TurnCommand::Challenge { challenger: low_cost, defender: protected }),
    );
    assert!(
        matches!(rejected.kind, RejectionKind::IllegalTarget { .. }),
        "the protected target rejects the low-cost challenger, got {:?}",
        rejected.kind
    );
    machine
        .submit(TurnCommand::Challenge { challenger: low_cost, defender: unprotected })
        .expect("the same challenger can choose an unprotected target");
    machine
        .submit(TurnCommand::Challenge { challenger: high_cost_id, defender: protected })
        .expect("a challenger above the printed-cost ceiling is not prevented");
}

#[test]
fn relational_protection_uses_the_source_controller_scope() {
    let (p1, p2) = player_ids();
    let protector = team_protecting_character("team-protector", 2);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(protector.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, protected) = arrange_in_play(&mut machine, p2, &f.weakling);
    let (_, outside_scope) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, source) = arrange_in_play(&mut machine, p2, &protector);

    assert!(
        machine
            .state()
            .relational_challenge_prevention_applies(challenger, protected)
            .expect("evaluate protected pair"),
        "the source controller's character is protected"
    );
    assert!(
        !machine
            .state()
            .relational_challenge_prevention_applies(challenger, outside_scope)
            .expect("evaluate out-of-scope pair"),
        "a character outside the source controller's scope is not protected by the query"
    );
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p2, Visibility::FaceUp)
        .expect("remove the source");
    assert!(
        !machine
            .state()
            .relational_challenge_prevention_applies(challenger, protected)
            .expect("evaluate after source leaves"),
        "the relational limiter ends when its source leaves play"
    );
}

#[test]
fn the_bodyguard_limiter_forces_an_able_exerted_bodyguard() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, bodyguard) = arrange_in_play(&mut machine, p2, &f.bodyguard);
    let (_, other) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(bodyguard).expect("exert bodyguard");
    machine.state_mut().exert_object(other).expect("exert other");

    // CR 8.3.3: an able exerted opposing Bodyguard must be challenged first.
    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender: other }));
    assert!(matches!(
        rejected.kind,
        RejectionKind::IllegalTarget { reason: "a Bodyguard character must be challenged if able" }
    ));

    // Challenging the Bodyguard itself is legal.
    machine
        .submit(TurnCommand::Challenge { challenger, defender: bodyguard })
        .expect("challenge the bodyguard");
}

#[test]
fn an_unreachable_evasive_bodyguard_does_not_redirect_the_challenge() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let mut flying_guard = f.bodyguard.clone();
    flying_guard.keywords.push(Keyword::Evasive);
    machine.state_mut().add_definition(flying_guard.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, guard) = arrange_in_play(&mut machine, p2, &flying_guard);
    let (_, other) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(guard).expect("exert guard");
    machine.state_mut().exert_object(other).expect("exert other");

    // CR 8.3.3 with CR 8.6.1: this challenger cannot challenge the Evasive
    // Bodyguard, so the Bodyguard cannot satisfy the limiter and the
    // ordinary exerted character is a legal target.
    machine
        .submit(TurnCommand::Challenge { challenger, defender: other })
        .expect("the unreachable Bodyguard does not redirect");
}

#[test]
fn damage_is_skipped_when_the_challenger_leaves_before_damage() {
    // CR 4.6.9: removing a participant before the damage step prevents the
    // whole challenge's damage, including against the survivor.
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let mut suicide = f.bully.clone();
    suicide.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new("self_destruct").expect("ability id")),
        trigger: TriggerExpr::ChallengeDeclared {
            participation: ChallengeDeclarationParticipation::Challenger,
        },
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::Banish {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    }))];
    machine.state_mut().add_definition(suicide.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &suicide);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve declaration trigger");

    assert!(
        !machine.state().events.log.iter().any(|event| event.kind == EventKind::DamageDealt),
        "no damage was dealt"
    );
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 0);
}

// ----------------------------------------------------------------------
// In-progress challenge conditions (Enchantress – Unexpected Judge)
// ----------------------------------------------------------------------

#[test]
fn a_defender_side_static_applies_only_while_the_challenge_is_in_progress() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    // Enchantress's shape: "While this character is being challenged, she
    // gets +2 {S}" — she is the defender of the challenge.
    let enchantress = challenge_conditional(
        "enchantress-judge",
        "Enchantress",
        [1, 9, 1],
        ChallengeRole::Defender,
        ModifierCharacteristic::Strength,
        2,
    );
    machine.state_mut().add_definition(enchantress.clone());
    let (_, defender) = arrange_in_play(&mut machine, p2, &enchantress);
    let challenger_def =
        character("plain-challenger", "Plain Challenger", "1", 2, [2, 9, 1], vec![]);
    machine.state_mut().add_definition(challenger_def.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &challenger_def);
    machine.state_mut().exert_object(defender).expect("exert defender");

    assert_eq!(
        machine
            .state()
            .effective_characteristic(
                defender,
                lorcana_core::expression::values::Characteristic::Strength
            )
            .expect("strength"),
        1,
        "no challenge is in progress, so the condition does not hold"
    );

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // The boost applied for this challenge's damage: the defender dealt
    // 1 + 2, and the window has since closed.
    assert_eq!(
        machine.state().objects.get(&challenger).expect("challenger").damage,
        3,
        "the defender-side boost applied during the challenge"
    );
    assert_eq!(
        machine
            .state()
            .effective_characteristic(
                defender,
                lorcana_core::expression::values::Characteristic::Strength
            )
            .expect("strength after"),
        1,
        "the boost ended with the challenge (CR 4.6.7)"
    );
}

#[test]
fn a_challenger_side_static_applies_while_challenging() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    let attacker = challenge_conditional(
        "bold-attacker",
        "Bold Attacker",
        [2, 9, 1],
        ChallengeRole::Challenger,
        ModifierCharacteristic::Strength,
        2,
    );
    machine.state_mut().add_definition(attacker.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &attacker);
    let defender_def = character("sturdy-defender", "Sturdy Defender", "1", 2, [0, 5, 1], vec![]);
    machine.state_mut().add_definition(defender_def.clone());
    let (_, defender) = arrange_in_play(&mut machine, p2, &defender_def);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    assert_eq!(
        machine.state().objects.get(&defender).expect("defender").damage,
        4,
        "the challenger-side boost applied while challenging"
    );
    assert_eq!(
        machine
            .state()
            .effective_characteristic(
                challenger,
                lorcana_core::expression::values::Characteristic::Strength
            )
            .expect("strength after"),
        2,
        "the boost ended with the challenge (CR 4.6.7)"
    );
}

#[test]
fn a_ready_defender_is_rejected_without_a_ready_characters_grant() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);

    // CR 4.6.4.2: the challenged character must be exerted; a ready
    // defender is an illegal target unless a grant waives the requirement
    // for this challenger. Locations are exempt (CR 4.6.8.2); characters
    // are not.
    let rejection = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(matches!(
        rejection.kind,
        RejectionKind::IllegalTarget { reason: "the challenged character must be exerted" }
    ));
}

// ----------------------------------------------------------------------
// Challenge-defender-conditioned strength (add-challenge-defender-condition)
// ----------------------------------------------------------------------

/// The Olympus-shaped action: "Your characters get +3 {S} while challenging
/// a location this turn." An effect-created modifier whose continuous amount
/// is conditional on `InChallengeWith` over a location query, with a
/// `ThisTurn` lifetime — lifetime and application are separate concerns.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn location_challenge_strength_action(id: &str) -> CardDefinition {
    let yours = CardSelection {
        query: CardQuery::new(Zone::Play, PlayerRef::You, KindFilter::Character),
        quantity: Quantity::AllMatching,
        chooser: Chooser::Controller,
        visibility: SelectionVisibility::Public,
        distinct_by: Distinctness::CardInstance,
    };
    action(
        id,
        "Olympus Would Be That Way",
        1,
        false,
        vec![EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(yours),
                bind: BindingId::new("yours").expect("binding"),
            },
            EffectExpr::ApplyModifier {
                target: ObjectRef::Binding(BindingId::new("yours").expect("binding")),
                characteristic: ModifierCharacteristic::Strength,
                amount: ValueTiming::Current(Box::new(ValueExpr::Conditional {
                    condition: ConditionExpr::Predicate(Predicate::InChallengeWith {
                        role: ChallengeRole::Challenger,
                        other: Box::new(CardQuery::new(
                            Zone::Play,
                            PlayerRef::Any,
                            KindFilter::Location,
                        )),
                    }),
                    then_value: Box::new(ValueExpr::Fixed(3)),
                    else_value: Box::new(ValueExpr::Fixed(0)),
                })),
                operation: ModifierOperation::Add,
                duration: Duration::ThisTurn,
                unless: None,
            },
        ])],
    )
}

/// A location whose willpower keeps the buffed hit under the banish
/// threshold, so the placed damage counters are observable.
fn tall_location(id: &str) -> CardDefinition {
    let mut definition = character(id, "Tall Haven", "1", 2, [0, 7, 1], vec![]);
    definition.kind =
        CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 7, lore: 1 };
    definition.inkable = false;
    definition
}

#[test]
fn a_strength_bonus_conditioned_on_challenging_a_location_applies_in_the_damage_step() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let olympus = location_challenge_strength_action("olympus-shaped");
    let haven_def = tall_location("tall-haven");
    let defender_def = character("sturdy-defender", "Sturdy Defender", "1", 2, [2, 9, 1], vec![]);
    machine.state_mut().add_definition(olympus.clone());
    machine.state_mut().add_definition(haven_def.clone());
    machine.state_mut().add_definition(defender_def.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, haven) = arrange_in_play(&mut machine, p2, &haven_def);
    let (_, defender) = arrange_in_play(&mut machine, p2, &defender_def);
    machine.state_mut().exert_object(defender).expect("exert defender");
    inkwell(&mut machine, p1, &f.filler.id, 1);

    let action_card = deal_to_hand(&mut machine, p1, &olympus.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the action");

    // CR 4.6.6.1: the damage step reads the challenger's current strength,
    // and the challenge window (CR 4.6.4-4.6.7) makes the condition hold.
    machine
        .submit(TurnCommand::Challenge { challenger, defender: haven })
        .expect("challenge the location");
    assert_eq!(
        machine.state().objects.get(&haven).expect("haven").damage,
        6,
        "the +3 applied while challenging the location"
    );
    assert_eq!(
        machine.state().objects.get(&challenger).expect("challenger").damage,
        0,
        "a location deals no challenge damage (CR 4.6.8)"
    );

    // The window closed with the challenge; a character defender matches no
    // location query, so the same modifier reads no bonus.
    machine.state_mut().ready_object(challenger).expect("ready the challenger");
    machine
        .submit(TurnCommand::Challenge { challenger, defender })
        .expect("challenge the character");
    assert_eq!(
        machine.state().objects.get(&defender).expect("defender").damage,
        3,
        "no bonus against a character defender"
    );
}

#[test]
fn a_location_challenge_strength_bonus_expires_with_its_turn() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let olympus = location_challenge_strength_action("olympus-shaped");
    let haven_def = tall_location("tall-haven");
    machine.state_mut().add_definition(olympus.clone());
    machine.state_mut().add_definition(haven_def.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, haven) = arrange_in_play(&mut machine, p2, &haven_def);
    inkwell(&mut machine, p1, &f.filler.id, 1);

    let action_card = deal_to_hand(&mut machine, p1, &olympus.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the action");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");

    // Turn 3: the ThisTurn modifier expired at the turn boundary (CR 3.4),
    // so the same location challenge reads the printed strength.
    machine
        .submit(TurnCommand::Challenge { challenger, defender: haven })
        .expect("challenge the location");
    assert_eq!(
        machine.state().objects.get(&haven).expect("haven").damage,
        3,
        "the bonus expired with its turn"
    );
}
