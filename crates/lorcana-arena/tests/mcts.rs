//! Information-set MCTS over the real Set-1 catalog: legal expansion,
//! per-seed determinism, determinization honesty, loud budgets, and the
//! head-to-head strength check (openspec `add-search-and-deck-methodology`,
//! capability `mcts-search`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lorcana_arena::{
    decision_actor, run_series_game, Agent, EpisodeConfig, HeuristicAgent, Knowledge, MctsAgent,
    MctsConfig, RolloutPolicy, SearchAgent, SearchContext, SearchError, SeatAgent, SeriesError,
};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnMachine;

fn cards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

/// The committed Set-1 registry, built the way the catalog tests build it.
fn set_one_registry() -> CardRegistry {
    set_one_registry_with(Strictness::Strict)
}

/// The catalog as the `lorcana-cli` measurement pipeline loads it:
/// lenient. The strength measurement must run the same registry mode as
/// the recorded `compare` rows, so the head-to-head test builds its own.
fn lenient_registry() -> CardRegistry {
    set_one_registry_with(Strictness::Lenient)
}

fn set_one_registry_with(strictness: Strictness) -> CardRegistry {
    let dir = cards_dir();
    let sets_dir = dir.join("sets");
    // Every set manifest and every per-set printings file, the way
    // `lorcana-cli` loads the catalog.
    let mut manifests: Vec<(PathBuf, lorcana_core::schema::SetDef)> = Vec::new();
    let mut printings_files: Vec<(PathBuf, lorcana_core::schema::PrintingsFile)> = Vec::new();
    for entry in std::fs::read_dir(&sets_dir).expect("sets dir").flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
        if !name.to_ascii_lowercase().ends_with(".ron") {
            continue;
        }
        if let Some(stem) = name.strip_suffix("-printings.ron") {
            let _ = stem;
            let printings = loader::load_printings_file(&path).expect("load printings");
            printings_files.push((path, printings));
        } else if name.starts_with("set-")
            && !name.ends_with("-coverage.ron")
            && !name.ends_with("-behavior.ron")
        {
            let manifest = loader::load_set_manifest(&path).expect("load manifest");
            manifests.push((path, manifest));
        }
    }
    let set_one_printings_path = sets_dir.join("set-1-printings.ron");
    let set_one_printings =
        loader::load_printings_file(&set_one_printings_path).expect("load printings");
    let mut files = Vec::new();
    let printings_files: Vec<(PathBuf, lorcana_core::schema::PrintingsFile)> =
        if strictness == Strictness::Strict {
            // The strict fixture is the catalog tests' Set-1 registry:
            // only the set-1 printings file, and only the cards it
            // prints.
            let printed: std::collections::BTreeSet<String> = set_one_printings
                .printings
                .iter()
                .map(|entry| entry.definition.as_str().to_owned())
                .collect();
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
            vec![(set_one_printings_path, set_one_printings)]
        } else {
            // The lenient fixture mirrors `lorcana-cli`'s catalog load:
            // every top-level card file and every per-set printings
            // file, so the strength measurement runs the same catalog
            // the `compare` rows were recorded under.
            let mut printings_files = Vec::new();
            for entry in std::fs::read_dir(&sets_dir).expect("sets dir").flatten() {
                let path = entry.path();
                if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with("-printings.ron"))
                {
                    let printings = loader::load_printings_file(&path).expect("load printings");
                    printings_files.push((path, printings));
                }
            }
            for entry in std::fs::read_dir(&dir).expect("cards dir").flatten() {
                let path = entry.path();
                if path.extension().and_then(|extension| extension.to_str()) != Some("ron") {
                    continue;
                }
                let file = loader::load_card_file(&path).expect("card file parses");
                files.push((path, file));
            }
            printings_files
        };
    CardRegistry::build_with(&files, &manifests, &printings_files, strictness)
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

fn mcts(simulations: u32) -> MctsAgent {
    MctsAgent::new(77, 0, MctsConfig { simulations, ..MctsConfig::default() })
}

/// The game fixtures: registry, players, mirror decks, definitions.
fn fixtures(
) -> (CardRegistry, Vec<Player>, BTreeMap<PlayerId, Vec<CardDefinitionId>>, Vec<CardDefinition>) {
    let registry = set_one_registry();
    let players = two_players();
    let decks = mirror_decks(mirror_deck(&registry));
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    (registry, players, decks, definitions)
}

/// Runs one full game with the MCTS agent in seat 0 and the heuristic
/// in seat 1.
fn mcts_game(
    seed: u64,
    players: &[Player],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    definitions: &[CardDefinition],
    simulations: u32,
) -> Result<lorcana_arena::EpisodeRecord, SeriesError> {
    let mut seats = vec![
        SeatAgent::Search(Box::new(MctsAgent::new(
            seed,
            0,
            MctsConfig { simulations, ..MctsConfig::default() },
        ))),
        SeatAgent::View(Box::new(HeuristicAgent::new())),
    ];
    run_series_game(
        seed,
        players,
        definitions.iter().cloned(),
        decks,
        &mut seats,
        &EpisodeConfig::default(),
    )
}

