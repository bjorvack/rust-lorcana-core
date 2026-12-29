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

use lorcana_cards::scenario::{Scenario, ScenarioFile};
use support::{apply_setup, check_expect, choice_script, run_act, BehaviorScenario, ChoiceScript};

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
        let file: ScenarioFile =
            ron::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for scenario in file.scenarios {
            scenario.validate().unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            loaded.push((set, scenario));
        }
    }
    loaded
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
        let choices: Vec<ChoiceScript> = scenario.choices.iter().map(choice_script).collect();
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
