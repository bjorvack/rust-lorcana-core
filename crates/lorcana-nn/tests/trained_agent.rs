//! The trained policy as an owned seat agent: construction from the
//! committed weights against the committed vocabulary, deterministic
//! decisions, and a full trained-vs-trained episode through the arena.

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]
#![expect(
    clippy::panic,
    reason = "test setup panics on a broken fixture, like the wasm facade tests"
)]

use std::collections::BTreeMap;

use lorcana_arena::Agent;
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_nn::TrainedAgent;

/// The committed vocabulary, embedded from the workspace fixtures.
const VOCAB_RON: &str = include_str!("../../../fixtures/vocab/card-vocab.ron");

/// The repository root: the crate's manifest sits two levels below it.
fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// The committed model bytes.
fn model_bytes() -> Vec<u8> {
    std::fs::read(repo_root().join("crates/lorcana-nn/assets/trained/model.bpk"))
        .expect("the committed trained weights are present")
}

/// The game definitions, loaded from the committed catalog. The trained
/// model's vocabulary covers Sets 1-2 only, so definitions beyond that
/// (a later set imported with placeholders) are out of the agent's scope.
fn definitions() -> BTreeMap<CardDefinitionId, CardDefinition> {
    let dir = repo_root().join("cards");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("cards dir") {
        let path = entry.expect("entry").path();
        if path.is_file() && path.extension().is_some_and(|ext| ext == "ron") {
            files.push(path);
        }
    }
    files.sort();
    let vocabulary: lorcana_encoding::CardVocabulary =
        ron::from_str(VOCAB_RON).expect("vocabulary parses");
    let mut definitions = BTreeMap::new();
    for path in files {
        let file = lorcana_cards::loader::load_card_file(&path)
            .unwrap_or_else(|diagnostic| panic!("{}: {diagnostic}", path.display()));
        if !vocabulary.definitions.iter().any(|entry| entry == file.definition.id.as_str()) {
            continue;
        }
        // `TurnMachine::setup` refuses a definition carrying an `Unencoded`
        // placeholder (CR: a missing ability is never a silent no-op), and
        // the vocabulary now spans every set including the still-encoding
        // ones, so only fully encoded definitions can seat a game.
        let encoded = file.definition.abilities.iter().all(|ability| {
            !matches!(
                ability,
                lorcana_core::expression::ability::AbilityExpr::Unencoded { .. }
            )
        }) && file
            .definition
            .effects
            .iter()
            .all(|effect| {
                !matches!(
                    effect,
                    lorcana_core::expression::effects::EffectExpr::Unencoded { .. }
                )
            });
        if encoded {
            definitions.insert(file.definition.id.clone(), file.definition);
        }
    }
    definitions
}

/// Two mirrored decks over vocabulary-covered Set-1 characters.
fn decks() -> (Vec<CardDefinitionId>, Vec<CardDefinitionId>) {
    let all = definitions();
    let covered: Vec<CardDefinitionId> = all.keys().cloned().collect();
    let deck: Vec<CardDefinitionId> =
        covered.iter().take(15).flat_map(|id| std::iter::repeat(id.clone()).take(4)).collect();
    (deck.clone(), deck)
}

#[test]
fn the_trained_agent_loads_and_decides_deterministically() {
    let definitions = definitions();
    let mut first = TrainedAgent::load_embedded(&definitions)
        .unwrap_or_else(|error| panic!("trained agent loads: {error}"));

    // A model built from in-memory bytes decides identically to the
    // embedded one (same artifact, same weights).
    let mut from_bytes = TrainedAgent::load_from_bytes(&model_bytes(), &definitions)
        .unwrap_or_else(|error| panic!("bytes load: {error}"));

    let (deck_a, deck_b) = decks();
    let decks = BTreeMap::from([(PlayerId::new(1), deck_a), (PlayerId::new(2), deck_b)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions_list: Vec<CardDefinition> = definitions.values().cloned().collect();
    let mut machine =
        lorcana_core::turn::TurnMachine::setup(0, &players, definitions_list.clone(), &decks)
            .expect("setup");

    let mut decided = 0;
    let mut first_choices = Vec::new();
    let mut bytes_choices = Vec::new();
    while machine.state().result.is_none() && decided < 12 {
        let view = machine.state().view_for(PlayerId::new(1)).expect("view");
        let legal = lorcana_arena::enumerate(&machine);
        let a = first.decide(
            &view,
            &[],
            &lorcana_arena::Knowledge::from_definitions(definitions.values()),
            &legal,
        );
        let b = from_bytes.decide(
            &view,
            &[],
            &lorcana_arena::Knowledge::from_definitions(definitions.values()),
            &legal,
        );
        first_choices.push(a);
        bytes_choices.push(b);
        let action = serde_json::to_string(&legal[a]).expect("action serializes");
        lorcana_arena::apply(&mut machine, &serde_json::from_str(&action).expect("parses"))
            .expect("the enumerated action applies");
        decided += 1;
    }
    assert_eq!(first_choices, bytes_choices, "embedded and bytes-loaded models agree");
    assert!(!first_choices.is_empty(), "the loop decided at least once");
}

#[test]
fn two_trained_agents_drive_a_deterministic_episode() {
    let definitions = definitions();
    let definitions_list: Vec<CardDefinition> = definitions.values().cloned().collect();
    let (deck_a, deck_b) = decks();
    let decks = BTreeMap::from([(PlayerId::new(1), deck_a), (PlayerId::new(2), deck_b)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];

    let drive = || -> (u64, usize) {
        let _machine =
            lorcana_core::turn::TurnMachine::setup(0, &players, definitions_list.clone(), &decks)
                .expect("setup");
        let mut a = TrainedAgent::load_embedded(&definitions).expect("agent");
        let mut b = TrainedAgent::load_embedded(&definitions).expect("agent");
        let mut agents: [&mut dyn Agent; 2] = [&mut a, &mut b];
        let record = lorcana_arena::run(
            0,
            &players,
            definitions_list.clone(),
            &decks,
            &mut agents,
            &lorcana_arena::EpisodeConfig::default(),
        )
        .expect("episode completes");
        (record.result.winner.get(), record.steps)
    };

    let (winner_a, steps_a) = drive();
    let (winner_b, steps_b) = drive();
    assert_eq!(winner_a, winner_b, "the same seed replays identically");
    assert_eq!(steps_a, steps_b);
}
