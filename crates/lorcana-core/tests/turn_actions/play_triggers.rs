//! Play-kind trigger predicates: whenever a player plays a card of a kind.

use crate::support::{
    action, arrange_in_play, character, deal_to_hand, filtered_play_triggered, gain_lore_trigger,
    inkwell, item, machine, pending_bag_entry, play_kind_watcher, player_ids, quested_trigger,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility,
};
use lorcana_core::expression::cost::{
    CostExpr, PlayOption, PlayOptionKind, ShiftTargetRequirement,
};
use lorcana_core::expression::effects::{EffectExpr, ObjectRef};
use lorcana_core::expression::values::{
    Characteristic, ComparisonOp, ConditionExpr, EventKind, KindFilter, NameFilter, NameMatchMode,
    PlayOptionFilter, PlayedCardFilter, PlayedCardSource, PlayerRef, Predicate, PrintedCostFilter,
    StatFilter, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::expression::Keyword;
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
    let empty = PlayedCardFilter {
        source: PlayedCardSource::Any,
        classifications: None,
        name: None,
        cost: None,
        stat: None,
        play: None,
    };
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
        source: PlayedCardSource::Any,
        classifications: None,
        name: None,
        cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 2 }),
        stat: None,
        play: None,
    };
    assert!(
        !filtered_play_triggered(&costly, filter, Some(1)),
        "playing a cost-3 character for free does not make its printed cost 2 or less"
    );
}

#[test]
fn play_trigger_stat_filter_reads_the_played_cards_printed_strength() {
    let empty = PlayedCardFilter {
        source: PlayedCardSource::Any,
        classifications: None,
        name: None,
        cost: None,
        stat: None,
        play: None,
    };
    let strong = character("strong-test", "Strong", "Test", 1, [4, 2, 1], vec![]);
    let weak = character("weak-test", "Weak", "Test", 1, [3, 2, 1], vec![]);
    // "Whenever you play a character with 4 {{S}} or more": the printed
    // definition strength gates the trigger, not the live value.
    let filter = PlayedCardFilter {
        stat: Some(StatFilter {
            characteristic: Characteristic::Strength,
            op: ComparisonOp::GreaterOrEqual,
            value: Box::new(ValueExpr::Fixed(4)),
        }),
        ..empty
    };
    assert!(
        filtered_play_triggered(&strong, filter.clone(), None),
        "a 4 {{S}} play satisfies the strength floor"
    );
    assert!(
        !filtered_play_triggered(&weak, filter, None),
        "a 3 {{S}} play does not satisfy the strength floor"
    );
}

#[test]
fn play_trigger_stat_filter_composes_with_kind_and_classification_filters() {
    let mut floodborn_strong =
        character("floodborn-strong", "Floodborn Strong", "Test", 1, [4, 2, 1], vec![]);
    floodborn_strong.classifications = vec![Classification::from_unchecked("Floodborn".into())];
    let mut plain_strong = character("plain-strong", "Plain Strong", "Test", 1, [5, 2, 1], vec![]);
    plain_strong.classifications = vec![Classification::from_unchecked("Ally".into())];
    // Kind comes from the trigger (a character watcher), the classification
    // and the stat from the filter: all three must hold at once.
    let filter = PlayedCardFilter {
        source: PlayedCardSource::Any,
        classifications: Some(vec![Classification::from_unchecked("Floodborn".into())]),
        name: None,
        cost: None,
        stat: Some(StatFilter {
            characteristic: Characteristic::Strength,
            op: ComparisonOp::GreaterOrEqual,
            value: Box::new(ValueExpr::Fixed(4)),
        }),
        play: None,
    };
    assert!(
        filtered_play_triggered(&floodborn_strong, filter.clone(), None),
        "a Floodborn 4 {{S}} character satisfies every filter at once"
    );
    assert!(
        !filtered_play_triggered(&plain_strong, filter, None),
        "a strong character without Floodborn does not match the composed filter"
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
            condition_timing: ConditionTiming::AtTrigger,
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

// ----------------------------------------------------------------------
// Play-option provenance: "if you used Shift to play them"
// ----------------------------------------------------------------------

/// A Shift pair like Basil's: both cards share the printed name, the grown
/// one shifts onto the young one, and both carry the Floodborn
/// classification.
fn squeak_pair(grown_abilities: Vec<AbilityExpr>) -> (CardDefinition, CardDefinition) {
    let mut young = character("squeak-young", "Squeak", "Young", 1, [1, 2, 1], vec![]);
    let mut grown = character("squeak-grown", "Squeak", "Grown", 2, [2, 3, 1], grown_abilities);
    let floodborn = Classification::from_unchecked("Floodborn".to_owned());
    young.classifications = vec![floodborn.clone()];
    grown.classifications = vec![floodborn];
    grown.play_options = vec![PlayOption {
        kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
        cost: CostExpr::Ink(ValueExpr::Fixed(1)),
    }];
    grown.keywords = vec![Keyword::Shift {
        cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(1))),
        target_requirement: ShiftTargetRequirement::SameName,
    }];
    (young, grown)
}

