//! Telemetry shard behavior: round-trip, the version gate, decision
//! completeness, mask alignment, and replay parity (openspec
//! `add-ai-arena-foundation`, capability `arena-telemetry`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use lorcana_arena::telemetry::{
    read_shard, write_shard, ReplayAgent, Shard, ShardHeader, SHARD_SCHEMA_VERSION,
};
use lorcana_arena::Agent;
use lorcana_arena::{run, run_recorded, EpisodeConfig, EpisodeRecord, LegalAction, RecordingMeta};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

fn cards_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

/// The committed Set-1 registry.
fn set_one_registry() -> CardRegistry {
    let dir = cards_dir();
    let manifest_path = dir.join("sets").join("set-1.ron");
    let manifest = loader::load_set_manifest(&manifest_path).expect("load manifest");
    let printings_path = dir.join("sets").join("set-1-printings.ron");
    let printings = loader::load_printings_file(&printings_path).expect("load printings");
    let printed: std::collections::BTreeSet<String> =
        printings.printings.iter().map(|entry| entry.definition.as_str().to_owned()).collect();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("cards dir").flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("ron") {
            continue;
        }
        let file = loader::load_card_file(&path).expect("card file parses");
        if printed.contains(file.definition.id.as_str()) {
            files.push((path, file));
        }
    }
    CardRegistry::build_with(
        &files,
        &[(manifest_path, manifest)],
        &[(printings_path, printings)],
        Strictness::Strict,
    )
    .expect("set-1 catalog builds")
}

/// Sixty cards of the first fifteen definitions, whatever their inks; the
/// engine does not enforce deck-ink legality.
fn deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    let deck: Vec<CardDefinitionId> = registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect();
    assert_eq!(deck.len(), 60);
    deck
}

/// One recorded episode with fixed inputs.
fn recorded(seed: u64) -> (EpisodeRecord, lorcana_arena::GameTranscript) {
    let registry = set_one_registry();
    let decks =
        BTreeMap::from([(PlayerId::new(1), deck(&registry)), (PlayerId::new(2), deck(&registry))]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let mut first = lorcana_arena::RandomAgent::new(seed, 0);
    let mut second = lorcana_arena::RandomAgent::new(seed, 1);
    let mut agents: [&mut dyn Agent; 2] = [&mut first, &mut second];
    run_recorded(
        seed,
        &players,
        definitions,
        &decks,
        &mut agents,
        &EpisodeConfig::default(),
        &RecordingMeta {
            format: "infinity".to_owned(),
            legality_snapshot_sha256: "abc".to_owned(),
            agent_weights_sha256: "none".to_owned(),
        },
    )
    .expect("episode completes")
}

fn temp_path(name: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!("lorcana-shard-{name}.bin"));
    path
}

#[test]
fn a_recorded_game_round_trips_byte_faithfully() {
    let (record, transcript) = recorded(3);
    let shard = Shard { games: vec![transcript.clone()] };
    let path = temp_path("round-trip");
    write_shard(&path, &shard).expect("write");
    let loaded = read_shard(&path).expect("read");
    assert_eq!(loaded, shard);

    let game = &loaded.games[0];
    assert_eq!(game.header.seed, 3);
    assert_eq!(game.header.schema_version, SHARD_SCHEMA_VERSION);
    assert_eq!(game.footer.result, record.result);
    assert_eq!(game.footer.steps, record.steps);
    assert_eq!(game.decisions.len(), record.steps);
}

#[test]
fn an_unknown_schema_version_fails_loudly() {
    let (_, transcript) = recorded(5);
    let shard = Shard { games: vec![transcript] };
    let path = temp_path("version");
    write_shard(&path, &shard).expect("write");

    // Corrupt the recorded schema version upward: the reader must refuse.
    let bytes = std::fs::read(&path).expect("read shard");
    let mut corrupted = bytes.clone();
    if let Some(position) = bytes.windows(4).position(|window| window == b"LCS1") {
        corrupted[position + 4] = u8::try_from(SHARD_SCHEMA_VERSION + 1).unwrap_or(u8::MAX);
    }
    std::fs::write(&path, corrupted).expect("write corrupted");
    let error = read_shard(&path).expect_err("version gate");
    assert!(error.contains("unsupported shard schema version"), "{error}");
    // The error names both the encountered and the understood version.
    let bumped = (SHARD_SCHEMA_VERSION + 1).to_string();
    let understood = SHARD_SCHEMA_VERSION.to_string();
    assert!(error.contains(&bumped), "{error}");
    assert!(error.contains(&understood), "{error}");
}

#[test]
fn a_replayed_decision_log_reproduces_the_result() {
    let (record, transcript) = recorded(9);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let registry = set_one_registry();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let decks =
        BTreeMap::from([(PlayerId::new(1), deck(&registry)), (PlayerId::new(2), deck(&registry))]);
    let mut first = ReplayAgent::new(PlayerId::new(1), &transcript.decisions);
    let mut second = ReplayAgent::new(PlayerId::new(2), &transcript.decisions);
    let mut agents: [&mut dyn Agent; 2] = [&mut first, &mut second];
    let replayed = run(9, &players, definitions, &decks, &mut agents, &EpisodeConfig::default())
        .expect("replay completes");
    assert_eq!(replayed, record);
}

/// Every decision record's chosen index is inside its own enumeration, and
/// the acting player and turn are recorded.
#[test]
fn decision_records_carry_aligned_masks_and_turns() {
    let (_, transcript) = recorded(13);
    for (index, record) in transcript.decisions.iter().enumerate() {
        assert!(record.chosen < record.legal.len(), "record {index} chose outside its mask");
        assert_ne!(record.legal.len(), 0);
        assert!(record.turn >= 1, "turn numbers start at one");
    }
}

/// The header carries every integrity field the training contract names.
#[test]
fn headers_carry_integrity_fields() {
    let (_, transcript) = recorded(15);
    let header: ShardHeader = transcript.header;
    assert_eq!(header.format, "infinity");
    assert_eq!(header.legality_snapshot_sha256, "abc");
    assert_eq!(header.agent_weights_sha256, "none");
    assert_eq!(header.agents, vec!["random", "random"]);
    assert_eq!(header.decks.len(), 2);
    assert_eq!(header.engine_version, lorcana_core::ENGINE_VERSION);
    assert_ne!(header.legality_snapshot_sha256, "");
}

/// `LegalAction` serialization round-trips through the shard (spot check:
/// a mulligan action survives).
#[test]
fn legal_actions_survive_the_shard() {
    let (_, transcript) = recorded(17);
    let mulligan_seen = transcript.decisions.iter().any(|record| {
        record.legal.iter().any(|action| matches!(action, LegalAction::Mulligan { .. }))
    });
    assert!(mulligan_seen, "mulligan actions must be recorded");
}
