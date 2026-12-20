//! Eval-harness behavior: mirrored-seat reports, gate enforcement, and
//! JSON reporting (openspec `add-rl-training-loop`, capability
//! `rl-training`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::{BTreeMap, BTreeSet};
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
    let config = EvalConfig { games_per_opponent: 1, seed: 0xE0, anchors: Vec::new() };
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
        anchor_win_rates: BTreeMap::new(),
        anchor_games: BTreeMap::new(),
        anchor_strategies: BTreeMap::new(),
        strategy_win_rates: BTreeMap::new(),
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

/// The eval fixtures plus a one-anchor opponent built from the training
/// deck's own definitions (a legal 60-card deck).
fn anchor_parts(
    parts: &EvalParts,
) -> (lorcana_nn::eval::AnchorDeck, BTreeMap<PlayerId, Vec<CardDefinitionId>>) {
    let (_, _, _, _, decks) = parts;
    let training_deck = decks.get(&PlayerId::new(1)).expect("deck");
    let mut cards = BTreeMap::new();
    for definition in training_deck {
        *cards.entry(definition.clone()).or_insert(0) += 1;
    }
    let anchor =
        lorcana_nn::eval::AnchorDeck::new("aa11".repeat(16), "Synthetic Anchor".to_owned(), cards);
    (anchor, decks.clone())
}

#[test]
fn an_anchor_opponent_plays_its_own_decklist() {
    let parts = eval_parts();
    let (anchor, decks) = anchor_parts(&parts);
    let opponent_deck = lorcana_nn::eval::matchup_decks(&decks, true, Some(&anchor))
        .get(&PlayerId::new(2))
        .expect("opponent deck")
        .clone();
    // This is exactly the list TurnMachine::setup places in the anchor
    // seat: definitions equal the anchor's, every copy counted.
    assert_eq!(opponent_deck, anchor.decklist());
    assert_eq!(opponent_deck.len(), 60, "the anchor decklist is a full deck");
    let policy_deck = lorcana_nn::eval::matchup_decks(&decks, false, Some(&anchor))
        .get(&PlayerId::new(2))
        .expect("policy deck when second")
        .clone();
    assert_eq!(
        policy_deck,
        decks.get(&PlayerId::new(1)).expect("deck").clone(),
        "the policy keeps its own deck in both seat orderings"
    );
}

#[test]
fn per_anchor_rates_and_the_vs_anchors_gate_land_in_the_report() {
    let parts = eval_parts();
    let (driver, encoder, players, definitions, _) = &parts;
    let (anchor, decks) = anchor_parts(&parts);
    let config = EvalConfig { games_per_opponent: 1, seed: 0xE0, anchors: vec![anchor.clone()] };
    let report =
        lorcana_nn::eval::evaluate(driver, encoder, &config, None, players, definitions, &decks)
            .expect("evaluation completes");

    // One anchor, mirrored: two games, both counted under the hash.
    assert_eq!(report.anchor_games.get(anchor.hash()), Some(&2));
    let rate = report.anchor_win_rates.get(anchor.hash()).expect("rate");
    assert!((0.0..=1.0).contains(rate));
    assert!(report.gates.vs_anchors.is_some());
    assert!(report.gates.vs_anchors_provisional, "one anchor is below the 3-anchor trust floor");
    assert!(report.corpus_id.ends_with("+1a"), "{}", report.corpus_id);

    // The full report serializes the anchor fields.
    let json = serde_json::to_string(&report).expect("report serializes");
    assert!(json.contains("anchor_win_rates"), "{json}");
    assert!(json.contains("vs_anchors"), "{json}");
}

#[test]
fn absent_anchor_runs_keep_today_s_report_shape() {
    let (driver, encoder, players, definitions, decks) = eval_parts();
    let config = EvalConfig { games_per_opponent: 1, seed: 0xE0, anchors: Vec::new() };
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

    let json = serde_json::to_string(&report).expect("report serializes");
    assert!(!json.contains("anchor"), "no anchor fields when none ran: {json}");
    assert!(!json.contains("vs_anchors"), "no anchor gate when none ran: {json}");
    assert_eq!(report.gates.vs_anchors, None);
    assert!(!report.gates.vs_anchors_provisional);
    assert!(report.anchor_win_rates.is_empty());
    assert!(report.anchor_games.is_empty());
}

#[test]
fn load_anchors_reads_the_import_output_and_rejects_unknown_definitions() {
    let parts = eval_parts();
    let (_, _, _, definitions, _) = &parts;
    let (anchor, _) = anchor_parts(&parts);

    let dir = std::env::temp_dir().join("lorcana-nn-anchors-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("anchor dir");
    let hash = anchor.hash();
    std::fs::write(dir.join("anchors.json"), format!(r#"{{"anchors":[{{"hash":"{hash}"}}]}}"#))
        .expect("index");
    // The anchor file records identity-level counts, exactly as the
    // importer writes them; the deck's 15 definitions carry 4 copies
    // each.
    let file_cards: Vec<String> = anchor
        .decklist()
        .iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|definition| format!(r#"{{"definition":"{definition}","count":4}}"#))
        .collect();
    std::fs::write(
        dir.join(format!("{hash}.json")),
        format!(
            r#"{{"hash":"{hash}","name":"Synthetic Anchor","inks":[],"cards":[{}]}}"#,
            file_cards.join(",")
        ),
    )
    .expect("anchor file");

    let loaded = lorcana_nn::eval::load_anchors(&dir, definitions).expect("anchors load");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].hash(), anchor.hash());
    assert_eq!(loaded[0].decklist(), anchor.decklist());

    // An unknown definition fails at load, never mid-eval.
    let unknown =
        r#"{"hash":"bb22","name":"Broken","cards":[{"definition":"not-a-card","count":4}]}"#;
    std::fs::write(dir.join("anchors.json"), r#"{"anchors":[{"hash":"bb22"}]}"#).expect("index");
    std::fs::write(dir.join("bb22.json"), unknown).expect("anchor file");
    let error =
        lorcana_nn::eval::load_anchors(&dir, definitions).expect_err("unknown definition refuses");
    assert!(error.contains("not-a-card"), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
}
