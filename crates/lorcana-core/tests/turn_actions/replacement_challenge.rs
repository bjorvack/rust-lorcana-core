//! Challenge-damage replacement: "Whenever one of your other characters
//! would be dealt damage, put that many damage counters on this character
//! instead" must fire for challenge damage (beast-selfless-protector's
//! shape), not only for resolver-proposed effect damage.

use crate::support::{arrange_in_play, character, machine, player_ids};
use lorcana_core::expression::effects::{AmountSpec, EffectExpr, ObjectRef, ObjectTarget};
use lorcana_core::expression::values::{
    CardQuery, ConditionExpr, Duration, EventKind, KindFilter, PlayerRef, Predicate, ValueExpr,
    Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::TurnCommand;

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
    }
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