/// Every decision the search makes must come from the root decision
/// point's redacted enumeration: an out-of-range index would be
/// rejected loudly by the driver, and games complete.
#[test]
fn mcts_games_complete_with_legal_decisions() {
    let (_registry, players, decks, definitions) = fixtures();
    let record = mcts_game(101, &players, &decks, &definitions, 8).expect("episode");
    assert!(record.steps > 0);
}

/// Drives a heuristic-vs-heuristic game forward until seat 0 faces a
/// command decision with a developed board, and returns the machine,
/// knowledge, and enumeration there.
fn mid_game_position(
    registry: &CardRegistry,
    players: &[Player],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    seed: u64,
    steps: usize,
) -> (TurnMachine, Knowledge, Vec<lorcana_arena::LegalAction>) {
    let mut machine =
        TurnMachine::setup(seed, players, registry.definitions().cloned(), decks).expect("setup");
    let knowledge = Knowledge::from_definitions(machine.state().definitions.values());
    let mut heuristic = HeuristicAgent::new();
    for step in 0..steps {
        let actor = decision_actor(&machine, step).expect("actor");
        let legal = lorcana_arena::enumerate(&machine);
        assert_ne!(legal.len(), 0);
        let view = machine.state().view_for(actor).expect("view");
        let chosen = heuristic.decide(&view, &[], &knowledge, &legal);
        lorcana_arena::apply(&mut machine, &legal[chosen].clone()).expect("apply");
    }
    let legal = lorcana_arena::enumerate(&machine);
    (machine, knowledge, legal)
}

/// The same seed, view, and budget search identically: two fresh
/// agents on the same mid-game decision point return the same index.
#[test]
fn the_same_seed_searches_identically() {
    let (registry, players, decks, _definitions) = fixtures();
    let (machine, knowledge, legal) = mid_game_position(&registry, &players, &decks, 55, 24);
    let seat = machine.state().players.active();
    let decks_owned = decks.clone();
    let context = SearchContext {
        machine: &machine,
        seat,
        decks: &decks_owned,
        knowledge: &knowledge,
        legal: &legal,
        decision_index: 24,
    };
    let first = mcts(16).decide_search(&context).expect("first search");
    let second = mcts(16).decide_search(&context).expect("second search");
    assert_eq!(first, second, "the same seed and budget must search identically");
    assert!(first < legal.len(), "the decision is a member of the enumeration");
}

/// The uniform rollout policy is a supported mode, not dead
/// configuration: a game played with uniform rollouts completes, and two
/// uniform-rollout searches with the same seed at the same decision
/// point return the same legal index.
#[test]
fn uniform_rollout_policy_completes_games_and_searches_deterministically() {
    let (_registry, players, decks, definitions) = fixtures();
    let mut seats = vec![
        SeatAgent::Search(Box::new(MctsAgent::new(
            101,
            0,
            MctsConfig {
                simulations: 8,
                rollout_policy: RolloutPolicy::Uniform,
                ..MctsConfig::default()
            },
        ))),
        SeatAgent::View(Box::new(HeuristicAgent::new())),
    ];
    let record = run_series_game(
        101,
        &players,
        definitions.iter().cloned(),
        &decks,
        &mut seats,
        &EpisodeConfig::default(),
    )
    .expect("episode");
    assert!(record.steps > 0);

    let (registry, players, decks, _definitions) = fixtures();
    let (machine, knowledge, legal) = mid_game_position(&registry, &players, &decks, 55, 24);
    let seat = machine.state().players.active();
    let decks_owned = decks.clone();
    let context = SearchContext {
        machine: &machine,
        seat,
        decks: &decks_owned,
        knowledge: &knowledge,
        legal: &legal,
        decision_index: 24,
    };
    let uniform_mcts = |seed: u64| {
        MctsAgent::new(
            seed,
            0,
            MctsConfig {
                simulations: 16,
                rollout_policy: RolloutPolicy::Uniform,
                ..MctsConfig::default()
            },
        )
    };
    let first = uniform_mcts(77).decide_search(&context).expect("first search");
    assert!(first < legal.len(), "the decision is a member of the enumeration");
    let second = uniform_mcts(77).decide_search(&context).expect("second search");
    assert_eq!(first, second, "the uniform rollout must search deterministically per seed");
}

