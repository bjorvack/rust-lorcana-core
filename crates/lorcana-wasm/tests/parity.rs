//! Native parity for the wasm facade: the same session API, driven the
//! same way, produces the same game as the arena runner. The wasm-side
//! twin (`wasm_bindgen_test`) asserts the same expected constants.

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;

mod support;

use lorcana_arena::{Agent, EpisodeConfig, HeuristicAgent, Knowledge, LegalAction, RandomAgent};
use lorcana_cards::legality::{DeckEntry, DeckList, FormatRules, FormatSnapshot};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Ink};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnCommand;
use support::{catalog, seat_json, CATALOG_JSON};

/// Drives the facade session to the end: always the first enumerated
/// action, with a step cap. Returns (winner id, steps).
pub(crate) fn drive_session(seed: u64) -> (u64, usize) {
    let mut session =
        lorcana_wasm::new_game(seed, &seat_json(), CATALOG_JSON).expect("session sets up");
    let mut steps = 0;
    while let Some(actor) = session.awaiting() {
        let legal_json = session.enumerate().expect("enumeration serializes");
        let legal: Vec<LegalAction> = serde_json::from_str(&legal_json).expect("actions parse");
        assert!(!legal.is_empty(), "no legal actions for seat {actor}");
        session.submit(&legal_json_of(&legal[0])).expect("first action accepted");
        steps += 1;
        assert!(steps < 20_000, "step budget exceeded");
    }
    let result = session.result().expect("game ended");
    let result: serde_json::Value =
        serde_json::from_str(result.as_deref().expect("result is some")).expect("result parses");
    let winner = result["winner"].as_u64().expect("winner id");
    (winner, steps)
}

fn legal_json_of(action: &LegalAction) -> String {
    serde_json::to_string(action).expect("action serializes")
}

/// A first-action agent, matching the facade driver.
struct FirstAction;

impl Agent for FirstAction {
    fn name(&self) -> &'static str {
        "first"
    }

    fn decide(
        &mut self,
        _: &lorcana_core::state::events::GameView,
        _: &[CardDefinitionId],
        _: &Knowledge,
        _legal: &[LegalAction],
    ) -> usize {
        0
    }
}

/// The facade session and the arena runner agree: the same seed drives to
/// the same winner with the same number of steps.
#[test]
fn the_facade_matches_the_arena_runner() {
    let registry = catalog_registry();
    let deck: Vec<CardDefinitionId> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
        .iter()
        .flat_map(|slug| std::iter::repeat(slug.parse::<CardDefinitionId>().expect("id")).take(10))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let mut agents: [&mut dyn Agent; 2] =
        [&mut RandomAgent::new(0, 0), &mut RandomAgent::new(0, 1)];
    let mut arena_agents: [&mut dyn Agent; 2] = [&mut FirstAction, &mut FirstAction];
    let record = lorcana_arena::run(
        0,
        &players,
        registry.definitions().cloned().collect::<Vec<_>>(),
        &decks,
        &mut arena_agents,
        &EpisodeConfig::default(),
    )
    .expect("arena episode completes");

    let (facade_winner, facade_steps) = drive_session(0);
    assert_eq!(facade_winner, record.result.winner.get());
    assert_eq!(facade_steps, record.steps);
    let _ = &mut agents;
}

/// Deck validation runs entirely in the client against the committed
/// snapshot format.
#[test]
fn deck_validation_matches_the_committed_snapshot() {
    let snapshot = FormatSnapshot::load(&snapshot_path()).expect("infinity snapshot");
    let rules = FormatRules::standard();
    let registry = catalog_registry();

    let mut entries: Vec<DeckEntry> = Vec::new();
    for slug in ["abu-mischievous-monkey", "aladdin-cornered-swordsman"] {
        entries.push(DeckEntry {
            definition: slug.parse::<CardDefinitionId>().expect("id"),
            copies: 30,
        });
    }
    let deck = DeckList { inks: vec![], entries };
    // The deck lists no selected inks, so the ink-color check fires for
    // every card — proving the validator ran end to end in this crate.
    let diagnostics =
        rules.validate(&snapshot, &registry, &deck).expect_err("the deck declares no inks");
    let codes: std::collections::BTreeSet<String> =
        diagnostics.iter().map(|diagnostic| diagnostic.code.as_str().to_owned()).collect();
    println!("diagnostic codes: {codes:?}");
    assert!(codes.contains("ink-color"), "{codes:?}");
}

