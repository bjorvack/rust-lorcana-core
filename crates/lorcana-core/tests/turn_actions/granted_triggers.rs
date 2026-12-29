//! Granted complete-ability triggers: a grant's payload travels on the
//! bearer's ability instance, the bearer is the trigger's source, and the
//! grant dies with its anchor effect (CR 6.1.13 grant lifetime).

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{
    arrange_in_play, character, machine, pending_bag_entry, player_ids,
    return_triggering_card_trigger,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility,
};
use lorcana_core::expression::effects::{EffectExpr, ObjectRef};
use lorcana_core::expression::values::{
    CardQuery, CardSelection, ChallengeParticipation, Chooser, Distinctness, Duration, KindFilter,
    PlayerRef, Quantity, ReferenceExpr, SelectionVisibility, TriggerExpr, UsagePolicy, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::TurnCommand;

/// "Whenever this character quests, your characters gain 'WHEN THIS
/// CHARACTER IS BANISHED IN A CHALLENGE, RETURN THIS CARD TO YOUR HAND'."
/// (Fairy Godmother – Mystic Armorer's shape.) The grant duration is
/// parameterized so tests can exercise both a this-turn grant and one that
/// survives the turn boundary.
fn quest_granter(duration: Duration) -> CardDefinition {
    let granted = AbilityId::new("return_on_challenge_banish").expect("ability id");
    character(
        "armorer-granter",
        "Test Armorer",
        "Granter",
        5,
        [0, 4, 1],
        vec![
            // The shared banish trigger, defined on the granting card so the
            // grant can resolve its payload from the definition.
            return_triggering_card_trigger(
                "return_on_challenge_banish",
                TriggerExpr::CharacterBanishedInChallenge {
                    participation: ChallengeParticipation::Victim,
                    filter: None,
                },
            ),
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: Some(AbilityId::new("forget_the_coach").expect("ability id")),
                trigger: TriggerExpr::CharacterQuested {
                    card: Some(Box::new(ReferenceExpr::ThisCard)),
                    player: None,
                },
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: EffectExpr::GrantAbility {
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
                        quantity: Quantity::Exactly(2),
                        chooser: Chooser::default(),
                        visibility: SelectionVisibility::default(),
                        distinct_by: Distinctness::default(),
                    })),
                    ability: granted,
                    duration,
                },
                usage_policy: UsagePolicy::Unlimited,
            })),
        ],
    )
}

/// A big opposing challenger: 4 strength banishes a 2-willpower defender
/// and 5 willpower survives the reply.
fn slayer() -> CardDefinition {
    character("test-slayer", "Test Slayer", "Slayer", 3, [4, 5, 1], vec![])
}

/// A plain bearer with no printed abilities; everything it does with the
/// banish trigger comes from the grant.
fn bearer() -> CardDefinition {
    character("test-bearer", "Test Bearer", "Bearer", 2, [0, 2, 1], vec![])
}

/// Quests the granter and resolves the queued grant to both characters,
/// answering the inline "your characters" selection with both cards.
fn grant_to_both(
    machine: &mut lorcana_core::turn::TurnMachine,
    granter: lorcana_core::state::ObjectInstanceId,
    granter_card: lorcana_core::state::CardInstanceId,
    bearer_card: lorcana_core::state::CardInstanceId,
) {
    use lorcana_core::expression::ability::AbilityId;
    machine.submit(TurnCommand::Quest { object: granter }).expect("granter quests");
    machine.submit_bag_ability(pending_bag_entry(machine)).expect("resolve the grant");
    machine.submit_cards(&[granter_card, bearer_card]).expect("choose both characters");
    let state = machine.state();
    let granted_id = AbilityId::new("return_on_challenge_banish").expect("ability id");
    assert!(
        state
            .ability_instances
            .values()
            .any(|instance| { instance.ability_id == granted_id && instance.granted.is_some() }),
        "the grant created ability instances carrying the payload"
    );
}

