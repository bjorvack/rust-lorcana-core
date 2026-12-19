//! The weight-search runner: multi-start coordinate+random search over
//! `StrategyWeights`, gated by SPRT against the legacy vector, printing
//! one JSON report per start (openspec `add-search-and-deck-methodology`,
//! task 2.2/2.4).
//!
//! ```sh
//! cargo run --release -p lorcana-arena --example weight_search
//! ```

#![expect(clippy::expect_used, clippy::panic, reason = "runner fixture unwraps setup values")]

use std::collections::BTreeMap;

use lorcana_arena::{
    run_compare, weight_search, CompareAgents, CompareConfig, SearchCorpus, SeatAgent,
    StrategyWeights, TunableAgent, WeightSearchConfig,
};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

fn main() {
    let write_fixtures = std::env::args().any(|argument| argument == "--write-fixtures");
    let registry = set_one_registry();
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let deck = mirror_deck(&registry);
    let mut decks = BTreeMap::new();
    decks.insert(PlayerId::new(1), deck.clone());
    decks.insert(PlayerId::new(2), deck);
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let corpus = SearchCorpus { players: &players, definitions, decks: &decks };

    let make_legacy = |_seed: u64, _seat: usize| {
        SeatAgent::View(Box::new(TunableAgent::named("legacy", StrategyWeights::legacy())))
    };

    // The gating configuration every promotion answers to: 12 mirrored
    // games; H1 at elo1 = 100 needs ~7 net wins, so a promoting
    // candidate must dominate the corpus.
    let compare = CompareConfig {
        seeds: (700..706).collect(),
        mirrored: true,
        sprt: lorcana_arena::SprtConfig { elo0: 0.0, elo1: 100.0, alpha: 0.05, beta: 0.05 },
        max_games: 12,
    };
    let config = WeightSearchConfig {
        seed: 2026,
        value_ladder: vec![0.0, 2.0],
        coordinate_passes: 1,
        random_candidates: 4,
        bounds: (0.0, 16.0),
        compare: compare.clone(),
    };

    for (name, start) in [
        ("passive", StrategyWeights::passive()),
        ("all-quest", StrategyWeights::all_quest()),
        ("ink-rush", StrategyWeights::ink_rush()),
        ("aggro", StrategyWeights::aggro()),
    ] {
        let report = weight_search(start.clone(), &make_legacy, &corpus, &config)
            .unwrap_or_else(|error| panic!("{name} search failed: {error}"));
        let promoted: Vec<_> = report
            .visited
            .iter()
            .filter(|record| record.decision == lorcana_arena::Decision::H1)
            .collect();
        eprintln!(
            "{name}: promoted {} of {} candidates; initial rate {:.3}, final rate {:.3}",
            promoted.len(),
            report.visited.len(),
            report.initial_win_rate,
            report.final_win_rate
        );
        for (index, record) in promoted.iter().enumerate() {
            eprintln!("  promoted {:?} at {:.3}", record.weights, record.win_rate);
            if write_fixtures {
                let profile = lorcana_arena::StrategyProfile {
                    name: format!("search-{name}-{index}"),
                    description: format!(
                        "SPRT-promoted over the {name} start vs the legacy vector \
                         (24 mirrored games, elo0 0, elo1 100, alpha beta 0.05); \
                         gating win rate {:.2}",
                        record.win_rate
                    ),
                    weights: StrategyWeights::from_array(record.weights),
                };
                let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("fixtures")
                    .join("strategies");
                std::fs::create_dir_all(&dir).expect("fixtures dir");
                let path = dir.join(format!("{}.json", profile.name));
                std::fs::write(&path, format!("{}\n", profile.to_json())).expect("fixture write");
                eprintln!("  wrote {}", path.display());
            }
        }
        println!("// start {name}\n{}", report.to_json());
    }

    // The family reference rates: each hand profile against legacy on
    // the same corpus, for the docs table.
    let all_definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    for (name, weights) in [
        ("legacy", StrategyWeights::legacy()),
        ("all-quest", StrategyWeights::all_quest()),
        ("ink-rush", StrategyWeights::ink_rush()),
        ("aggro", StrategyWeights::aggro()),
    ] {
        let make_profile = move |_seed: u64, _seat: usize| {
            SeatAgent::View(Box::new(TunableAgent::named(name.to_owned(), weights.clone())))
        };
        let agents = CompareAgents { a: &make_profile, b: &make_legacy };
        let report = run_compare(&players, all_definitions.clone(), &decks, &agents, &compare)
            .unwrap_or_else(|error| panic!("{name} compare failed: {error}"));
        eprintln!(
            "profile {name}: {:.3} over {} games, decision {:?}",
            report.win_rate_a(),
            report.games_played,
            report.decision
        );
    }
}

fn set_one_registry() -> CardRegistry {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards");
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
