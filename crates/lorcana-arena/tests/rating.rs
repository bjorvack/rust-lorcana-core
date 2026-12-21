//! Rating and sequential comparison over the real Set-1 catalog: the
//! SPRT decision on live game sequences, equal-strength checks, and the
//! Elo report (openspec `add-search-and-deck-methodology`, capability
//! `arena-rating`).
//!
//! The corpora are sized so each decisive comparison stops within a
//! handful of games in dev builds; the SPRT math itself is pinned to
//! hand-computed constants in `rating.rs`.

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_arena::{
    run_compare, CompareAgents, CompareConfig, Decision, HeuristicAgent, Outcome, RandomAgent,
    SeatAgent, Sprt, SprtConfig,
};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

fn cards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

/// The committed Set-1 registry, built the way the catalog tests build it.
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

/// A 60-card vanilla mirror deck: four copies of each vanilla definition,
/// characters first, capped at 60 cards and 4 copies per definition.
fn mirror_deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    let mut characters: Vec<CardDefinitionId> = Vec::new();
    let mut others: Vec<CardDefinitionId> = Vec::new();
    for definition in registry.definitions() {
        let vanilla = definition.abilities.is_empty()
            && definition.effects.is_empty()
            && definition.keywords.is_empty()
            && definition.play_options.is_empty();
        if !vanilla {
            continue;
        }
        if matches!(definition.kind, CardKind::Character { .. }) {
            characters.push(definition.id.clone());
        } else {
            others.push(definition.id.clone());
        }
    }
    let mut deck: Vec<CardDefinitionId> = Vec::new();
    for id in characters.into_iter().chain(others) {
        for _ in 0..4 {
            if deck.len() >= 60 {
                return deck;
            }
            deck.push(id.clone());
        }
    }
    deck
}

fn two_players() -> Vec<Player> {
    vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))]
}

fn mirror_decks(deck: Vec<CardDefinitionId>) -> BTreeMap<PlayerId, Vec<CardDefinitionId>> {
    let mut decks = BTreeMap::new();
    decks.insert(PlayerId::new(1), deck.clone());
    decks.insert(PlayerId::new(2), deck);
    decks
}

/// A wide hypothesis gap decides a strong series in ~8 net wins; a
/// narrow one keeps a capped equal-strength series inside the bounds.
const FAST_ELO1: f64 = 200.0;
const NARROW_ELO1: f64 = 50.0;

fn make_heuristic(_seed: u64, _seat: usize) -> SeatAgent {
    SeatAgent::View(Box::new(HeuristicAgent::new()))
}

fn make_random(seed: u64, seat: usize) -> SeatAgent {
    SeatAgent::View(Box::new(RandomAgent::new(seed, seat)))
}

#[test]
fn a_stronger_agent_reaches_the_h1_decision_within_the_budget() {
    let registry = set_one_registry();
    let deck = mirror_deck(&registry);
    let decks = mirror_decks(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let factories = CompareAgents { a: &make_heuristic, b: &make_random };
    let config = CompareConfig {
        seeds: (100..108).collect(),
        mirrored: true,
        sprt: SprtConfig { elo0: 0.0, elo1: FAST_ELO1, alpha: 0.05, beta: 0.05 },
        max_games: 16,
    };
    let report =
        run_compare(&players, definitions, &decks, &factories, &config).expect("comparison");
    assert_eq!(report.decision, Decision::H1, "heuristic must beat random decisively");
    assert!(report.games_played < config.max_games, "SPRT must stop early on a decisive series");
    assert_eq!(report.agent_a, "heuristic");
    assert_eq!(report.agent_b, "random");
    assert!(report.wins_a > report.losses_a);
}

/// Mirrored seats with a seat-independent, stateless agent on both sides
/// replay the identical game per seed with the pilots swapped, so every
/// mirrored pair nets exactly one win and one loss: the harness
/// cancels first-player advantage and the SPRT stays inside the bounds.
#[test]
fn equal_strength_agents_do_not_false_accept() {
    let registry = set_one_registry();
    let deck = mirror_deck(&registry);
    let decks = mirror_decks(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let factories = CompareAgents { a: &make_heuristic, b: &make_heuristic };
    let config = CompareConfig {
        seeds: (300..304).collect(),
        mirrored: true,
        sprt: SprtConfig { elo0: 0.0, elo1: NARROW_ELO1, alpha: 0.05, beta: 0.05 },
        max_games: 8,
    };
    let report =
        run_compare(&players, definitions, &decks, &factories, &config).expect("comparison");
    assert_eq!(report.decision, Decision::Undecided);
    assert_eq!(report.games_played, 8, "the budget must cap an undecided series");
    for pair in report.outcomes.chunks(2) {
        assert_eq!(
            pair.iter().filter(|outcome| **outcome == Outcome::Win).count(),
            1,
            "each mirrored pair nets one win and one loss: {pair:?}"
        );
    }
    let (lower, upper) = report.bounds;
    assert!(report.llr_final > lower && report.llr_final < upper);
}

/// The decision is a pure function of the result sequence: replaying a
/// run's recorded outcomes through a fresh SPRT reproduces its LLR and
/// decision exactly.
#[test]
fn the_decision_replays_identically_for_the_same_sequence() {
    let registry = set_one_registry();
    let deck = mirror_deck(&registry);
    let decks = mirror_decks(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let factories = CompareAgents { a: &make_heuristic, b: &make_random };
    let config = CompareConfig {
        seeds: (100..103).collect(),
        mirrored: true,
        sprt: SprtConfig { elo0: 0.0, elo1: FAST_ELO1, alpha: 0.05, beta: 0.05 },
        max_games: 6,
    };
    let report =
        run_compare(&players, definitions, &decks, &factories, &config).expect("comparison");
    assert!(!report.outcomes.is_empty(), "the report records the result sequence");

    let mut replay = Sprt::new(&config.sprt);
    replay.replay(report.outcomes.iter().copied());
    // Replayability is bit-identical determinism, not a tolerance.
    assert_eq!(replay.llr().to_bits(), report.llr_final.to_bits());
    assert_eq!(replay.decision(), report.decision);

    let json = report.to_json();
    assert!(json.contains("\"decision\""), "the report serializes as JSON: {json}");
}