/// A Bucky-style watcher: "Whenever you play a Floodborn character, if you
/// used Shift to play them, ..." — the classification and the Shift play
/// option both gate the trigger.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn shift_floodborn_watcher() -> CardDefinition {
    character(
        "watcher-shift",
        "Watcher",
        "Shift",
        2,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("squeak_lore").expect("ability id")),
            trigger: TriggerExpr::CardPlayed {
                kind: KindFilter::Character,
                player: PlayerRef::You,
                filter: Some(PlayedCardFilter {
                    source: PlayedCardSource::Any,
                    classifications: Some(vec![Classification::from_unchecked(
                        "Floodborn".to_owned(),
                    )]),
                    name: None,
                    cost: None,
                    stat: None,
                    play: Some(PlayOptionFilter::Shift),
                }),
            },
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
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    )
}

#[test]
fn a_shift_play_filter_matches_a_shift_entry_and_not_a_base_play() {
    let (p1, _p2) = player_ids();
    let (young, grown) = squeak_pair(vec![]);
    let watcher = shift_floodborn_watcher();

    // The Shift entry fires: the young character is played normally first,
    // then the grown one shifts onto it.
    let (mut shift_machine, shift_f) = machine();
    shift_machine.state_mut().add_definition(watcher.clone());
    shift_machine.state_mut().add_definition(young.clone());
    shift_machine.state_mut().add_definition(grown.clone());
    arrange_in_play(&mut shift_machine, p1, &watcher);
    inkwell(&mut shift_machine, p1, &shift_f.filler.id, 4);
    let young_card = deal_to_hand(&mut shift_machine, p1, &young.id, 1).remove(0);
    shift_machine
        .submit(TurnCommand::PlayCard {
            card: young_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the young character");
    let stack = shift_machine.state().object_for_instance(young_card).expect("young object");
    let grown_card = deal_to_hand(&mut shift_machine, p1, &grown.id, 1).remove(0);
    shift_machine
        .submit(TurnCommand::PlayCard {
            card: grown_card,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
        .expect("shift the grown character");
    let shift_event = shift_machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| {
            event.kind == EventKind::PlayedCard && event.affected_cards.contains(&grown_card)
        })
        .expect("shift play event");
    assert!(
        matches!(shift_event.play_option, Some(PlayOptionKind::Shift { .. })),
        "the shift play records its play option"
    );
    shift_machine
        .submit_bag_ability(pending_bag_entry(&shift_machine))
        .expect("resolve shift trigger");
    assert_eq!(
        shift_machine.state().lore_of(p1).expect("lore"),
        1,
        "the Shift entry matched the watcher"
    );
    assert!(
        shift_machine.state().zones.bag_is_empty(p1).expect("bag"),
        "exactly one trigger queued for the shift play"
    );

    // The base play of the same Floodborn character does not fire: the
    // young play above already proved the Normal option records too.
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(grown.clone());
    arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let grown_card = deal_to_hand(&mut machine, p1, &grown.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the grown character normally");
    let normal_event = machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| {
            event.kind == EventKind::PlayedCard && event.affected_cards.contains(&grown_card)
        })
        .expect("base play event");
    assert!(matches!(normal_event.play_option, Some(PlayOptionKind::Normal)));
    assert!(machine.pending_choice().is_none(), "the base play does not satisfy the Shift filter");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
}

#[test]
fn a_this_card_played_condition_holds_only_for_the_shift_entry() {
    let (p1, _p2) = player_ids();
    // Basil – Great Mouse Detective: "If you used Shift to play this
    // character, you may draw 2 cards when he enters play."
    let basil_trigger = AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new("shift_draw").expect("ability id")),
        trigger: TriggerExpr::ThisCardPlayed,
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: Some(ConditionExpr::Predicate(Predicate::PlayedVia(PlayOptionFilter::Shift))),
        condition_timing: ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(2)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    }));
    let (young, grown) = squeak_pair(vec![basil_trigger]);

    // The Shift entry satisfies the condition.
    let (mut shift_machine, shift_f) = machine();
    shift_machine.state_mut().add_definition(young.clone());
    shift_machine.state_mut().add_definition(grown.clone());
    inkwell(&mut shift_machine, p1, &shift_f.filler.id, 4);
    let young_card = deal_to_hand(&mut shift_machine, p1, &young.id, 1).remove(0);
    shift_machine
        .submit(TurnCommand::PlayCard {
            card: young_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the young character");
    let stack = shift_machine.state().object_for_instance(young_card).expect("young object");
    let grown_card = deal_to_hand(&mut shift_machine, p1, &grown.id, 1).remove(0);
    shift_machine
        .submit(TurnCommand::PlayCard {
            card: grown_card,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
        .expect("shift the grown character");
    shift_machine
        .submit_bag_ability(pending_bag_entry(&shift_machine))
        .expect("resolve shift trigger");
    assert_eq!(
        shift_machine.state().lore_of(p1).expect("lore"),
        2,
        "the character's own Shift entry satisfied PlayedVia(Shift)"
    );

    // The base play of the same character does not: the trigger matched
    // but the condition failed at trigger time.
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(grown.clone());
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let grown_card = deal_to_hand(&mut machine, p1, &grown.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the grown character normally");
    assert!(
        machine.pending_choice().is_none(),
        "a base play does not satisfy the PlayedVia(Shift) condition"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
}

#[test]
fn a_played_via_filter_distinguishes_sung_plays() {
    let (p1, _p2) = player_ids();
    let mut melody = action("melody-sung", "Melody", 1, true, vec![]);
    melody.play_options = vec![PlayOption { kind: PlayOptionKind::Sing, cost: CostExpr::None }];

    // (filter, whether the sung play fires the watcher)
    for (play, should_fire) in [(PlayOptionFilter::Sing, true), (PlayOptionFilter::Shift, false)] {
        let watcher = character(
            "watcher-song",
            "Watcher",
            "Song",
            2,
            [2, 3, 1],
            vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: Some(AbilityId::new("song_play_lore").expect("ability id")),
                trigger: TriggerExpr::CardPlayed {
                    kind: KindFilter::Song,
                    player: PlayerRef::You,
                    filter: Some(PlayedCardFilter {
                        source: PlayedCardSource::Any,
                        classifications: None,
                        name: None,
                        cost: None,
                        stat: None,
                        play: Some(play),
                    }),
                },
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
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                usage_policy: UsagePolicy::Unlimited,
            }))],
        );
        let (mut machine, f) = machine();
        machine.state_mut().add_definition(watcher.clone());
        machine.state_mut().add_definition(melody.clone());
        arrange_in_play(&mut machine, p1, &watcher);
        // A ready, dry character with sufficient cost sings the song
        // (CR 5.4.4.2).
        arrange_in_play(&mut machine, p1, &f.singer);
        let song_card = deal_to_hand(&mut machine, p1, &melody.id, 1).remove(0);
        machine
            .submit(TurnCommand::PlayCard {
                card: song_card,
                option: Some(1),
                shift_target: None,
                enter_exerted: false,
            })
            .expect("sing the song");
        let sung_event = machine
            .state()
            .events
            .log
            .iter()
            .rev()
            .find(|event| {
                event.kind == EventKind::PlayedCard && event.affected_cards.contains(&song_card)
            })
            .expect("sung play event");
        assert!(matches!(sung_event.play_option, Some(PlayOptionKind::Sing)));
        if should_fire {
            machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
            assert_eq!(
                machine.state().lore_of(p1).expect("lore"),
                1,
                "the sung play matched the Sing filter"
            );
        } else {
            assert!(
                machine.pending_choice().is_none(),
                "the sung play does not satisfy the Shift filter"
            );
            assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
        }
    }
}

#[test]
fn singing_a_song_publishes_a_sang_event_and_fires_sing_watchers() {
    let (p1, _p2) = player_ids();
    // A cost-2 song so only the cost-2 singer fixture is an eligible singer
    // (CR 5.4.4.2): the cost-1 watcher cannot sing it, which keeps the
    // performance deterministic.
    let mut melody = action("melody-sang", "Melody", 2, true, vec![]);
    melody.play_options = vec![PlayOption { kind: PlayOptionKind::Sing, cost: CostExpr::None }];

    // A watcher of "whenever a character sings a song": any performance
    // queues its trigger, regardless of who sings (CR 5.4.4.2).
    let watcher = character(
        "watcher-sang",
        "Watcher",
        "Sang",
        1,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("sang_lore").expect("ability id")),
            trigger: TriggerExpr::CharacterSangSong { card: None },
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
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(melody.clone());
    arrange_in_play(&mut machine, p1, &watcher);
    let (_, singer) = arrange_in_play(&mut machine, p1, &f.singer);
    let song_card = deal_to_hand(&mut machine, p1, &melody.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: song_card,
            option: Some(1),
            shift_target: None,
            enter_exerted: false,
        })
        .expect("sing the song");

    // The performance is published as a CharacterSangSong event whose
    // source is the singer and whose subject is the song.
    let sang_event = machine
        .state()
        .events
        .log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::CharacterSangSong)
        .expect("sang event")
        .clone();
    assert_eq!(sang_event.source, Some(singer), "the singer is the event's source");
    assert_eq!(sang_event.affected_cards, vec![song_card], "the song is the event's subject");

    // The watcher's trigger fires and resolves.
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the sing trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the sing watcher resolved for the performance"
    );
}