/// Determinizations stay honest: with recording on, every sampled
/// hidden-card identity comes from the (shared mirror) decklist, the
/// pool accounting matches the hidden-slot count, and the recorded
/// choices are members of the root enumeration.
#[test]
fn determinizations_stay_honest() {
    let (registry, players, decks, _definitions) = fixtures();
    let (machine, knowledge, legal) = mid_game_position(&registry, &players, &decks, 101, 24);
    let seat = machine.state().players.active();
    let decks_owned = decks.clone();
    let context = SearchContext {
        machine: &machine,
        seat,
        decks: &decks_owned,
        knowledge: &knowledge,
        legal: &legal,
        decision_index: 24,
    };

    let mut agent = MctsAgent::new(
        77,
        0,
        MctsConfig { simulations: 4, record_determinizations: true, ..MctsConfig::default() },
    );
    let chosen = agent.decide_search(&context).expect("search");
    assert!(chosen < legal.len(), "the chosen action is root-legal");

    let decklist: std::collections::BTreeSet<&CardDefinitionId> =
        decks.values().flatten().collect();
    let records = agent.determinizations();
    assert!(!records.is_empty(), "decisions recorded determinizations");
    for record in records {
        // The pool is one entry per hidden slot of one determinization;
        // every simulation samples exactly that many definitions.
        assert_eq!(
            record.samples.iter().map(Vec::len).sum::<usize>(),
            4 * record.pool.len(),
            "one sample per hidden slot per simulation"
        );
        assert!(!record.pool.is_empty(), "the decklist-minus-observed pool is recorded");
        for sample in record.samples.iter().flatten() {
            assert!(decklist.contains(sample), "sampled {sample:?} is outside the known decklists");
        }
    }
}

/// Budget exhaustion is loud: zero simulations and an already-expired
/// wall clock abort with a diagnostic naming the budget and the
/// decision point.
#[test]
fn budget_exhaustion_is_loud() {
    let (registry, players, decks, _definitions) = fixtures();
    let (machine, knowledge, legal) = mid_game_position(&registry, &players, &decks, 9, 24);
    let seat = machine.state().players.active();
    let decks_owned = decks.clone();
    let context = SearchContext {
        machine: &machine,
        seat,
        decks: &decks_owned,
        knowledge: &knowledge,
        legal: &legal,
        decision_index: 24,
    };

    let mut zero = MctsAgent::new(1, 0, MctsConfig { simulations: 0, ..MctsConfig::default() });
    assert_eq!(
        zero.decide_search(&context),
        Err(SearchError::BudgetExhausted { budget: "simulations", decision_index: 24 })
    );

    let mut expired = MctsAgent::new(
        1,
        0,
        MctsConfig { simulations: 10, wall_clock: Some(Duration::ZERO), ..MctsConfig::default() },
    );
    assert_eq!(
        expired.decide_search(&context),
        Err(SearchError::BudgetExhausted { budget: "wall-clock", decision_index: 24 })
    );
}

/// A 60-card tactical mirror deck: four copies of five encoded removal
/// actions (the fixtures the catalog tests already reference), then
/// vanilla characters to 60 within the 4-copy limit. Removal timing is
/// where look-ahead separates pilots — the vanilla mirror deck does not.
fn tactical_deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    const SLUGS: [&str; 5] =
        ["fire-the-cannons", "smash", "grab-your-sword", "let-the-storm-rage-on", "launch"];
    let mut deck: Vec<CardDefinitionId> = Vec::new();
    for slug in SLUGS {
        let id: CardDefinitionId = slug.parse().expect("valid slug");
        for _ in 0..4 {
            deck.push(id.clone());
        }
    }
    for definition in registry.definitions() {
        let vanilla = definition.abilities.is_empty()
            && definition.effects.is_empty()
            && definition.keywords.is_empty()
            && definition.play_options.is_empty();
        if vanilla && matches!(definition.kind, CardKind::Character { .. }) {
            for _ in 0..4 {
                if deck.len() >= 60 {
                    return deck;
                }
                deck.push(definition.id.clone());
            }
        }
    }
    deck
}

/// On the tactical corpus the MCTS-piloted deck defeats the
/// heuristic-piloted same deck in a head-to-head series at the
/// documented budget (100 simulations per decision, seeds 911–914,
/// unmirrored seats — the same series as the budget table's first row
/// in `docs/ai-arena.md`, measured 3-1). Release-only: one
/// 100-simulation game costs tens of minutes in a debug build; `cargo
/// test --release -p lorcana-arena --test mcts` runs it in minutes.
/// The vanilla mirror corpus is deliberately NOT used — there the
/// search and the fixed heuristic measure even (4-4 at 100
/// simulations), because a 4-copy vanilla curve gives look-ahead
/// nothing to exploit.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only: 100-simulation games cost tens of minutes in debug; run with cargo test --release -p lorcana-arena --test mcts"
)]
fn mcts_defeats_the_heuristic_head_to_head() {
    // The lenient registry matches the CLI measurement pipeline that
    // recorded the 3-1 row; the strict catalog drops
    // `let-the-storm-rage-on`, which would change the deck.
    let registry = lenient_registry();
    let players = two_players();
    let deck = tactical_deck(&registry);
    let decks = mirror_decks(deck);
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let mut wins = 0;
    let games = 4;
    for seed in 911..911 + games {
        let record = mcts_game(seed, &players, &decks, &definitions, 100).expect("episode");
        if record.result.winner == players[0].id() {
            wins += 1;
        }
    }
    assert!(wins * 2 > games, "MCTS at 100 simulations must beat the heuristic: {wins}/{games}");
}
