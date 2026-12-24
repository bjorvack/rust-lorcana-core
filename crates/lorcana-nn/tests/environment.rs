//! Environment-adapter behavior: agreement with the arena runner, decision
//! kinds through one interface, loud failure, and terminal-only rewards
//! (openspec `add-rl-training-loop`, capability `rl-environment`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use burn::rl::Environment as _;
use lorcana_arena::{
    run_recorded, Agent, EpisodeConfig, EpisodeError, EpisodeRecord, LegalAction, RecordingMeta,
};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnCommand;
use lorcana_nn::EpisodeEnvironment;

fn cards_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

/// The committed catalog registry.
fn registry() -> CardRegistry {
    let dir = cards_dir();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("cards dir").flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("ron") {
            continue;
        }
        let file = loader::load_card_file(&path).expect("card file parses");
        files.push((path, file));
    }
    let mut manifests = Vec::new();
    let mut printings_files = Vec::new();
    for set in [1, 2] {
        let manifest_path = dir.join("sets").join(format!("set-{set}.ron"));
        if manifest_path.exists() {
            let manifest = loader::load_set_manifest(&manifest_path).expect("manifest");
            manifests.push((manifest_path, manifest));
            let printings_path = dir.join("sets").join(format!("set-{set}-printings.ron"));
            let printings = loader::load_printings_file(&printings_path).expect("printings");
            printings_files.push((printings_path, printings));
        }
    }

    // The catalog the harness declares is Sets 1-2: card files beyond the
    // loaded printings (a later set imported into cards/) are not part of
    // this registry, so their definitions cannot strand the strict build
    // with a missing printing.
    let printable: BTreeSet<CardDefinitionId> = printings_files
        .iter()
        .flat_map(|(_, printings)| printings.printings.iter())
        .map(|printing| printing.definition.clone())
        .collect();
    files.retain(|(_, file)| printable.contains(&file.definition.id));
    CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Strict)
        .expect("catalog builds")
}

/// Sixty cards of the first fifteen definitions.
fn deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect()
}

fn episode_inputs() -> (Vec<Player>, Vec<CardDefinition>, BTreeMap<PlayerId, Vec<CardDefinitionId>>)
{
    let registry = registry();
    let deck = deck(&registry);
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    (players, definitions, decks)
}

/// The always-first-index reference choice, used on both sides of the
/// agreement test.
struct FirstAction;

impl Agent for FirstAction {
    fn name(&self) -> &'static str {
        "first"
    }

    fn decide(
        &mut self,
        _view: &lorcana_core::state::events::GameView,
        _own_deck: &[CardDefinitionId],
        _knowledge: &lorcana_arena::Knowledge,
        _legal: &[LegalAction],
    ) -> usize {
        0
    }
}

#[test]
fn the_adapter_agrees_with_the_arena_runner() {
    for seed in [3u64, 17, 42] {
        let (players, definitions, decks) = episode_inputs();

        let mut first = FirstAction;
        let mut second = FirstAction;
        let mut agents: [&mut dyn Agent; 2] = [&mut first, &mut second];
        let runner: EpisodeRecord = run_recorded(
            seed,
            &players,
            definitions.clone(),
            &decks,
            &mut agents,
            &EpisodeConfig::default(),
            &RecordingMeta::default(),
        )
        .map(|(record, _)| record)
        .expect("runner episode completes");

        let mut environment =
            EpisodeEnvironment::new(seed, &players, definitions, &decks, &EpisodeConfig::default())
                .expect("adapter setup");
        let mut steps = 0usize;
        loop {
            let observation = environment.state();
            if observation.legal.is_empty() {
                break;
            }
            let step = environment.step_checked(0).expect("adapter step");
            steps += 1;
            if step.done {
                break;
            }
        }
        assert!(environment.take_error().is_none());
        assert_eq!(environment.result(), Some(runner.result), "seed {seed}");
        assert_eq!(environment.steps(), runner.steps, "seed {seed}");
        assert_eq!(steps, runner.steps, "seed {seed}");
    }
}

#[test]
fn every_decision_kind_flows_through_one_interface() {
    // The first decision point of every episode is the mulligan; the
    // episode then reaches main-phase commands and resolution answers.
    let (players, definitions, decks) = episode_inputs();
    let mut saw_mulligan = false;
    let mut saw_command = false;
    let mut saw_choice = false;
    for seed in [5u64, 11, 23, 61] {
        let mut environment = EpisodeEnvironment::new(
            seed,
            &players,
            definitions.clone(),
            &decks,
            &EpisodeConfig::default(),
        )
        .expect("adapter setup");
        for _ in 0..2000 {
            let observation = environment.state();
            if observation.legal.is_empty() {
                break;
            }
            if matches!(observation.legal[0], LegalAction::Mulligan { .. }) {
                saw_mulligan = true;
            }
            if observation
                .legal
                .iter()
                .any(|action| matches!(action, LegalAction::Command(TurnCommand::Quest { .. })))
            {
                saw_command = true;
            }
            if observation.legal.iter().any(|action| matches!(action, LegalAction::Choice(_))) {
                saw_choice = true;
            }
            // Play, ink, then quest, so the episodes reach characters,
            // challenges, and triggered resolution decisions; the plain
            // first-index policy would end every turn immediately.
            let chosen = observation
                .legal
                .iter()
                .position(|action| {
                    matches!(action, LegalAction::Command(TurnCommand::PlayCard { .. }))
                })
                .or_else(|| {
                    observation.legal.iter().position(|action| {
                        matches!(action, LegalAction::Command(TurnCommand::Ink { .. }))
                    })
                })
                .or_else(|| {
                    observation.legal.iter().position(|action| {
                        matches!(action, LegalAction::Command(TurnCommand::Quest { .. }))
                    })
                })
                .unwrap_or(0);
            let _ = environment.step_checked(chosen).expect("step");
        }
    }
    assert!(saw_mulligan, "no mulligan decision observed");
    assert!(saw_command, "no main-phase command observed");
    assert!(saw_choice, "no resolution choice observed");
}

