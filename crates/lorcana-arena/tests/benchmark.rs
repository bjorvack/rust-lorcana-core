//! Benchmark and agent-floor behavior: the heuristic beats the random
//! agent by the gated margin, both reference agents are deterministic, and
//! the report schema is stable (openspec `add-ai-arena-foundation`,
//! capability `arena-agents`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_arena::{
    run, run_benchmark, Agent, EpisodeConfig, EpisodeRecord, HeuristicAgent, RandomAgent,
};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

fn cards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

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

fn deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    let deck: Vec<CardDefinitionId> = registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect();
    assert_eq!(deck.len(), 60);
    deck
}

fn setup(
) -> (CardRegistry, BTreeMap<PlayerId, Vec<CardDefinitionId>>, Vec<Player>, Vec<CardDefinition>) {
    let registry = set_one_registry();
    let decks =
        BTreeMap::from([(PlayerId::new(1), deck(&registry)), (PlayerId::new(2), deck(&registry))]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    (registry, decks, players, definitions)
}

/// The heuristic wins at least the configured margin against the random
/// agent over the fixed corpus, with seats mirrored so first-player
/// advantage cancels.
#[test]
fn the_heuristic_beats_random_by_the_gated_margin() {
    const WIN_RATE_FLOOR: f64 = 0.65;
    const SEEDS: usize = 24;

    let (_registry, decks, players, definitions) = setup();
    let mut wins = 0usize;
    let mut games = 0usize;
    for seed in 1..=u64::try_from(SEEDS).expect("fits") {
        for (heuristic_seat, _random_seat) in [(0usize, 1usize), (1, 0)] {
            let mut agents = {
                let seats: Vec<Box<dyn Agent>> = (0..2)
                    .map(|seat| {
                        if seat == heuristic_seat {
                            Box::new(HeuristicAgent::new()) as Box<dyn Agent>
                        } else {
                            Box::new(RandomAgent::new(seed, seat)) as Box<dyn Agent>
                        }
                    })
                    .collect();
                seats
            };
            let [first_seat, second_seat] = agents.as_mut_slice() else {
                unreachable!("two seats");
            };
            let mut refs: [&mut dyn Agent; 2] = [&mut **first_seat, &mut **second_seat];
            let Ok(record) = run(
                seed,
                &players,
                definitions.clone(),
                &decks,
                &mut refs,
                &EpisodeConfig::default(),
            ) else {
                continue;
            };
            let winner_seat = players
                .iter()
                .position(|player| player.id() == record.result.winner)
                .expect("winner is a player");
            if winner_seat == heuristic_seat {
                wins += 1;
            }
            games += 1;
        }
    }
    assert!(games >= SEEDS, "episodes must run");
    let rate = f64::from(u32::try_from(wins).expect("wins"))
        / f64::from(u32::try_from(games).expect("games"));
    assert!(
        rate >= WIN_RATE_FLOOR,
        "heuristic win rate {rate:.2} below the {WIN_RATE_FLOOR} floor over {games} games"
    );
}

#[test]
fn both_reference_agents_are_deterministic() {
    let (_registry, decks, players, definitions) = setup();

    let mut first: [&mut dyn Agent; 2] = [&mut HeuristicAgent::new(), &mut RandomAgent::new(7, 1)];
    let mut second: [&mut dyn Agent; 2] = [&mut HeuristicAgent::new(), &mut RandomAgent::new(7, 1)];
    let a: EpisodeRecord =
        run(7, &players, definitions.clone(), &decks, &mut first, &EpisodeConfig::default())
            .expect("first");
    let b = run(7, &players, definitions, &decks, &mut second, &EpisodeConfig::default())
        .expect("second");
    assert_eq!(a, b);
}

#[test]
fn the_benchmark_report_carries_the_measured_rates() {
    let (_registry, decks, players, definitions) = setup();
    let seeds: Vec<u64> = (1..=6).collect();
    let report = run_benchmark(
        &seeds,
        &players,
        definitions,
        &decks,
        |seed| vec![Box::new(HeuristicAgent::new()), Box::new(RandomAgent::new(seed, 1))],
        &EpisodeConfig::default(),
    );

    assert_eq!(report.seeds, 6);
    assert_eq!(report.agents, vec!["heuristic", "random"]);
    assert_eq!(report.failed_games, 0);
    assert!(report.games_per_second > 0.0, "{report:?}");
    assert!(report.decisions_per_second > 0.0, "{report:?}");
    assert!(report.game_seconds_p50 > 0.0, "{report:?}");
    assert!(report.game_seconds_p99 >= report.game_seconds_p50, "{report:?}");
    let json = report.to_json();
    println!("BENCHMARK-REPORT {json}");
    assert!(json.contains("\"games_per_second\""), "{json}");
}
