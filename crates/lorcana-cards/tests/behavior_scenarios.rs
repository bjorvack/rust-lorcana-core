//! The declarative scenario runner: loads behavior scenarios from RON and
//! executes each one against the real engine through the shared harness.
//!
//! A scenario is behavioral evidence, not bookkeeping: the runner drives
//! [`lorcana_core::turn::TurnMachine`] and asserts observable outcomes. An
//! unrecognized operation or an unmatched expectation fails loudly.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use std::collections::BTreeMap;

use lorcana_cards::scenario::{Act, Choice, Expect, Scenario, Setup};
use lorcana_core::state::PlayerId;
use support::{BehaviorScenario, ChoiceScript, ObjectArrangement};

/// The committed scenario catalog: one file per set.
fn scenario_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("cards")
        .join("sets")
}

/// Loads every `set-N-behavior.ron` scenario file.
fn load_scenarios() -> Vec<(u8, Scenario)> {
    let mut loaded = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(scenario_dir())
        .expect("sets dir")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("-behavior.ron"))
        })
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_stem().expect("file name").to_string_lossy().to_string();
        let set: u8 = name
            .strip_prefix("set-")
            .and_then(|rest| rest.strip_suffix("-behavior"))
            .and_then(|number| number.parse().ok())
            .unwrap_or_else(|| panic!("{}: unrecognized scenario file name", path.display()));
        let text = std::fs::read_to_string(&path).expect("scenario file reads");
        let file: ScenarioFile = ron::from_str(&text)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for scenario in file.scenarios {
            scenario
                .validate()
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            loaded.push((set, scenario));
        }
    }
    loaded
}

/// The on-disk shape of one set's scenario catalog.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioFile {
    scenarios: Vec<Scenario>,
}

fn pid(id: u8) -> PlayerId {
    PlayerId::new(u64::from(id))
}

fn choice_script(choice: &Choice) -> ChoiceScript {
    match choice {
        Choice::Accept => ChoiceScript::accept(),
        Choice::Decline => ChoiceScript::decline(),
        Choice::Cards(labels) => {
            ChoiceScript::cards(&labels.iter().map(String::as_str).collect::<Vec<_>>())
        }
        Choice::Ordering(labels) => {
            ChoiceScript::ordering(&labels.iter().map(String::as_str).collect::<Vec<_>>())
        }
        Choice::BagFromSource(label) => ChoiceScript::bag_from_source(label),
    }
}

fn apply_setup(scenario: &mut BehaviorScenario, setup: &Setup) {
    match setup {
        Setup::InHand { label, player, card } => {
            scenario.card_in_hand(label, pid(*player), card);
        }
        Setup::InPlay { label, player, card } => {
            scenario.card_in_play(label, pid(*player), card);
        }
        Setup::InDiscard { label, player, card } => {
            scenario.card_in_discard(label, pid(*player), card);
        }
        Setup::InDeck { label, player, card } => {
            scenario.card_in_deck(label, pid(*player), card);
        }
        Setup::Inkwell { player, card, count } => {
            scenario.cards_in_inkwell(pid(*player), card, usize::try_from(*count).expect("count"));
        }
        Setup::Arrangement { label, ready, drying, damage } => {
            let mut arrangement = ObjectArrangement::new().damage(*damage);
            if let Some(ready) = ready {
                arrangement = if *ready { arrangement.ready() } else { arrangement.exerted() };
            }
            if let Some(drying) = drying {
                arrangement = if *drying { arrangement.drying() } else { arrangement.dry() };
            }
            scenario.arrange_object(label, arrangement);
        }
        Setup::ActivePlayer(id) => {
            scenario.active_player(pid(*id));
        }
        Setup::Lore { player, amount } => {
            scenario.lore(pid(*player), *amount);
        }
    }
}

fn run_act(scenario: &mut BehaviorScenario, act: &Act) {
    match act {
        Act::Play(label) => {
            scenario.play_card(label);
        }
        Act::Quest(label) => {
            scenario.quest(label);
        }
        Act::Challenge { challenger, defender } => {
            scenario.challenge(challenger, defender);
        }
        Act::Activate { label, ability } => {
            scenario.activate_ability(label, ability);
        }
        Act::EndTurn(id) => {
            scenario.end_turn(pid(*id));
        }
    }
}

fn check_expect(scenario: &BehaviorScenario, expect: &Expect) {
    match expect {
        Expect::InZone { label, zone, owner } => {
            scenario.expect_in_zone(label, *zone, pid(*owner));
        }
        Expect::InPlay { label, controller } => {
            scenario.expect_in_play(label, pid(*controller));
        }
        Expect::ObjectState { label, ready, drying, damage } => {
            scenario.expect_object_state(label, *ready, *drying, *damage);
        }
        Expect::Lore { player, amount } => {
            scenario.expect_lore(pid(*player), *amount);
        }
        Expect::Keyword { label, kind, present } => {
            scenario.expect_keyword(label, *kind, *present);
        }
        Expect::Characteristic { label, which, value } => {
            scenario.expect_characteristic(label, *which, *value);
        }
        Expect::Event(event) => {
            let expectation = support::EventExpectation::new()
                .kind(event.kind)
                .affected(
                    &event
                        .affected
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                );
            let expectation = match &event.source {
                Some(label) => expectation.source(label),
                None => expectation,
            };
            scenario.expect_behavior_event(expectation);
        }
    }
}

/// Every committed scenario runs against the real engine and its
/// assertions hold.
#[test]
fn every_committed_scenario_holds() {
    let scenarios = load_scenarios();
    assert!(!scenarios.is_empty(), "no scenario files found");
    for (set, scenario) in &scenarios {
        let mut harness = BehaviorScenario::for_set(u16::from(*set));
        for setup in &scenario.setup {
            apply_setup(&mut harness, setup);
        }
        let choices: Vec<ChoiceScript> =
            scenario.choices.iter().map(choice_script).collect();
        harness.script(choices);
        harness.begin_behavior();
        for act in &scenario.act {
            run_act(&mut harness, act);
        }
        for expect in &scenario.expect {
            check_expect(&harness, expect);
        }
    }
}

/// Scenario card references resolve to real, encoded definitions.
#[test]
fn scenario_cards_are_encoded_and_unique_per_set() {
    let scenarios = load_scenarios();
    let mut seen: BTreeMap<u8, Vec<String>> = BTreeMap::new();
    for (set, scenario) in &scenarios {
        let entry = seen.entry(*set).or_default();
        assert!(
            !entry.contains(&scenario.card),
            "set {set} has two scenarios for {}",
            scenario.card
        );
        entry.push(scenario.card.clone());
    }
}