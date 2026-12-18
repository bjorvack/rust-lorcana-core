//! Eval-harness behavior: mirrored-seat reports, gate enforcement, and
//! JSON reporting (openspec `add-rl-training-loop`, capability
//! `rl-training`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use burn::prelude::*;

use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, Encoder};
use lorcana_nn::eval::{BestCheckpoint, BestTracker};
use lorcana_nn::{CardTable, EvalConfig, EvalReport, GateStates, PlayPolicyConfig, PolicyDriver};

fn cards_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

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
    CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Strict)
        .expect("catalog builds")
}

/// The evaluation fixtures: driver, encoder, players, definitions, decks.
type EvalParts = (
    PolicyDriver,
    Encoder,
    Vec<Player>,
    Vec<CardDefinition>,
    BTreeMap<PlayerId, Vec<CardDefinitionId>>,
);

fn eval_parts() -> EvalParts {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("vocab")
        .join("card-vocab.ron");
    let text = std::fs::read_to_string(&path).expect("vocab fixture exists");
    let vocabulary: CardVocabulary = ron::from_str(&text).expect("vocab parses");
    vocabulary.verify().expect("committed vocabulary verifies");

    let registry = registry();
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
    let policy = PlayPolicyConfig::from_table(&table).init(&Device::flex());
    let driver = PolicyDriver::new(policy, table, &Device::flex());
    let deck: Vec<CardDefinitionId> = registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    (driver, encoder, players, definitions, decks)
}

#[test]
fn an_eval_report_enforces_the_gates_and_serializes() {
    let (driver, encoder, players, definitions, decks) = eval_parts();
    // A small corpus keeps the model-in-the-loop games bounded; the gate
    // arithmetic is what is under test, not the win rates of an untrained
    // policy.
    let config = EvalConfig { games_per_opponent: 1, seed: 0xE0 };
    let report = lorcana_nn::eval::evaluate(
        &driver,
        &encoder,
        &config,
        None,
        &players,
        &definitions,
        &decks,
    )
    .expect("evaluation completes");

    // Mirroring doubles the corpus: 1 game per opponent, 2 seats each.
    assert_eq!(report.games["random"], 2);
    assert_eq!(report.games["heuristic"], 2);
    for rate in report.win_rates.values() {
        assert!((0.0..=1.0).contains(rate));
    }
    // G0 not applicable without training metrics; G1/G2 computed.
    assert_eq!(report.gates.sanity, None);
    assert!(report.gates.vs_random.is_some());
    assert!(report.gates.vs_heuristic.is_some());
    assert!(!report.promoted, "an untrained model must not promote");

    let json = serde_json::to_string(&report).expect("report serializes");
    assert!(json.contains("win_rates"), "{json}");
    assert!(json.contains("corpus_id"), "{json}");
    assert!(json.contains("promoted"), "{json}");
}

#[test]
fn best_checkpoint_promotion_follows_only_improvements() {
    let report = |heuristic: f64, random: f64| EvalReport {
        win_rates: BTreeMap::from([
            ("heuristic".to_owned(), heuristic),
            ("random".to_owned(), random),
        ]),
        games: BTreeMap::from([("heuristic".to_owned(), 8), ("random".to_owned(), 8)]),
        gates: GateStates::default(),
        corpus_id: "test".to_owned(),
        checkpoint_identity: "test".to_owned(),
        promoted: false,
    };

    let dir = std::env::temp_dir().join("lorcana-best-tracker-test");
    let _ = std::fs::remove_dir_all(&dir);
    let best_json = dir.join("best.json");
    let mut tracker = BestTracker::new();

    // The first evaluation is the best so far and promotes.
    assert!(tracker.should_promote(&report(0.25, 1.0)));
    tracker.commit(&dir, 100, report(0.25, 1.0)).expect("first promotion writes");
    assert!(best_json.exists(), "best/ exists after the first promotion");
    let recorded: BestCheckpoint =
        serde_json::from_str(&std::fs::read_to_string(&best_json).expect("best.json"))
            .expect("best.json parses");
    assert_eq!(recorded.iteration, 100);

    // A worse vs-heuristic rate does not promote: the record is untouched.
    assert!(!tracker.should_promote(&report(0.125, 1.0)));
    let before = std::fs::read_to_string(&best_json).expect("best.json");
    assert_eq!(
        serde_json::from_str::<BestCheckpoint>(&before).expect("best.json").iteration,
        100,
        "a non-improving evaluation must leave the promoted checkpoint alone"
    );

    // A better vs-heuristic rate promotes and overwrites the record.
    assert!(tracker.should_promote(&report(0.5, 0.75)));
    tracker.commit(&dir, 200, report(0.5, 0.75)).expect("better promotion writes");
    let recorded: BestCheckpoint =
        serde_json::from_str(&std::fs::read_to_string(&best_json).expect("best.json"))
            .expect("best.json parses");
    assert_eq!(recorded.iteration, 200);
    assert_eq!(tracker.best().map(|best| best.iteration), Some(200));

    // Ties on vs-heuristic break by vs-random.
    assert!(!tracker.should_promote(&report(0.5, 0.5)), "lower vs-random must not promote");
    assert!(tracker.should_promote(&report(0.5, 1.0)), "higher vs-random must promote");
}
