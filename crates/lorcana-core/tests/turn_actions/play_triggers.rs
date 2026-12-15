//! Play-kind trigger predicates: whenever a player plays a card of a kind.

use crate::support::{
    action, arrange_in_play, character, deal_to_hand, filtered_play_triggered, gain_lore_trigger,
    inkwell, item, machine, pending_bag_entry, play_kind_watcher, player_ids, quested_trigger,
};
use lorcana_core::expression::ability::{AbilityExpr, AbilityId, TriggeredAbility};
use lorcana_core::expression::cost::{CostExpr, PlayOption, PlayOptionKind};
use lorcana_core::expression::effects::{EffectExpr, ObjectRef};
use lorcana_core::expression::values::{
    ComparisonOp, EventKind, KindFilter, NameFilter, NameMatchMode, PlayedCardFilter, PlayerRef,
    PrintedCostFilter, TriggerExpr, UsagePolicy, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::schema::Classification;
use lorcana_core::turn::TurnCommand;

// ----------------------------------------------------------------------
// Play-kind trigger predicates: whenever a player plays a card of a kind
// ----------------------------------------------------------------------

#[test]
fn play_kind_triggers_queue_and_resolve_for_matching_plays() {
    let (p1, _p2) = player_ids();
    let cadet = character("cadet-plain", "Cadet", "Plain", 1, [2, 2, 1], vec![]);
    let trinket = item("trinket-plain", "Plain Trinket", 1);
    let trick = action("trick-quick", "Quick Trick", 1, false, vec![]);
    let melody = action("melody-plain", "Plain Melody", 1, true, vec![]);
    // Songs are actions (CR 5.4), so an action-scoped watcher also matches
    // a sung play; the song filter narrows to songs only.
    let cases: [(KindFilter, &CardDefinition); 5] = [
        (KindFilter::Character, &cadet),
        (KindFilter::Item, &trinket),
        (KindFilter::Action, &trick),
        (KindFilter::Action, &melody),
        (KindFilter::Song, &melody),
    ];
    for (kind, played) in cases {
        let watcher = play_kind_watcher("watcher-vigilant", kind, PlayerRef::You, 1);
        let (mut machine, f) = machine();
        machine.state_mut().add_definition(watcher.clone());
        machine.state_mut().add_definition(played.clone());
        arrange_in_play(&mut machine, p1, &watcher);
        inkwell(&mut machine, p1, &f.filler.id, 2);
        let card = deal_to_hand(&mut machine, p1, &played.id, 1).remove(0);

        machine
            .submit(TurnCommand::PlayCard {
                card,
                option: None,
                shift_target: None,
                enter_exerted: false,
            })
            .expect("play");

        assert_eq!(
            machine.state().lore_of(p1).expect("lore"),
            0,
            "{kind:?}: the trigger waits in the bag instead of resolving inline"
        );
        machine.submit_bag_ability(pending_bag_entry(&machine)).unwrap_or_else(|error| {
            panic!("{kind:?}: the matching play queued a trigger: {error}")
        });
        assert_eq!(
            machine.state().lore_of(p1).expect("lore"),
            1,
            "{kind:?}: the trigger resolved through the bag"
        );
        assert!(
            machine.state().zones.bag_is_empty(p1).expect("bag"),
            "{kind:?}: exactly one trigger queued"
        );
    }
}

#[test]
fn play_kind_trigger_ignores_nonmatching_plays() {
    let (p1, _p2) = player_ids();
    let watcher = play_kind_watcher("watcher-vigilant", KindFilter::Character, PlayerRef::You, 1);
    let trinket = item("trinket-plain", "Plain Trinket", 1);
    let trick = action("trick-quick", "Quick Trick", 1, false, vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(trinket.clone());
    machine.state_mut().add_definition(trick.clone());
    arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let trinket_card = deal_to_hand(&mut machine, p1, &trinket.id, 1).remove(0);
    let trick_card = deal_to_hand(&mut machine, p1, &trick.id, 1).remove(0);

    for card in [trinket_card, trick_card] {
        machine
            .submit(TurnCommand::PlayCard {
                card,
                option: None,
                shift_target: None,
                enter_exerted: false,
            })
            .expect("play");
        assert!(
            machine.pending_choice().is_none(),
            "a nonmatching play never queues the character watcher"
        );
    }

    // Both plays really committed, so the negative result is not vacuous:
    // the item is in play, the action is in the discard, and the event log
    // records both plays.
    assert!(machine.state().object_for_instance(trinket_card).is_some(), "the item entered play");
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p1)
            .expect("discard")
            .contains(&trick_card),
        "the action reached the discard"
    );
    let plays = machine
        .state()
        .events
        .log
        .iter()
        .filter(|event| event.kind == EventKind::PlayedCard)
        .count();
    assert_eq!(plays, 2, "both nonmatching plays committed play events");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
}

