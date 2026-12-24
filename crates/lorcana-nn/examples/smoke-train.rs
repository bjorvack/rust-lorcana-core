//! The time-boxed smoke training run (task 6.2 evidence, NOT the
//! overnight batch): a few PPO iterations from the random baseline over
//! the real Set-1/2 catalog, with eval-gate reports before and after.
//!
//! Run with:
//! ```text
//! cargo run --release -p lorcana-nn --example smoke-train
//! ```

#![expect(
    clippy::expect_used,
    reason = "the smoke script aborts loudly on setup failures; it is an operator-run binary, not library code"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use burn::prelude::*;

use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, Encoder};
use lorcana_nn::{CardTable, EvalConfig, PlayPolicyConfig, PpoConfig, PpoTrainer};

/// The smoke box: a handful of iterations, minutes not overnight.
const ITERATIONS: usize = 10;

#[expect(
    clippy::too_many_lines,
    reason = "the smoke run is a linear script: load, baseline, iterate, evaluate, checkpoint"
)]
fn main() {
    let started = Instant::now();
    let cards_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards");
    let vocab_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("vocab")
        .join("card-vocab.ron");

    let vocabulary: CardVocabulary =
        ron::from_str(&std::fs::read_to_string(&vocab_path).expect("vocab fixture"))
            .expect("vocab parses");
    vocabulary.verify().expect("committed vocabulary verifies");

    let mut files = Vec::new();
    for entry in std::fs::read_dir(&cards_dir).expect("cards dir").flatten() {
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
        let manifest_path = cards_dir.join("sets").join(format!("set-{set}.ron"));
        if manifest_path.exists() {
            let manifest = loader::load_set_manifest(&manifest_path).expect("manifest");
            manifests.push((manifest_path, manifest));
            let printings_path = cards_dir.join("sets").join(format!("set-{set}-printings.ron"));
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
    let registry =
        CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Strict)
            .expect("catalog builds");
    let definitions_map: BTreeMap<CardDefinitionId, CardDefinition> = registry
        .definitions()
        .map(|definition| (definition.id.clone(), definition.clone()))
        .collect();
    let encoder = Encoder::new(vocabulary.clone(), &definitions_map).expect("encoder builds");
    let cards: BTreeMap<_, _> = definitions_map
        .keys()
        .map(|id| (id.clone(), encoder.card_features(id).expect("registered").clone()))
        .collect();
    let table = CardTable::new(&vocabulary, &cards);
    let device = Device::autodiff(Device::flex());
    let policy = PlayPolicyConfig::from_table(&table).init(&device);

    let deck: Vec<CardDefinitionId> = registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let config =
        PpoConfig { episodes_per_iteration: 12, workers: 2, ..PpoConfig::smoke(0x00C0_FFEE) };
    let mut trainer = PpoTrainer::new(config, policy, table, encoder, &device).expect("trainer");

    let eval_config = EvalConfig::smoke();
    let before = lorcana_nn::eval::evaluate(
        &trainer.driver,
        &trainer.encoder,
        &eval_config,
        None,
        &players,
        &definitions,
        &decks,
    )
    .expect("baseline eval");
    println!("== baseline ==");
    print_report(&before);

    for iteration in 0..ITERATIONS {
        let iteration_started = Instant::now();
        let metrics =
            trainer.train_iteration(&players, &definitions, &decks).expect("training iteration");
        println!(
            "iteration {}: policy_loss {:+.4} value_loss {:+.4} entropy {:.4} kl {:+.5} ({:.1}s, {} episodes)",
            iteration + 1,
            metrics.policy_loss,
            metrics.value_loss,
            metrics.entropy,
            metrics.approximate_kl,
            iteration_started.elapsed().as_secs_f64(),
            trainer.config.episodes_per_iteration,
        );
    }

    let after = lorcana_nn::eval::evaluate(
        &trainer.driver,
        &trainer.encoder,
        &eval_config,
        trainer.last_metrics,
        &players,
        &definitions,
        &decks,
    )
    .expect("post-training eval");
    println!("== after {ITERATIONS} iterations ==");
    print_report(&after);

    trainer.checkpoint(std::path::Path::new("/tmp/lorcana-ppo-smoke")).expect("checkpoint");
    println!(
        "checkpoint written to /tmp/lorcana-ppo-smoke; total {:.1}s",
        started.elapsed().as_secs_f64()
    );
}

fn print_report(report: &lorcana_nn::EvalReport) {
    for (opponent, rate) in &report.win_rates {
        println!("  vs {opponent}: {:.1}% over {} games", rate * 100.0, report.games[opponent]);
    }
    println!(
        "  gates: sanity {:?} vs-random {:?} vs-heuristic {:?} promoted {}",
        report.gates.sanity, report.gates.vs_random, report.gates.vs_heuristic, report.promoted
    );
}