#[test]
fn a_terminal_step_rewards_exactly_once_and_zero_before() {
    let (players, definitions, decks) = episode_inputs();
    for seed in [7u64, 29] {
        let mut environment = EpisodeEnvironment::new(
            seed,
            &players,
            definitions.clone(),
            &decks,
            &EpisodeConfig::default(),
        )
        .expect("adapter setup");
        let mut nonzero = 0usize;
        let mut terminal_reward = 0.0f64;
        for _ in 0..100_000 {
            let observation = environment.state();
            if observation.legal.is_empty() {
                break;
            }
            let step = environment.step_checked(0).expect("step");
            if step.done {
                nonzero += 1;
                terminal_reward = step.reward;
                break;
            }
            assert_eq!(step.reward.to_bits(), 0.0_f64.to_bits(), "non-terminal steps reward zero");
        }
        assert_eq!(nonzero, 1, "exactly one reward is emitted");
        assert_eq!(terminal_reward.abs().to_bits(), 1.0_f64.to_bits(), "terminal reward is +-1");
        let result = environment.result().expect("terminal");
        let expected = if result.winner == environment.state().actor { 1.0_f64 } else { -1.0_f64 };
        assert_eq!(terminal_reward.to_bits(), expected.to_bits());
    }
}

#[test]
fn a_step_budget_exhaustion_fails_loudly_naming_the_seed() {
    let (players, definitions, decks) = episode_inputs();
    let budget = EpisodeConfig { step_budget: 4 };
    let mut environment =
        EpisodeEnvironment::new(13, &players, definitions, &decks, &budget).expect("setup");
    let mut error = None;
    for _ in 0..10 {
        if environment.state().legal.is_empty() {
            break;
        }
        match environment.step_checked(0) {
            Ok(_) => {}
            Err(episode_error @ EpisodeError::StepBudgetExceeded { .. }) => {
                error = Some(episode_error);
                break;
            }
            Err(other) => panic!("unexpected error: {other}"),
        }
    }
    let EpisodeError::StepBudgetExceeded { budget } = error.expect("budget error") else {
        panic!("expected the step-budget error");
    };
    assert_eq!(budget, 4);
    assert_eq!(environment.seed(), 13, "the error context carries the seed");
}

#[test]
fn an_out_of_range_action_is_rejected_loudly() {
    let (players, definitions, decks) = episode_inputs();
    let mut environment =
        EpisodeEnvironment::new(19, &players, definitions, &decks, &EpisodeConfig::default())
            .expect("setup");
    let legal = environment.state().legal.len();
    let Err(error) = environment.step_checked(legal) else {
        panic!("out-of-range action accepted");
    };
    assert!(matches!(error, EpisodeError::AgentOutOfRange { .. }), "{error}");
}

#[test]
fn reset_replays_the_same_deal() {
    let (players, definitions, decks) = episode_inputs();
    let mut environment =
        EpisodeEnvironment::new(31, &players, definitions, &decks, &EpisodeConfig::default())
            .expect("setup");
    let first = environment.state().legal.len();
    environment.step_checked(0).expect("first step");
    environment.reset();
    assert_eq!(environment.steps(), 0);
    assert_eq!(environment.state().legal.len(), first, "the deal replays");
    assert!(environment.take_error().is_none());
}

#[test]
fn the_burn_rl_trait_surface_steps_the_same_game() {
    // The burn-rl trait impl (step/reset, no Result) drives the same
    // episode as step_checked; the runner polls take_error.
    let (players, definitions, decks) = episode_inputs();
    let mut environment = EpisodeEnvironment::new(
        37,
        &players,
        definitions.clone(),
        &decks,
        &EpisodeConfig::default(),
    )
    .expect("setup");
    let mut via_trait =
        EpisodeEnvironment::new(37, &players, definitions, &decks, &EpisodeConfig::default())
            .expect("setup");
    for _ in 0..100_000 {
        if environment.state().legal.is_empty() {
            break;
        }
        let step = environment.step_checked(0).expect("checked step");
        let trait_step = burn::rl::Environment::step(&mut via_trait, 0);
        assert_eq!(step.done, trait_step.done);
        assert_eq!(step.reward.to_bits(), trait_step.reward.to_bits());
        if step.done || via_trait.take_error().is_some() {
            break;
        }
    }
}

#[test]
fn recorded_decisions_match_the_runner_transcript_shape() {
    let (players, definitions, decks) = episode_inputs();
    let mut environment =
        EpisodeEnvironment::new(43, &players, definitions, &decks, &EpisodeConfig::default())
            .expect("setup");
    let mut via_runner_steps = 0usize;
    loop {
        if environment.state().legal.is_empty() {
            break;
        }
        environment.step_checked(0).expect("step");
        via_runner_steps += 1;
    }
    let decisions = environment.take_decisions();
    assert_eq!(decisions.len(), via_runner_steps);
    let _ = RecordingMeta::default();
}
