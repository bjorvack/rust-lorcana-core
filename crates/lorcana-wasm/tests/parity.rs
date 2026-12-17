//! Native parity for the wasm facade: the same session API, driven the
//! same way, produces the same game as the arena runner. The wasm-side
//! twin (`wasm_bindgen_test`) asserts the same expected constants.

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;

mod support;

use lorcana_arena::{Agent, EpisodeConfig, Knowledge, LegalAction, RandomAgent};
use lorcana_cards::legality::{DeckEntry, DeckList, FormatRules, FormatSnapshot};
use lorcana_core::schema::CardDefinitionId;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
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