/// Deck validation honors declared inks: a deck whose cards are covered
/// by the declaration trips no `ink-color`, while a foreign declaration
/// does (the native half of the client's validation contract; the wasm
/// JSON surface is asserted by the wasm-bindgen twin).
#[test]
fn wasm_deck_validation_honors_declared_inks() {
    let deck: Vec<String> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
        .iter()
        .flat_map(|slug| std::iter::repeat((*slug).to_owned()).take(10))
        .collect();
    let seats =
        |inks: Vec<Ink>| vec![lorcana_wasm::SeatSpec { player: 1, deck: deck.clone(), inks }];
    let snapshot = snapshot_ron_text();

    // Abu is Ruby and Aladdin is Steel; declaring both leaves only the
    // copy-limit violation, never ink-color.
    let error =
        lorcana_wasm::validate_decks(&seats(vec![Ink::Ruby, Ink::Steel]), &catalog(), &snapshot)
            .expect_err("twenty copies exceed the limit");
    assert!(error.contains("copy-limit"), "{error}");
    assert!(!error.contains("ink-color"), "declared inks cover the cards: {error}");

    // Declaring a foreign ink trips ink-color for the uncovered cards.
    let error = lorcana_wasm::validate_decks(&seats(vec![Ink::Amber]), &catalog(), &snapshot)
        .expect_err("the declaration does not cover Ruby cards");
    assert!(error.contains("ink-color"), "{error}");
}

fn snapshot_ron_text() -> String {
    std::fs::read_to_string(snapshot_path()).expect("infinity snapshot reads")
}

pub(crate) fn snapshot_path() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("formats")
        .join("infinity.ron")
}

fn catalog_registry() -> lorcana_cards::registry::CardRegistry {
    lorcana_cards::registry::CardRegistry::build_from_definitions(catalog())
        .expect("tiny catalog builds")
}

use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Event tail (task 1.1)
// ---------------------------------------------------------------------------

/// The tail read after one submitted action holds exactly that action's
/// events, in commit order, and the cursor advances to the last delivered
/// event. The bad-cursor diagnostic is asserted by the wasm twin —
/// constructing the `JsValue` error panics off-wasm32.
#[test]
fn the_event_tail_delivers_exactly_one_actions_events_in_order() {
    let mut session =
        lorcana_wasm::new_game(0, &seat_json(), CATALOG_JSON).expect("session sets up");

    // Setup dealt both hands: the first tail holds exactly the fourteen
    // draw events, in commit order.
    let tail: serde_json::Value =
        serde_json::from_str(&session.events_since(0).expect("tail reads")).expect("tail parses");
    let events = tail["events"].as_array().expect("events array");
    assert_eq!(events.len(), 14, "seven draws per seat: {events:?}");
    let cursor = tail["cursor"].as_u64().expect("cursor");
    assert_eq!(cursor, events.last().expect("last event")["id"].as_u64().expect("event id"));

    // The empty mulligan keep commits no events: the tail is empty and the
    // cursor stands.
    let legal: Vec<LegalAction> =
        serde_json::from_str(&session.enumerate().expect("enumeration")).expect("actions parse");
    let keep = legal
        .iter()
        .find(|action| matches!(action, LegalAction::Mulligan { cards, .. } if cards.is_empty()))
        .expect("keep action");
    session.submit(&legal_json_of(keep)).expect("keep accepted");
    let tail: serde_json::Value =
        serde_json::from_str(&session.events_since(cursor).expect("tail reads"))
            .expect("tail parses");
    assert!(tail["events"].as_array().expect("events").is_empty(), "no committed events");
    assert_eq!(tail["cursor"].as_u64(), Some(cursor));
}

