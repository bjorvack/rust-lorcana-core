//! Encoding behavior: determinism over real episode records, vocabulary
//! hash verification, unknown-type bucketing, and version-mismatch
//! refusal (openspec `add-rl-training-loop`, capability `rl-encoding`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use lorcana_arena::{run_recorded, Agent, EpisodeConfig, RecordingMeta};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, DecisionFeatures, EncodeError, Encoder};

fn cards_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

/// The committed catalog registry (both sets; the vocabulary covers the
/// whole registry the engine can load).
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

/// The committed vocabulary from `fixtures/vocab/`.
fn committed_vocabulary() -> CardVocabulary {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("vocab")
        .join("card-vocab.ron");
    let text = std::fs::read_to_string(&path).expect("vocab fixture exists");
    let vocabulary: CardVocabulary = ron::from_str(&text).expect("vocab parses");
    vocabulary.verify().expect("committed vocabulary verifies");
    vocabulary
}

fn definitions_map() -> BTreeMap<CardDefinitionId, CardDefinition> {
    registry().definitions().map(|definition| (definition.id.clone(), definition.clone())).collect()
}

/// One recorded episode with the real catalog.
fn recorded(seed: u64) -> lorcana_arena::GameTranscript {
    let registry = registry();
    let deck: Vec<CardDefinitionId> = registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let mut first = lorcana_arena::RandomAgent::new(seed, 0);
    let mut second = lorcana_arena::RandomAgent::new(seed, 1);
    let mut agents: [&mut dyn Agent; 2] = [&mut first, &mut second];
    let (_, transcript) = run_recorded(
        seed,
        &players,
        definitions,
        &decks,
        &mut agents,
        &EpisodeConfig::default(),
        &RecordingMeta::default(),
    )
    .expect("episode completes");
    transcript
}

fn encoder() -> Encoder {
    Encoder::new(committed_vocabulary(), &definitions_map()).expect("encoder builds")
}

#[test]
fn the_same_decision_record_encodes_identically() {
    let encoder = encoder();
    let transcript = recorded(7);
    let record = transcript.decisions.first().expect("a decision exists");
    let first: DecisionFeatures = encoder.encode_decision(record).expect("encodes");
    let second: DecisionFeatures = encoder.encode_decision(record).expect("encodes");
    assert_eq!(first, second);
}

#[test]
fn action_features_keep_the_enumeration_order_and_count() {
    let encoder = encoder();
    let transcript = recorded(11);
    for record in &transcript.decisions {
        let features = encoder.encode_decision(record).expect("encodes");
        assert_eq!(features.actions.len(), record.legal.len());
        assert!(features.chosen < features.actions.len());
    }
}

#[test]
fn state_scalars_carry_the_documented_layout() {
    let encoder = encoder();
    let transcript = recorded(11);
    let last = transcript.decisions.last().expect("a decision exists");
    let features = encoder.encode_decision(last).expect("encodes");
    assert_eq!(features.state.scalars.len(), lorcana_encoding::STATE_SCALAR_LEN);
    // Slots 3 and 4 are the viewer and opponent lore totals.
    assert!(features.state.scalars[3] >= 0.0);
    assert!(features.state.scalars[4] >= 0.0);
    // The viewer's hand slots are populated (the episode dealt seven).
    assert!(features.state.hand.iter().any(|slot| slot.valid));
}

#[test]
fn a_tampered_vocabulary_refuses_to_verify() {
    let mut vocabulary = committed_vocabulary();
    vocabulary.keywords.push("UnheardOf".to_owned());
    let error = vocabulary.verify().expect_err("tampered vocabulary");
    let message = error.to_string();
    assert!(message.contains("mismatch"), "{message}");
    assert!(message.contains(&vocabulary.content_sha256), "{message}");
}

#[test]
fn a_vocab_version_mismatch_refuses_to_construct() {
    let mut vocabulary = committed_vocabulary();
    vocabulary.schema_version += 1;
    let definitions = definitions_map();
    let error = Encoder::new(vocabulary, &definitions).expect_err("version mismatch");
    assert!(matches!(error, EncodeError::VocabularyVersion { .. }), "{error}");
}

#[test]
fn unknown_types_land_in_buckets_and_flag_low_confidence() {
    // A synthetic definition carrying a keyword the committed vocabulary
    // knows and an effect op it does not: the known keyword indexes into
    // the family; the vocabulary without it forces the unknown bucket.
    let mut definition = registry().definitions().next().expect("a definition").clone();
    definition.kind = CardKind::Character {
        version: "UnknownProbe".to_owned(),
        strength: 2,
        willpower: 2,
        lore: 1,
    };
    definition.keywords = vec![Keyword::Evasive];

    // The full committed vocabulary resolves Evasive cleanly.
    let full = encoder();
    let card = full.card_features(&definition.id).expect("definition is registered");
    assert!(!card.low_confidence());

    // A vocabulary that lacks every family name: everything misses.
    let sparse = CardVocabulary::new(
        [definition.id.as_str()],
        Vec::<String>::new(),
        Vec::<String>::new(),
        Vec::<String>::new(),
        Vec::<String>::new(),
        Vec::<String>::new(),
    )
    .expect("hash computes");
    let mut definitions = BTreeMap::new();
    definitions.insert(definition.id.clone(), definition);
    let sparse_encoder = Encoder::new(sparse, &definitions).expect("encoder builds");
    let card = sparse_encoder
        .card_features(definitions.keys().next().expect("one definition"))
        .expect("features precomputed");
    assert!(card.low_confidence(), "unknown keyword must flag low confidence");
    // The keyword took the reserved unknown bucket: one past the (empty)
    // family, i.e. index 0 is the bucket itself.
    assert_eq!(card.keywords, vec![0]);
}
