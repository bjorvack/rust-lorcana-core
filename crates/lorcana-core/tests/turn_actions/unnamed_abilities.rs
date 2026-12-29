//! Unnamed printed activated abilities: an empty printed name is a grant
//! payload (design D9) only when the same definition carries a static
//! grant referencing the ability. An unnamed ability no grant references
//! is the card's own printed ability — Sword in the Stone's shape — and
//! activates directly.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{arrange_in_play, character, inkwell, machine, player_ids, rejection};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ActivatedAbility, StaticAbility, StaticModifier, StaticTarget,
};
use lorcana_core::expression::cost::CostExpr;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::{
    CardQuery, Duration, KindFilter, PlayerRef, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::{RejectionKind, TurnCommand};

/// A Sword-in-the-Stone-shaped item: one unnamed activated ability with the
/// printed cost {{E}}, 2 {{I}}, and no grant on the definition.
fn sword_in_the_stone() -> CardDefinition {
    let mut def = character("test-sword", "Sword", "Stone", 1, [0, 0, 0], vec![]);
    def.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
        id: AbilityId::new("sharpen").expect("ability id"),
        name: Some(String::new()),
        text: Some("{{E}}, 2 {{I}} \u{2014} Gain 1 lore.".to_owned()),
        cost: CostExpr::All(vec![CostExpr::ExertSource, CostExpr::Ink(ValueExpr::Fixed(2))]),
        usage_policy: UsagePolicy::Unlimited,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        },
    }))];
    def
}

/// Cogsworth's shape: the same empty-named ability, but the definition
/// carries a static grant referencing it, so it is a grant payload only.
fn granted_payload_character() -> CardDefinition {
    let mut def = character("test-payload", "Payload", "Granter", 3, [2, 3, 1], vec![]);
    def.abilities = vec![
        AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("GRANT".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantAbility {
                target: StaticTarget::Query(Box::new(CardQuery {
                    keyword: Some(KeywordKind::Reckless),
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
                })),
                ability: AbilityId::new("payload_ability").expect("ability id"),
            },
        })),
        AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("payload_ability").expect("ability id"),
            name: Some(String::new()),
            text: Some("{{E}} \u{2014} Gain 1 lore.".to_owned()),
            cost: CostExpr::ExertSource,
            usage_policy: UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        })),
    ];
    def
}

#[test]
fn an_unnamed_ability_without_a_grant_activates_directly() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let sword = sword_in_the_stone();
    machine.state_mut().add_definition(sword.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &sword);

    machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("sharpen").expect("ability id"),
        })
        .expect("activate the unnamed ability");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the unnamed ability resolved its effect"
    );
    let ink_exerted = machine.state().resources.exerted_ink.len();
    assert_eq!(ink_exerted, 2, "the 2 {{I}} part of the printed cost was paid");
    assert!(
        !machine.state().objects.get(&object).expect("object").ready,
        "the {{E}} part of the printed cost exerted the item"
    );
}

#[test]
fn an_empty_named_ability_a_grant_references_stays_payload_only() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    let granter = granted_payload_character();
    machine.state_mut().add_definition(granter.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &granter);

    let rejection = rejection(machine.submit(TurnCommand::ActivateAbility {
        object,
        ability: AbilityId::new("payload_ability").expect("ability id"),
    }));
    assert!(
        matches!(rejection.kind, RejectionKind::AbilityUnknown { .. }),
        "an empty-named ability its own grant references is a grant payload, \
         not a directly activatable ability"
    );
}

#[test]
fn an_empty_named_ability_referenced_by_no_grant_is_never_payload() {
    // Both shapes in play: only the definition-level grant distinguishes
    // them, so the sword-like card stays directly activatable even while a
    // differently-shaped payload card sits beside it.
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let sword = sword_in_the_stone();
    let granter = granted_payload_character();
    machine.state_mut().add_definition(sword.clone());
    machine.state_mut().add_definition(granter);
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, sword_object) = arrange_in_play(&mut machine, p1, &sword);

    machine
        .submit(TurnCommand::ActivateAbility {
            object: sword_object,
            ability: AbilityId::new("sharpen").expect("ability id"),
        })
        .expect("the sword-shaped ability is not a grant payload");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the unnamed ability activated next to an unrelated grant payload"
    );
}