/// One committed action's provenance reaches the tail: the ink action's
/// `InkedCard` event arrives exactly once, after the previous cursor.
#[test]
fn the_tail_carries_the_committed_action_provenance() {
    let mut session =
        lorcana_wasm::new_game(0, &seat_json(), CATALOG_JSON).expect("session sets up");
    let cursor = submit_keeps(&mut session);

    let legal: Vec<LegalAction> =
        serde_json::from_str(&session.enumerate().expect("enumeration")).expect("actions parse");
    let ink = legal
        .iter()
        .find(|action| matches!(action, LegalAction::Command(TurnCommand::Ink { .. })))
        .expect("an ink action is legal with an inkable hand");
    session.submit(&legal_json_of(ink)).expect("ink accepted");

    let tail: serde_json::Value =
        serde_json::from_str(&session.events_since(cursor).expect("tail reads"))
            .expect("tail parses");
    let events = tail["events"].as_array().expect("events");
    assert_eq!(events.len(), 1, "exactly the ink action's event: {events:?}");
    assert_eq!(events[0]["kind"], "InkedCard");
    assert_eq!(events[0]["cause"], "Command");
    assert_eq!(events[0]["origin"]["zone"], "Hand");
    assert_eq!(events[0]["destination"]["zone"], "Inkwell");
    assert!(events[0]["payment"].is_null() || events[0]["payment"].is_object());
    let id = events[0]["id"].as_u64().expect("event id");
    assert!(id > cursor, "the event is after the cursor");
    assert_eq!(tail["cursor"].as_u64(), Some(id), "the cursor is the last delivered event");
}

// ---------------------------------------------------------------------------
// Pending view (task 2.1)
// ---------------------------------------------------------------------------

/// A card whose two triggered abilities both fire on play, so one committed
/// play parks the bag with two entries.
const TRIGGER_CATALOG_JSON: &str = r#"[
  {
    "id": "trigger-bear",
    "name": { "name": "Trigger Bear", "also_named": [] },
    "inks": ["Ruby"],
    "cost": 1,
    "inkable": true,
    "kind": { "Character": { "version": "Baggy", "strength": 1, "willpower": 2, "lore": 1 } },
    "classifications": ["Storyborn"],
    "abilities": [
      { "Triggered": { "name": "TRIGGER A", "trigger": "ThisCardPlayed",
        "effect": { "Draw": { "player": "You", "count": { "Fixed": 1 } } } } },
      { "Triggered": { "name": "TRIGGER B", "trigger": "ThisCardPlayed",
        "effect": { "Draw": { "player": "You", "count": { "Fixed": 1 } } } } }
    ]
  }
]"#;

fn trigger_seat_json() -> String {
    let deck: Vec<String> = std::iter::repeat("trigger-bear".to_owned()).take(20).collect();
    serde_json::to_string(&[
        serde_json::json!({ "player": 1, "deck": deck, "inks": ["Ruby"] }),
        serde_json::json!({
            "player": 2,
            "deck": std::iter::repeat("trigger-bear".to_owned()).take(20).collect::<Vec<_>>(),
            "inks": ["Ruby"]
        }),
    ])
    .expect("seats serialize")
}

fn pending_view(session: &lorcana_wasm::Session) -> serde_json::Value {
    serde_json::from_str(&session.pending_view().expect("pending view reads"))
        .expect("pending view parses")
}