#[test]
fn a_granted_banish_trigger_returns_the_bearer_to_hand() {
    let (p1, p2) = player_ids();
    let granter_def = quest_granter(Duration::ThisTurn);
    let slayer_def = slayer();
    let bearer_def = bearer();
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(granter_def.clone());
    machine.state_mut().add_definition(slayer_def.clone());
    machine.state_mut().add_definition(bearer_def.clone());
    let (granter_card, granter) = arrange_in_play(&mut machine, p1, &granter_def);
    let (bearer_card, bearer) = arrange_in_play(&mut machine, p1, &bearer_def);
    let (_, slayer) = arrange_in_play(&mut machine, p2, &slayer_def);

    grant_to_both(&mut machine, granter, granter_card, bearer_card);

    // The bearer challenges into something bigger and is banished; its
    // granted trigger fires from the banished scan even though the bearer
    // already left play (CR 1.8.2 leaves-play checks).
    machine.state_mut().exert_object(slayer).expect("exert the defender");
    machine
        .submit(TurnCommand::Challenge { challenger: bearer, defender: slayer })
        .expect("challenge");
    assert!(!machine.state().objects.contains_key(&bearer), "the bearer was banished");

    machine
        .submit_bag_ability(pending_bag_entry(&machine))
        .expect("resolve the granted return trigger");
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&bearer_card),
        "the granted trigger returned the bearer's card to hand"
    );
}

#[test]
fn the_grant_expires_with_its_duration() {
    let (p1, p2) = player_ids();
    let granter_def = quest_granter(Duration::ThisTurn);
    let slayer_def = slayer();
    let bearer_def = bearer();
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(granter_def.clone());
    machine.state_mut().add_definition(slayer_def.clone());
    machine.state_mut().add_definition(bearer_def.clone());
    let (granter_card, granter) = arrange_in_play(&mut machine, p1, &granter_def);
    let (bearer_card, bearer) = arrange_in_play(&mut machine, p1, &bearer_def);
    let (_, slayer) = arrange_in_play(&mut machine, p2, &slayer_def);

    grant_to_both(&mut machine, granter, granter_card, bearer_card);

    // The grant lasts this turn. After the boundary the granted instances
    // are swept with their anchor effect, so a banishment next turn does
    // not return the bearer.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end the grant turn");
    machine.state_mut().exert_object(bearer).expect("exert the defender");
    machine
        .submit(TurnCommand::Challenge { challenger: slayer, defender: bearer })
        .expect("challenge");
    assert!(!machine.state().objects.contains_key(&bearer), "the bearer was banished");
    assert!(machine.pending_choice().is_none(), "the expired grant queues no trigger");
    assert!(
        !machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&bearer_card),
        "the bearer stays banished"
    );
}

#[test]
fn a_granted_copy_of_a_printed_ability_does_not_double_fire() {
    let (p1, p2) = player_ids();
    // An indefinite grant survives the turn boundary, so the granter can be
    // challenged and banished on the opponent's turn while still carrying
    // the granted copy.
    let granter_def = quest_granter(Duration::IndefiniteWhileSourceInPlay);
    let slayer_def = slayer();
    let bearer_def = bearer();
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(granter_def.clone());
    machine.state_mut().add_definition(slayer_def.clone());
    machine.state_mut().add_definition(bearer_def.clone());
    let (granter_card, granter) = arrange_in_play(&mut machine, p1, &granter_def);
    let (bearer_card, _bearer) = arrange_in_play(&mut machine, p1, &bearer_def);
    let (_, slayer) = arrange_in_play(&mut machine, p2, &slayer_def);

    grant_to_both(&mut machine, granter, granter_card, bearer_card);

    // The granter granted the shared trigger to itself too. When it is
    // banished on the opponent's turn, the printed copy fires and the
    // granted copy stays shadowed: exactly one trigger resolves.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end the grant turn");
    machine
        .submit(TurnCommand::Challenge { challenger: slayer, defender: granter })
        .expect("challenge the granter");
    assert!(!machine.state().objects.contains_key(&granter), "the granter was banished");
    machine
        .submit_bag_ability(pending_bag_entry(&machine))
        .expect("resolve the single return trigger");
    assert!(
        machine.pending_choice().is_none(),
        "the printed copy shadowed the granted copy: no second trigger"
    );
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&granter_card),
        "the granter's card returned to hand exactly once"
    );
}
