//! The wasm-side twin of the parity test: the facade drives the same game
//! in node, asserting the same expectations the native test asserts. Run
//! with `wasm-pack test --node --release -p lorcana-wasm`.

#![cfg(target_arch = "wasm32")]

use wasm_bindgen_test::wasm_bindgen_test;

use lorcana_arena::{Agent, EpisodeConfig, Knowledge, LegalAction};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::PlayerId;

mod support;
use support::{catalog, seat_json, CATALOG_JSON};

/// A first-action agent, matching the native facade driver.
struct FirstAction;

impl Agent for FirstAction {
    fn name(&self) -> &str {
        "first"
    }

    fn decide(
        &mut self,
        _view: &GameView,
        _own_deck: &[CardDefinitionId],
        _knowledge: &Knowledge,
        _legal: &[LegalAction],
    ) -> usize {
        0
    }
}

#[wasm_bindgen_test]
fn the_facade_drives_a_full_game_in_wasm() {
    let seats = seat_json();
    let mut session = lorcana_wasm::new_game(0, &seats, CATALOG_JSON).expect("session sets up");
    let mut steps = 0usize;
    while let Some(actor) = session.awaiting() {
        let legal_json = session.enumerate().expect("enumeration serializes");
        let legal: Vec<LegalAction> = serde_json::from_str(&legal_json).expect("actions parse");
        assert!(!legal.is_empty(), "seat {actor} has no legal actions");
        let chosen = serde_json::to_string(&legal[0]).expect("action serializes");
        session.submit(&chosen).expect("first action accepted");
        steps += 1;
        assert!(steps < 20_000, "step budget exceeded");
    }
    let result = session.result().expect("game ended").expect("result present");
    let parsed: serde_json::Value = serde_json::from_str(&result).expect("result parses");
    let winner = parsed["winner"].as_u64().expect("winner id");

    // The arena runner under the same seed and first-action agents.
    let registry = lorcana_cards::registry::CardRegistry::build_from_definitions(catalog())
        .expect("tiny catalog builds");
    let deck: Vec<CardDefinitionId> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
        .iter()
        .flat_map(|slug| std::iter::repeat(slug.parse::<CardDefinitionId>().expect("id")).take(10))
        .collect();
    let decks = std::collections::BTreeMap::from([
        (PlayerId::new(1), deck.clone()),
        (PlayerId::new(2), deck),
    ]);
    let players = vec![
        lorcana_core::state::Player::new(PlayerId::new(1)),
        lorcana_core::state::Player::new(PlayerId::new(2)),
    ];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let mut agents: [&mut dyn Agent; 2] = [&mut FirstAction, &mut FirstAction];
    let record = lorcana_arena::run(
        0,
        &players,
        definitions,
        &decks,
        &mut agents,
        &EpisodeConfig::default(),
    )
    .expect("arena episode completes");

    assert_eq!(winner, record.result.winner.get());
    assert_eq!(steps, record.steps);
}

/// An illegal submit is rejected in wasm exactly as natively.
#[wasm_bindgen_test]
fn an_illegal_submit_is_rejected() {
    let seats = seat_json();
    let mut session = lorcana_wasm::new_game(0, &seats, CATALOG_JSON).expect("session sets up");
    // A command that is not the pending mulligan decision is rejected
    // before anything changes (CR 1.7.6).
    let illegal =
        serde_json::to_string(&LegalAction::Command(lorcana_core::turn::TurnCommand::EndTurn {
            player: PlayerId::new(1),
        }))
        .expect("action serializes");
    assert!(session.submit(&illegal).is_err(), "the illegal command is rejected");
}

/// The seats payload's declared inks reach validation through the JSON
/// surface — the wasm twin of the native parity test.
#[wasm_bindgen_test]
fn declared_inks_reach_validation_through_the_json_surface() {
    let snapshot_ron =
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/formats/infinity.ron"));
    let seats = |inks: &[&str]| {
        let deck: Vec<String> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
            .iter()
            .flat_map(|slug| std::iter::repeat((*slug).to_owned()).take(10))
            .collect();
        serde_json::to_string(&vec![serde_json::json!({ "player": 1, "deck": deck, "inks": inks })])
            .expect("seats serialize")
    };

    let error = lorcana_wasm::validate_deck(&seats(&["Ruby", "Steel"]), CATALOG_JSON, snapshot_ron)
        .expect_err("twenty copies exceed the limit");
    let message = error.as_string().unwrap_or_default();
    assert!(message.contains("copy-limit"), "{message}");
    assert!(!message.contains("ink-color"), "declared inks cover the cards: {message}");

    let error = lorcana_wasm::validate_deck(&seats(&["Amber"]), CATALOG_JSON, snapshot_ron)
        .expect_err("the declaration does not cover Ruby cards");
    let message = error.as_string().unwrap_or_default();
    assert!(message.contains("ink-color"), "{message}");
}

/// Deck validation runs in wasm against the committed snapshot format.
#[wasm_bindgen_test]
fn deck_validation_runs_in_wasm() {
    let snapshot_ron =
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/formats/infinity.ron"));
    // Sixty cards of one definition fail the copy limit in the client.
    let deck: Vec<String> =
        std::iter::repeat("abu-mischievous-monkey".to_owned()).take(60).collect();
    let seats = serde_json::to_string(&[
        serde_json::json!({ "player": 1, "deck": deck, "inks": ["Ruby"] }),
    ])
    .expect("seats serialize");
    let error = lorcana_wasm::validate_deck(&seats, CATALOG_JSON, snapshot_ron)
        .expect_err("sixty copies exceed the limit");
    let message = error.as_string().unwrap_or_default();
    assert!(message.contains("copy-limit"), "{message}");
}