/// The bag is public and ordered: two queued triggers list both entries in
/// bag order with their source references, and the decision names the bag
/// choice. A command wait reports a null decision.
#[test]
fn the_pending_view_lists_the_bag_and_the_decision() {
    let mut session =
        lorcana_wasm::new_game(0, &trigger_seat_json(), TRIGGER_CATALOG_JSON).expect("sets up");

    // Setup: the machine awaits the mulligan answer.
    let view = pending_view(&session);
    assert!(view["bag"].as_array().expect("bag").is_empty(), "no triggers during setup");
    let decision = view["decision"].as_object().expect("a decision is pending");
    assert!(decision["request"].get("Mulligan").is_some(), "{decision:?}");
    assert_eq!(decision["chooser"], 1);

    let cursor = submit_keeps(&mut session);
    let _ = cursor;

    // Main phase: the machine awaits a command, not an answer.
    let view = pending_view(&session);
    assert!(view["decision"].is_null(), "a command wait has no decision");
    assert!(view["bag"].as_array().expect("bag").is_empty(), "no queued triggers");

    // Ink once, then play the trigger card: the play's checkpoint queues
    // both abilities and the bag barrier parks on the chooser's selection.
    submit_ink(&mut session);
    let legal: Vec<LegalAction> =
        serde_json::from_str(&session.enumerate().expect("enumeration")).expect("actions parse");
    let play = legal
        .iter()
        .find(|action| {
            matches!(action, LegalAction::Command(TurnCommand::PlayCard { shift_target: None, .. }))
        })
        .expect("the trigger card is playable for its ink cost");
    session.submit(&legal_json_of(play)).expect("play accepted");

    let view = pending_view(&session);
    let bag = view["bag"].as_array().expect("bag");
    assert_eq!(bag.len(), 2, "both queued triggers list: {bag:?}");
    assert_eq!(bag[0]["name"], "TRIGGER A", "bag order follows queue order");
    assert_eq!(bag[1]["name"], "TRIGGER B");
    for entry in bag {
        assert_eq!(entry["kind"], "ability");
        assert!(entry["source"].is_u64(), "the played object is the source: {entry:?}");
        assert_eq!(entry["controller"], 1);
    }
    let decision = view["decision"].as_object().expect("the bag choice is pending");
    let request = decision["request"].get("BagAbility").expect("a bag-ability choice");
    let entries = request["entries"].as_array().expect("entries");
    assert_eq!(
        entries.iter().map(serde_json::Value::as_u64).collect::<Vec<_>>(),
        bag.iter().map(|entry| entry["effect_id"].as_u64()).collect::<Vec<_>>(),
        "the decision lists the bag entries in order"
    );
    assert_eq!(decision["chooser"], 1);
}

// ---------------------------------------------------------------------------
// Agent stepping (tasks 3.1, 3.2)
// ---------------------------------------------------------------------------

/// The registered agents attach per seat, re-attaching replaces, and an
/// agent seat steps exactly one decision per call. The failure diagnostics
/// (unknown names, agent-less seats) are asserted by the wasm twin —
/// constructing the `JsValue` error panics off-wasm32.
#[test]
fn an_agent_seat_steps_one_decision_per_call() {
    let mut session =
        lorcana_wasm::new_game(0, &seat_json(), CATALOG_JSON).expect("session sets up");

    session.set_agent(1, "random").expect("registered name attaches");
    session.set_agent(1, "heuristic").expect("re-attaching replaces the agent");
    assert_eq!(session.auto_step().expect("agent seat steps"), 1, "the seat that acted");

    session.set_agent(2, "random").expect("registered name attaches");
    assert_eq!(session.auto_step().expect("second seat steps"), 2);
    assert_eq!(session.auto_step().expect("next decision steps"), 1);
}

/// The same seed and agents drive the facade and the native arena runner to
/// the same choices and the same result, for the random and the heuristic
/// agent (CR-faithful parity, design D3).
#[test]
fn the_facade_agents_match_the_arena_runner() {
    for name in ["random", "heuristic"] {
        let record = arena_episode(0, [name, name]);
        let (winner, steps) = drive_facade_with_agents(name);
        assert_eq!(winner, record.result.winner.get(), "{name} winner disagrees");
        assert_eq!(steps, record.steps, "{name} step count disagrees");
    }
}

fn arena_episode(seed: u64, names: [&str; 2]) -> lorcana_arena::EpisodeRecord {
    let registry = catalog_registry();
    let deck: Vec<CardDefinitionId> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
        .iter()
        .flat_map(|slug| std::iter::repeat(slug.parse::<CardDefinitionId>().expect("id")).take(10))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let mut first = make_agent(names[0], seed, 0);
    let mut second = make_agent(names[1], seed, 1);
    lorcana_arena::run(
        seed,
        &players,
        definitions,
        &decks,
        &mut [&mut *first, &mut *second],
        &EpisodeConfig::default(),
    )
    .expect("arena episode completes")
}

fn make_agent(name: &str, seed: u64, seat: usize) -> Box<dyn Agent> {
    match name {
        "random" => Box::new(RandomAgent::new(seed, seat)),
        _ => Box::new(HeuristicAgent::new()),
    }
}