#[test]
fn play_kind_trigger_scopes_matching_to_the_configured_player() {
    let (p1, p2) = player_ids();
    // Two watchers disagree only in actor scope and lore amount, so the
    // gained lore identifies exactly which of them triggered.
    let you_watcher = play_kind_watcher("watcher-strict", KindFilter::Character, PlayerRef::You, 1);
    let any_watcher = play_kind_watcher("watcher-open", KindFilter::Character, PlayerRef::Any, 2);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(you_watcher.clone());
    machine.state_mut().add_definition(any_watcher.clone());
    arrange_in_play(&mut machine, p1, &you_watcher);
    arrange_in_play(&mut machine, p1, &any_watcher);
    inkwell(&mut machine, p2, &f.filler.id, 1);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    let card = deal_to_hand(&mut machine, p2, &f.quester.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("opponent plays a character");

    // The opponent's play matches only the any-player watcher: 2 lore, not
    // 1 (only the you-watcher) and not 3 (both).
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        2,
        "only the any-player watcher triggered on the opponent's play"
    );
    assert!(
        machine.state().zones.bag_is_empty(p1).expect("bag"),
        "exactly one trigger queued for the opponent's play"
    );

    // The controller's own play matches both scopes.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn");
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let own = deal_to_hand(&mut machine, p1, &f.quester.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: own,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play own character");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve first");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve second");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        5,
        "the controller's own play matched both the you-scoped and any-scoped watchers"
    );
}

#[test]
fn play_trigger_filters_match_printed_name_classification_and_cost() {
    let empty = PlayedCardFilter { classifications: None, name: None, cost: None };
    let anna = character("anna-test", "Anna", "Test", 1, [1, 2, 1], vec![]);
    let elsa = character("elsa-test", "Elsa", "Test", 1, [1, 2, 1], vec![]);
    let name_filter = PlayedCardFilter {
        name: Some(NameFilter { name: "Anna".into(), mode: NameMatchMode::PrintedName }),
        ..empty.clone()
    };
    assert!(
        filtered_play_triggered(&anna, name_filter.clone(), None),
        "Anna matches the name filter"
    );
    assert!(
        !filtered_play_triggered(&elsa, name_filter, None),
        "Elsa does not match the Anna filter"
    );

    let mut hero = character("hero-test", "Hero", "Test", 1, [1, 2, 1], vec![]);
    hero.classifications = vec![Classification::from_unchecked("Hero".into())];
    let classification_filter = PlayedCardFilter {
        classifications: Some(vec![Classification::from_unchecked("Hero".into())]),
        ..empty.clone()
    };
    assert!(
        filtered_play_triggered(&hero, classification_filter.clone(), None),
        "a Hero matches the classification filter"
    );
    assert!(
        !filtered_play_triggered(&elsa, classification_filter, None),
        "a character without Hero does not match"
    );

    let cheap = character("cheap-test", "Cheap", "Test", 2, [1, 2, 1], vec![]);
    let costly = character("costly-test", "Costly", "Test", 3, [1, 2, 1], vec![]);
    let cost_filter = PlayedCardFilter {
        cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 2 }),
        ..empty
    };
    assert!(
        filtered_play_triggered(&cheap, cost_filter.clone(), None),
        "cost 2 matches the ceiling"
    );
    assert!(!filtered_play_triggered(&costly, cost_filter, None), "cost 3 exceeds the ceiling");
}

#[test]
fn play_trigger_cost_filter_ignores_free_payment() {
    let mut costly = character("costly-free", "Costly", "Test", 3, [1, 2, 1], vec![]);
    costly.play_options = vec![PlayOption { kind: PlayOptionKind::Free, cost: CostExpr::None }];
    let filter = PlayedCardFilter {
        classifications: None,
        name: None,
        cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 2 }),
    };
    assert!(
        !filtered_play_triggered(&costly, filter, Some(1)),
        "playing a cost-3 character for free does not make its printed cost 2 or less"
    );
}

#[test]
fn triggering_card_reference_targets_the_played_character() {
    let (p1, _p2) = player_ids();
    let watcher = character(
        "watcher-exerting",
        "Watcher",
        "Exerting",
        2,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("exert_triggering").expect("ability id")),
            trigger: TriggerExpr::CardPlayed {
                kind: KindFilter::Character,
                player: PlayerRef::You,
                filter: None,
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Exert { target: ObjectRef::TriggeringCard, bind: None },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    let cadet = character("cadet-target", "Cadet", "Target", 1, [1, 2, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(cadet.clone());
    let (_, watcher_object) = arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &cadet.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    let object = machine.state().object_for_instance(card).expect("played object");
    assert!(
        !machine.state().objects.get(&object).expect("object").ready,
        "the triggering played character was exerted"
    );
    assert!(
        machine.state().objects.get(&watcher_object).expect("watcher").ready,
        "the watcher itself was not exerted"
    );
}

#[test]
fn independent_trigger_clauses_share_one_effect_and_fire_separately() {
    let (p1, _p2) = player_ids();
    let abilities = vec![
        gain_lore_trigger("played_shared", TriggerExpr::ThisCardPlayed),
        quested_trigger("quested_shared"),
    ];
    let dual = character("dual-trigger", "Dual", "Trigger", 1, [2, 2, 1], abilities);

    let (mut quest_machine, _f) = machine();

    // The play clause fires when the card is played.
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(dual.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &dual.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve play trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the play clause resolved");
    assert!(
        machine.state().zones.bag_is_empty(p1).expect("bag"),
        "the quest clause did not also fire"
    );

    // The quest clause fires independently for the same ability pairing.
    quest_machine.state_mut().add_definition(dual.clone());
    let (_, object) = arrange_in_play(&mut quest_machine, p1, &dual);
    quest_machine.submit(TurnCommand::Quest { object }).expect("quest");
    quest_machine
        .submit_bag_ability(pending_bag_entry(&quest_machine))
        .expect("resolve quest trigger");
    assert_eq!(
        quest_machine.state().lore_of(p1).expect("lore"),
        2,
        "quest lore plus the shared effect proves the quest clause fired"
    );
}
