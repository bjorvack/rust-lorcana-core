//! Static modifiers: source-aware targeting, continuous evaluation, and applied-modifier interaction.

use crate::support::{
    ally_static_character, arrange_in_play, captain_conditional_static, character,
    classified_character, cyclic_strength_static, deal_to_hand, hand_count_static, machine,
    play_query, player_ids, self_static_character, villain_count_static,
    willpower_counting_strength_static,
};
use lorcana_core::expression::ability::AbilityExpr;
use lorcana_core::expression::values::{Characteristic, Duration, PlayerRef, ValueExpr, Zone};
use lorcana_core::state::{AmountTiming, ApplicationMode, ModifierOperation, Visibility};
use lorcana_core::turn::TurnMachine;

// ----------------------------------------------------------------------
// Applied modifiers versus continuous statics
// ----------------------------------------------------------------------

#[test]
fn an_applied_modifier_keeps_its_resolution_target_set_while_continuous_statics_include_later_entrants(
) {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    let (p1, _p2) = player_ids();
    let continuous_source = character(
        "continuous-team-booster",
        "Team Booster",
        "Test",
        3,
        [2, 4, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Query(Box::new(play_query(PlayerRef::You))),
                characteristic: lorcana_core::expression::effects::ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(continuous_source.clone());
    let (_, applied_target) = arrange_in_play(&mut machine, p1, &f.bully);
    machine
        .state_mut()
        .add_modifier(
            applied_target,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(1),
            AmountTiming::ResolvedOnce,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            None,
            p1,
        )
        .expect("applied modifier");
    arrange_in_play(&mut machine, p1, &continuous_source);

    assert_eq!(
        machine
            .state()
            .effective_characteristic(applied_target, Characteristic::Strength)
            .expect("strength"),
        5,
        "the resolution-time target keeps its applied and continuous bonuses"
    );
    let (_, later) = arrange_in_play(&mut machine, p1, &f.weakling);
    assert_eq!(
        machine
            .state()
            .effective_characteristic(later, Characteristic::Strength)
            .expect("later strength"),
        3,
        "the later entrant receives the continuous static but not the resolution-captured modifier"
    );
    assert_eq!(
        machine.state().modifier_registry.characteristic.len(),
        1,
        "no new applied modifier was created"
    );
}

// ----------------------------------------------------------------------
// Task 2.1: source-aware static targeting
// ----------------------------------------------------------------------

#[test]
fn each_copy_of_a_self_static_modifies_only_itself() {
    let (p1, _p2) = player_ids();
    let pumped = self_static_character("pumped", "Pumped", [3, 4, 1], 2);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(pumped.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &pumped);
    let (_, second) = arrange_in_play(&mut machine, p1, &pumped);
    let (_, bystander) = arrange_in_play(&mut machine, p1, &f.weakling);

    // Each copy's own static applies to itself exactly once: printed 3 + 2.
    // A name-or-definition-shaped target would also match the other copy
    // and double the bonus (openspec source-aware static targets).
    for copy in [first, second] {
        assert_eq!(
            machine
                .state()
                .effective_characteristic(copy, Characteristic::Strength)
                .expect("strength"),
            5,
            "each copy modifies only itself"
        );
    }
    assert_eq!(
        machine
            .state()
            .effective_characteristic(bystander, Characteristic::Strength)
            .expect("strength"),
        2,
        "a different character is unaffected"
    );
}

#[test]
fn ally_query_statics_boost_other_copies_exactly_once() {
    let (p1, p2) = player_ids();
    let warlord = ally_static_character("warlord", "Warlord", [2, 3, 1], 1);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(warlord.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &warlord);
    let (_, second) = arrange_in_play(&mut machine, p1, &warlord);
    let (_, opponent_copy) = arrange_in_play(&mut machine, p2, &f.weakling);

    // Each copy is the other's "other character": printed 2 + 1 from the
    // other copy's static, and never boosted by its own.
    for copy in [first, second] {
        assert_eq!(
            machine
                .state()
                .effective_characteristic(copy, Characteristic::Strength)
                .expect("strength"),
            3,
            "one boost from the other copy, none from itself"
        );
    }
    assert_eq!(
        machine
            .state()
            .effective_characteristic(opponent_copy, Characteristic::Strength)
            .expect("strength"),
        2,
        "an opponent's character is outside the owner scope"
    );
}

#[test]
fn a_lone_ally_static_does_not_boost_itself() {
    let (p1, _p2) = player_ids();
    let warlord = ally_static_character("warlord", "Warlord", [2, 3, 1], 1);
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(warlord.clone());
    let (_, only) = arrange_in_play(&mut machine, p1, &warlord);

    assert_eq!(
        machine.state().effective_characteristic(only, Characteristic::Strength).expect("strength"),
        2,
        "the exclude clause keeps the source out of its own query"
    );
}

#[test]
fn a_static_ceases_when_its_source_leaves_play() {
    let (p1, _p2) = player_ids();
    let warlord = ally_static_character("warlord", "Warlord", [2, 3, 1], 1);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(warlord.clone());
    let (_, warlord_object) = arrange_in_play(&mut machine, p1, &warlord);
    let (_, ally) = arrange_in_play(&mut machine, p1, &f.weakling);

    assert_eq!(
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength"),
        3,
        "the ally is boosted while the source is in play"
    );

    machine
        .state_mut()
        .move_object(warlord_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish the source");
    assert_eq!(
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength"),
        2,
        "the boost ceases when the source leaves play"
    );
}

// ----------------------------------------------------------------------
// Task 2.2: continuous static evaluation — count-derived amounts and
// conditional application recalculate at query time, never by refresh
// ----------------------------------------------------------------------

#[test]
fn count_derived_amount_recalculates_immediately_with_hand_size() {
    let (p1, _p2) = player_ids();
    let jafar_like = hand_count_static("hand-counter", [0, 5, 2]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(jafar_like.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &jafar_like);
    let strength = |machine: &TurnMachine| {
        machine.state().effective_characteristic(object, Characteristic::Strength).expect("str")
    };

    // Setup deals an opening hand; clear it so the count is controlled.
    let opening: Vec<_> =
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
    for card in opening {
        machine
            .state_mut()
            .move_card(card, Zone::Discard, p1, Visibility::FaceUp, None)
            .expect("clear hand");
    }

    assert_eq!(strength(&machine), 0, "an empty hand contributes nothing");
    let dealt = deal_to_hand(&mut machine, p1, &f.filler.id, 3);
    assert_eq!(strength(&machine), 3, "the count applies immediately, without any refresh");
    machine
        .state_mut()
        .move_card(dealt[0], Zone::Discard, p1, Visibility::FaceUp, None)
        .expect("discard one");
    assert_eq!(strength(&machine), 2, "losing a card recalculates just as immediately");
}

#[test]
fn count_derived_amount_counts_matching_copies_and_drops_on_banish() {
    let (p1, p2) = player_ids();
    let hades_like = villain_count_static("villain-counter", [6, 7, 1]);
    let plain_villain =
        classified_character("plain-villain", "Plain Villain", [2, 2, 1], "Villain");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(hades_like.clone());
    machine.state_mut().add_definition(plain_villain.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &hades_like);
    let lore = |machine: &TurnMachine, object| {
        machine.state().effective_characteristic(object, Characteristic::Lore).expect("lore")
    };

    assert_eq!(lore(&machine, first), 1, "no other Villain in play yet");

    // A second copy of the same card is itself a Villain: the copies
    // count each other exactly once through the typed exclude, never
    // themselves.
    let (_, second) = arrange_in_play(&mut machine, p1, &hades_like);
    assert_eq!(lore(&machine, first), 2, "the second copy is another Villain");
    assert_eq!(lore(&machine, second), 2, "and it counts the first in turn");

    // An opponent's matching character is outside the owner scope.
    let (_, opposing) = arrange_in_play(&mut machine, p2, &plain_villain);
    assert_eq!(lore(&machine, first), 2, "an opponent's Villain does not count");

    // A controlled one counts, and the count drops the moment it leaves.
    let (_, friendly) = arrange_in_play(&mut machine, p1, &plain_villain);
    assert_eq!(lore(&machine, first), 3, "a friendly Villain joins the count");
    machine
        .state_mut()
        .move_object(friendly, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish fodder");
    assert_eq!(lore(&machine, first), 2, "the count recalculates without any refresh event");
    machine
        .state_mut()
        .move_object(opposing, Zone::Discard, p2, Visibility::FaceUp)
        .expect("clean up");
    let _ = &f;
}

#[test]
fn conditional_static_applies_only_while_its_condition_holds() {
    let (p1, p2) = player_ids();
    let starkey_like = captain_conditional_static("captain-fan", [5, 4, 1]);
    let captain = classified_character("plain-captain", "Plain Captain", [2, 2, 1], "Captain");
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(starkey_like.clone());
    machine.state_mut().add_definition(captain.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &starkey_like);
    let lore = |machine: &TurnMachine| {
        machine.state().effective_characteristic(object, Characteristic::Lore).expect("lore")
    };

    assert_eq!(lore(&machine), 1, "no Captain, no bonus");

    // An opponent's Captain does not satisfy a `You` condition.
    arrange_in_play(&mut machine, p2, &captain);
    assert_eq!(lore(&machine), 1, "an opponent's Captain is outside the owner scope");

    // Your own Captain turns the bonus on immediately, and losing the
    // Captain turns it off again — no refresh event involved.
    let (_, friendly) = arrange_in_play(&mut machine, p1, &captain);
    assert_eq!(lore(&machine), 2, "the condition applies the moment it holds");
    machine
        .state_mut()
        .move_object(friendly, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish captain");
    assert_eq!(lore(&machine), 1, "the bonus ceases the moment the condition fails");
}

#[test]
fn a_conditional_static_still_ceases_with_its_source() {
    let (p1, _p2) = player_ids();
    let starkey_like = captain_conditional_static("captain-fan", [5, 4, 1]);
    let captain = classified_character("plain-captain", "Plain Captain", [2, 2, 1], "Captain");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(starkey_like.clone());
    machine.state_mut().add_definition(captain.clone());
    arrange_in_play(&mut machine, p1, &captain);
    let (_, object) = arrange_in_play(&mut machine, p1, &starkey_like);
    assert_eq!(
        machine.state().effective_characteristic(object, Characteristic::Lore).expect("lore"),
        2,
        "setup: the condition holds"
    );
    machine
        .state_mut()
        .move_object(object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish source");
    // The source is gone; the query errors on the unknown object rather
    // than reading a stale value, and the captain is unaffected either way.
    assert!(!machine.state().objects.contains_key(&object));
    let _ = &f;
}

#[test]
fn stat_filtered_counts_evaluate_when_the_dependency_is_acyclic() {
    let (p1, _p2) = player_ids();
    let counter = willpower_counting_strength_static("toughness-counter", [1, 2, 1]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(counter.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &counter);
    // weakling is [2, 1, 1]: willpower 1 does not satisfy the filter.
    arrange_in_play(&mut machine, p1, &f.weakling);
    // bully is [3, 4, 1]: willpower 4 does.
    arrange_in_play(&mut machine, p1, &f.bully);
    let strength = machine
        .state()
        .effective_characteristic(object, Characteristic::Strength)
        .expect("strength");
    assert_eq!(strength, 2, "printed 1 plus one tough other character");
}

#[test]
fn a_cyclic_static_amount_fails_loudly_instead_of_recursing() {
    let (p1, _p2) = player_ids();
    let cyclic = cyclic_strength_static("ouroboros", [2, 3, 1]);
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(cyclic.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &cyclic);
    let result = machine.state().effective_characteristic(object, Characteristic::Strength);
    assert!(
        result.is_err(),
        "a cyclic static must fail loudly rather than recurse forever: {result:?}"
    );
}

// ----------------------------------------------------------------------
// Any-of static targets
// ----------------------------------------------------------------------

/// "Prince, Princess, King, or Queen characters get +1 {S}." (Grand Duke –
/// Advisor to the King's shape.) One named static, four classification
/// alternatives instead of four same-named statics.
#[test]
fn an_any_of_static_boosts_every_matching_classification_and_none_of_the_others() {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    use lorcana_core::expression::effects::ModifierOperation;
    use lorcana_core::expression::values::CardQuery;
    use lorcana_core::expression::values::KindFilter;
    use lorcana_core::schema::Classification;
    let (p1, _p2) = player_ids();
    let royal_query = |class: &str| CardQuery {
        keyword: None,
        zone: Zone::Play,
        owner: PlayerRef::You,
        card_type: KindFilter::Character,
        not_card_type: None,
        classifications: Some(vec![Classification::from_unchecked(class.to_owned())]),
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
    };
    let duke = character(
        "grand-duke-advisor",
        "Grand Duke",
        "Advisor to the King",
        3,
        [2, 3, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("ROYAL COUNSEL".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::AnyOf(vec![
                    royal_query("Prince"),
                    royal_query("Princess"),
                    royal_query("King"),
                    royal_query("Queen"),
                ]),
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))],
    );
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(duke.clone());
    let (_, _duke) = arrange_in_play(&mut machine, p1, &duke);
    let prince = classified_character("royal-prince", "Royal Prince", [2, 2, 1], "Prince");
    machine.state_mut().add_definition(prince.clone());
    let (_, prince_object) = arrange_in_play(&mut machine, p1, &prince);
    let queen = classified_character("royal-queen", "Royal Queen", [2, 2, 1], "Queen");
    machine.state_mut().add_definition(queen.clone());
    let (_, queen_object) = arrange_in_play(&mut machine, p1, &queen);
    let commoner = classified_character("royal-commoner", "Royal Commoner", [2, 2, 1], "Peasant");
    machine.state_mut().add_definition(commoner.clone());
    let (_, commoner_object) = arrange_in_play(&mut machine, p1, &commoner);

    for royal in [prince_object, queen_object] {
        assert_eq!(
            machine
                .state()
                .effective_characteristic(royal, Characteristic::Strength)
                .expect("strength"),
            3,
            "each matching classification gets exactly one boost"
        );
    }
    assert_eq!(
        machine
            .state()
            .effective_characteristic(commoner_object, Characteristic::Strength)
            .expect("strength"),
        2,
        "a character outside every alternative is unaffected"
    );
}
