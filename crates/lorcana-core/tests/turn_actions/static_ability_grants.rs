//! Continuous static ability grants: Cogsworth – Talking Clock's shape
//! ("Your characters with Reckless gain '{E} — Gain 1 lore'"). The granted
//! activated ability resolves from the granting card's definition at
//! activation time, so the bearer set tracks the board.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{arrange_in_play, character, machine, player_ids, rejection};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ActivatedAbility, StaticAbility, StaticModifier, StaticTarget,
};
use lorcana_core::expression::cost::CostExpr;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::{
    CardQuery, Duration, KindFilter, PlayerRef, ValueExpr, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::turn::{RejectionKind, TurnCommand};

/// Cogsworth's encoding shape: a static grant plus an empty-named
/// activated grant payload on the same definition.
fn cogsworth() -> CardDefinition {
    let mut def = character("test-cogsworth", "Cogsworth", "Talking Clock", 3, [1, 3, 1], vec![]);
    def.abilities = vec![
        AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("YOUR MOVE".to_owned()),
            text: Some(
                "Your characters with Reckless gain \u{201c}{E} \u{2014} Gain 1 lore.\u{201d}"
                    .to_owned(),
            ),
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantAbility {
                target: StaticTarget::Query(Box::new(CardQuery {
                    keyword: Some(lorcana_core::expression::keyword::KeywordKind::Reckless),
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
                ability: AbilityId::new("exert_gain_1_lore").expect("ability id"),
            },
        })),
        // The grant payload: an explicit id, an empty printed name.
        AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("exert_gain_1_lore").expect("ability id"),
            name: Some(String::new()),
            text: Some("{E} \u{2014} Gain 1 lore.".to_owned()),
            cost: CostExpr::ExertSource,
            usage_policy: lorcana_core::expression::values::UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        })),
    ];
    def
}

fn reckless_bearer() -> CardDefinition {
    let mut def = character("test-reckless-bearer", "Bearer", "Reckless", 2, [2, 3, 1], vec![]);
    def.keywords = vec![Keyword::Reckless];
    def
}

fn plain_bearer() -> CardDefinition {
    let mut def = character("test-plain-bearer", "Bearer", "Plain", 2, [2, 3, 1], vec![]);
    def.abilities.clear();
    def
}

#[test]
fn a_matching_bearer_activates_the_granted_ability() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let cogsworth_def = cogsworth();
    machine.state_mut().add_definition(cogsworth_def.clone());
    machine.state_mut().add_definition(reckless_bearer());
    let (_, _cogsworth) = arrange_in_play(&mut machine, p1, &cogsworth_def);
    let (_, bearer) = arrange_in_play(&mut machine, p1, &reckless_bearer());
    let _ = f;
    let _ = p2;

    machine
        .submit(TurnCommand::ActivateAbility {
            object: bearer,
            ability: AbilityId::new("exert_gain_1_lore").expect("ability id"),
        })
        .expect("activate the granted ability");

    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the granted effect resolved");
    assert!(
        !machine.state().objects.get(&bearer).expect("bearer").ready,
        "the exert cost was paid from the bearer"
    );
}

#[test]
fn a_non_bearer_cannot_activate_the_payload_directly() {
    // The granter itself has no Reckless, so it is not covered by its own
    // grant: the payload is not activatable there.
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    let cogsworth_def = cogsworth();
    machine.state_mut().add_definition(cogsworth_def.clone());
    let (_, cogsworth_object) = arrange_in_play(&mut machine, p1, &cogsworth_def);

    let cogsworth_rejection = rejection(machine.submit(TurnCommand::ActivateAbility {
        object: cogsworth_object,
        ability: AbilityId::new("exert_gain_1_lore").expect("ability id"),
    }));
    assert!(matches!(cogsworth_rejection.kind, RejectionKind::AbilityUnknown { .. }));

    // A plain character without Reckless is equally uncovered.
    machine.state_mut().add_definition(plain_bearer());
    let (_, plain) = arrange_in_play(&mut machine, p1, &plain_bearer());
    let plain_rejection = rejection(machine.submit(TurnCommand::ActivateAbility {
        object: plain,
        ability: AbilityId::new("exert_gain_1_lore").expect("ability id"),
    }));
    assert!(matches!(plain_rejection.kind, RejectionKind::AbilityUnknown { .. }));
}

#[test]
fn the_grant_ends_when_the_granter_leaves_play() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    let cogsworth_def = cogsworth();
    machine.state_mut().add_definition(cogsworth_def.clone());
    let (cogsworth_card, _) = arrange_in_play(&mut machine, p1, &cogsworth_def);
    machine.state_mut().add_definition(reckless_bearer());
    let (_, bearer) = arrange_in_play(&mut machine, p1, &reckless_bearer());

    // Remove the granter: the query-time grant has no source anymore.
    let granter_object = machine.state().object_for_instance(cogsworth_card).expect("object");
    machine
        .state_mut()
        .apply_command(&lorcana_core::state::events::Command::MoveObject {
            object_id: granter_object,
            destination: Zone::Discard,
            destination_owner: p1,
            visibility: lorcana_core::state::Visibility::FaceUp,
        })
        .expect("banish the granter");

    let rejection = rejection(machine.submit(TurnCommand::ActivateAbility {
        object: bearer,
        ability: AbilityId::new("exert_gain_1_lore").expect("ability id"),
    }));
    assert!(matches!(rejection.kind, RejectionKind::AbilityUnknown { .. }));
}
