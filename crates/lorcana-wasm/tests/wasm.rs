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

// ---------------------------------------------------------------------------
// Event tail twin (task 1.2): the same assertions through the JSON surface,
// plus the failure diagnostics, which panic off-wasm32 (JsValue error
// construction is wasm-only).
// ---------------------------------------------------------------------------

#[wasm_bindgen_test]
fn the_event_tail_agrees_through_the_json_surface() {
    let seats = seat_json();
    let mut session = lorcana_wasm::new_game(0, &seats, CATALOG_JSON).expect("session sets up");

    // Setup dealt both hands: fourteen draw events in commit order.
    let tail: serde_json::Value =
        serde_json::from_str(&session.events_since(0).expect("tail reads")).expect("tail parses");
    let events = tail["events"].as_array().expect("events array");
    assert_eq!(events.len(), 14, "seven draws per seat: {events:?}");
    let cursor = tail["cursor"].as_u64().expect("cursor");
    assert_eq!(cursor, events.last().expect("last event")["id"].as_u64().expect("event id"));

    // The empty mulligan keep commits no events.
    let legal: Vec<LegalAction> =
        serde_json::from_str(&session.enumerate().expect("enumeration")).expect("actions parse");
    let keep = legal
        .iter()
        .find(|action| matches!(action, LegalAction::Mulligan { cards, .. } if cards.is_empty()))
        .expect("keep action");
    session.submit(&serde_json::to_string(keep).expect("action serializes")).expect("accepted");
    let tail: serde_json::Value =
        serde_json::from_str(&session.events_since(cursor).expect("tail reads"))
            .expect("tail parses");
    assert!(tail["events"].as_array().expect("events").is_empty());
    assert_eq!(tail["cursor"].as_u64(), Some(cursor));

    // A cursor beyond the log fails loudly, naming the failure.
    let error = session.events_since(u64::MAX).expect_err("bad cursor rejected");
    let message = error.as_string().unwrap_or_default();
    assert!(message.contains("cursor"), "{message}");
    assert!(message.contains("ends at"), "{message}");
}

/// The agent surface in wasm: registered names attach, unknown names fail
/// loudly listing the registered agents, an agent-less seat rejects
/// stepping, and the random and heuristic agents drive a full game through
/// the JSON surface to the same result as the arena runner.
#[wasm_bindgen_test]
fn the_agent_surface_agrees_through_the_json_surface() {
    let seats = seat_json();

    // Unknown agent names fail loudly, listing the registered agents.
    let mut session = lorcana_wasm::new_game(0, &seats, CATALOG_JSON).expect("session sets up");
    let error = session.set_agent(1, "cheater").expect_err("unknown name rejected");
    let message = error.as_string().unwrap_or_default();
    assert!(message.contains("heuristic, random"), "{message}");

    // An agent seat steps one decision per call; the agent-less seat
    // rejects stepping.
    session.set_agent(1, "random").expect("registered name attaches");
    assert_eq!(session.auto_step().expect("agent seat steps"), 1);
    let error = session.auto_step().expect_err("agent-less seat rejected");
    assert!(error.as_string().unwrap_or_default().contains("no agent"), "{error:?}");
    drop(session);

    // Both registered agents drive the full game to the arena runner's
    // result through the JSON surface.
    for name in ["random", "heuristic"] {
        let mut session = lorcana_wasm::new_game(0, &seats, CATALOG_JSON).expect("session sets up");
        session.set_agent(1, name).expect("agent attaches");
        session.set_agent(2, name).expect("agent attaches");
        let mut steps = 0;
        while session.awaiting().is_some() {
            session.auto_step().expect("the agent seat steps");
            steps += 1;
            assert!(steps < 20_000, "step budget exceeded");
        }
        let result = session.result().expect("game ended").expect("result present");
        let parsed: serde_json::Value = serde_json::from_str(&result).expect("result parses");
        let winner = parsed["winner"].as_u64().expect("winner id");

        let registry = lorcana_cards::registry::CardRegistry::build_from_definitions(catalog())
            .expect("tiny catalog builds");
        let deck: Vec<CardDefinitionId> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
            .iter()
            .flat_map(|slug| {
                std::iter::repeat(slug.parse::<CardDefinitionId>().expect("id")).take(10)
            })
            .collect();
        let decks = std::collections::BTreeMap::from([
            (PlayerId::new(1), deck.clone()),
            (PlayerId::new(2), deck),
        ]);
        let players = vec![
            lorcana_core::state::Player::new(PlayerId::new(1)),
            lorcana_core::state::Player::new(PlayerId::new(2)),
        ];
        let mut first = first_agent(name, 0);
        let mut second = first_agent(name, 1);
        let record = lorcana_arena::run(
            0,
            &players,
            registry.definitions().cloned().collect::<Vec<CardDefinition>>(),
            &decks,
            &mut [&mut *first, &mut *second],
            &EpisodeConfig::default(),
        )
        .expect("arena episode completes");

        assert_eq!(winner, record.result.winner.get(), "{name} winner disagrees");
        assert_eq!(steps, record.steps, "{name} step count disagrees");
    }
}

fn first_agent(name: &str, seat: usize) -> Box<dyn Agent> {
    match name {
        "random" => Box::new(lorcana_arena::RandomAgent::new(0, seat)),
        _ => Box::new(lorcana_arena::HeuristicAgent::new()),
    }
}

/// The trained model drives a full episode inside wasm: the client
/// delivers the committed weights with `set_agent_model`, both seats
/// attach, and `auto_step` plays to a result (the wasm twin of the
/// native trained-agent parity test).
#[wasm_bindgen_test]
fn the_trained_model_drives_an_episode_in_wasm() {
    let weights: Vec<u8> = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../lorcana-nn/assets/trained/model.bpk"
    ))
    .to_vec();
    let mut session =
        lorcana_wasm::new_game(0, &seat_json(), CATALOG_JSON).expect("session sets up");
    session.set_agent_model(1, &weights).expect("seat 1 takes the trained model");
    session.set_agent_model(2, &weights).expect("seat 2 takes the trained model");
    let mut steps = 0usize;
    while session.awaiting().is_some() {
        session.auto_step().expect("the trained agent steps");
        steps += 1;
        assert!(steps < 20_000, "step budget exceeded");
    }
    let result = session.result().expect("game ended").expect("result present");
    let parsed: serde_json::Value = serde_json::from_str(&result).expect("result parses");
    let winner = parsed["winner"].as_u64().expect("winner id");
    assert_eq!(winner, 1, "the committed model wins this seed as trained");
}