fn drive_facade_with_agents(name: &str) -> (u64, usize) {
    let mut session =
        lorcana_wasm::new_game(0, &seat_json(), CATALOG_JSON).expect("session sets up");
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
    (parsed["winner"].as_u64().expect("winner id"), steps)
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Submits the empty keep for every awaited mulligan and returns the tail
/// cursor after setup completes, so the next tail holds only the next
/// action's events.
fn submit_keeps(session: &mut lorcana_wasm::Session) -> u64 {
    while session.awaiting().is_some() {
        let legal: Vec<LegalAction> =
            serde_json::from_str(&session.enumerate().expect("enumeration"))
                .expect("actions parse");
        // The setup stage is over once the enumeration offers no mulligan.
        let Some(keep) = legal.iter().find(
            |action| matches!(action, LegalAction::Mulligan { cards, .. } if cards.is_empty()),
        ) else {
            break;
        };
        session.submit(&legal_json_of(keep)).expect("keep accepted");
    }
    let tail: serde_json::Value =
        serde_json::from_str(&session.events_since(0).expect("tail reads")).expect("tail parses");
    tail["cursor"].as_u64().expect("cursor")
}

/// Inks the first legal inkable card for the active player.
fn submit_ink(session: &mut lorcana_wasm::Session) {
    let legal: Vec<LegalAction> =
        serde_json::from_str(&session.enumerate().expect("enumeration")).expect("actions parse");
    let ink = legal
        .iter()
        .find(|action| matches!(action, LegalAction::Command(TurnCommand::Ink { .. })))
        .expect("an ink action is legal");
    session.submit(&legal_json_of(ink)).expect("ink accepted");
}

/// The trained model drives a full episode through the facade and agrees
/// with the same episode driven natively by the trained agent: the same
/// winner and the same number of decisions (the client's AI seat is the
/// engine's model, not a re-implementation).
#[test]
fn the_trained_agent_matches_the_native_runner() {
    let (facade_winner, facade_steps) = drive_trained_session(0);
    let record = drive_trained_native(0);
    assert_eq!(facade_winner, record.0, "the winner agrees");
    assert_eq!(facade_steps, record.1, "the decision count agrees");
}

/// Drives a trained-vs-trained episode through the raw facade surface:
/// `set_agent_model` for both seats, then `auto_step` to the end.
fn drive_trained_session(seed: u64) -> (u64, usize) {
    let weights = std::fs::read(model_path()).expect("the committed weights are present");
    let mut session =
        lorcana_wasm::new_game(seed, &seat_json(), CATALOG_JSON).expect("session sets up");
    session.set_agent_model(1, &weights).expect("seat 1 takes the trained model");
    session.set_agent_model(2, &weights).expect("seat 2 takes the trained model");
    let mut steps = 0usize;
    while session.awaiting().is_some() {
        session.auto_step().expect("the trained agent steps");
        steps += 1;
        assert!(steps < 20_000, "step budget exceeded");
    }
    let result = session.result().expect("game ended").expect("result is some");
    let result: serde_json::Value = serde_json::from_str(&result).expect("result parses");
    (result["winner"].as_u64().expect("winner id"), steps)
}

/// The native half: the same episode driven by two owned trained agents
/// through the arena runner.
fn drive_trained_native(seed: u64) -> (u64, usize) {
    let definitions = catalog();
    let definitions_map: BTreeMap<CardDefinitionId, CardDefinition> =
        definitions.iter().cloned().map(|d| (d.id.clone(), d)).collect();
    let make_agent = || {
        Box::new(
            lorcana_nn::TrainedAgent::load_from_bytes(&model_bytes(), &definitions_map)
                .expect("the trained agent loads"),
        ) as Box<dyn Agent>
    };
    let mut a = make_agent();
    let mut b = make_agent();
    let mut agents: [&mut dyn Agent; 2] = [&mut *a, &mut *b];
    let registry = catalog_registry();
    let deck: Vec<CardDefinitionId> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
        .iter()
        .flat_map(|slug| std::iter::repeat(slug.parse::<CardDefinitionId>().expect("id")).take(10))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let record = lorcana_arena::run(
        seed,
        &players,
        registry.definitions().cloned().collect::<Vec<_>>(),
        &decks,
        &mut agents,
        &EpisodeConfig::default(),
    )
    .expect("arena episode completes");
    (record.result.winner.get(), record.steps)
}

fn model_bytes() -> Vec<u8> {
    std::fs::read(model_path()).expect("the committed weights are present")
}

fn model_path() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("crates")
        .join("lorcana-nn")
        .join("assets")
        .join("trained")
        .join("model.bpk")
}
