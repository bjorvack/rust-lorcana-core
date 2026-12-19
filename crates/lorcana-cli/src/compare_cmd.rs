//! The `compare` subcommand: sequential SPRT comparison of two arena
//! agents over a seed stream (openspec `add-search-and-deck-methodology`,
//! capability `arena-rating`).
//!
//! Both seats pilot the same deterministic 60-card deck built from the
//! registry's vanilla cards, so a comparison isolates the agents. The
//! seed stream starts at `--seed` and advances by one; a mirrored
//! comparison plays each seed twice with the seats swapped, cancelling
//! first-player advantage.
//!
//! Usage rules: SPRT (with `--alpha/--beta/--elo0/--elo1`) answers
//! pass/fail questions; the reported series Elo orders agents *under
//! this corpus* and is never compared across corpora.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_arena::{
    run_compare, CompareAgents, CompareConfig, HeuristicAgent, MctsAgent, MctsConfig, RandomAgent,
    SeatAgent, SprtConfig, StrategyProfile, TunableAgent,
};
use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;

/// The parsed command options.
struct Options {
    seed: u64,
    games: usize,
    mirrored: bool,
    alpha: f64,
    beta: f64,
    elo0: f64,
    elo1: f64,
    agent_a: String,
    agent_b: String,
    profile_dir: PathBuf,
    deck: String,
    rollout: Option<lorcana_arena::RolloutPolicy>,
}

/// Runs the `compare` subcommand.
///
/// # Errors
///
/// Returns an error message when an argument is malformed, the catalog
/// fails to load, or the comparison fails.
pub(crate) fn command(cards_dir: &Path, args: &[String]) -> Result<i32, String> {
    let mut options = Options {
        seed: 7,
        games: 40,
        mirrored: true,
        alpha: 0.05,
        beta: 0.05,
        elo0: 0.0,
        elo1: 25.0,
        agent_a: "heuristic".to_owned(),
        agent_b: "random".to_owned(),
        profile_dir: repo_root().join("fixtures").join("strategies"),
        deck: "vanilla".to_owned(),
        rollout: None,
    };
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let takes_value = matches!(
            flag,
            "--seed"
                | "--games"
                | "--alpha"
                | "--beta"
                | "--elo0"
                | "--elo1"
                | "--agent-a"
                | "--agent-b"
                | "--profile-dir"
                | "--deck"
                | "--rollout"
        );
        if takes_value {
            let value = arg_value(args, flag, index + 1)?;
            match flag {
                "--seed" => options.seed = value.parse().map_err(|_| not_a_number(flag, &value))?,
                "--games" => {
                    options.games = value.parse().map_err(|_| not_a_number(flag, &value))?;
                }
                "--alpha" => {
                    options.alpha = value.parse().map_err(|_| not_a_number(flag, &value))?;
                }
                "--beta" => {
                    options.beta = value.parse().map_err(|_| not_a_number(flag, &value))?;
                }
                "--elo0" => {
                    options.elo0 = value.parse().map_err(|_| not_a_number(flag, &value))?;
                }
                "--elo1" => {
                    options.elo1 = value.parse().map_err(|_| not_a_number(flag, &value))?;
                }
                "--agent-a" => options.agent_a.clone_from(&value),
                "--agent-b" => options.agent_b = value,
                "--profile-dir" => options.profile_dir = PathBuf::from(&value),
                "--deck" => options.deck = value,
                "--rollout" => {
                    options.rollout = Some(match value.as_str() {
                        "heuristic" => lorcana_arena::RolloutPolicy::Heuristic,
                        "uniform" => lorcana_arena::RolloutPolicy::Uniform,
                        other => {
                            return Err(format!(
                                "unknown rollout policy {other:?}; expected heuristic or uniform"
                            ))
                        }
                    });
                }
                _ => unreachable!("flag checked as value-taking"),
            }
            index += 2;
        } else {
            match flag {
                "--no-mirror" => options.mirrored = false,
                other => return Err(format!("unknown compare argument {other:?}")),
            }
            index += 1;
        }
    }

    run(&options, cards_dir)?;
    Ok(0)
}

/// The positional value after a value-taking flag.
fn arg_value(args: &[String], flag: &str, index: usize) -> Result<String, String> {
    args.get(index).cloned().ok_or_else(|| format!("{flag} requires a value"))
}

fn not_a_number(flag: &str, value: &str) -> String {
    format!("{flag} expects a number, found {value:?}")
}

/// Runs one comparison and prints the report as JSON.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load, an agent
/// name is unknown, or the comparison fails.
fn run(options: &Options, cards_dir: &Path) -> Result<(), String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let deck = match options.deck.as_str() {
        "vanilla" => default_deck(&registry),
        "abilities" => ability_deck(&registry),
        other => {
            if let Some(slugs) = other.strip_prefix("fixed:") {
                fixed_deck(&registry, slugs)?
            } else {
                return Err(format!(
                    "unknown deck {other:?}; expected vanilla, abilities, or fixed:<slug,...>"
                ));
            }
        }
    };
    let mut decks = BTreeMap::new();
    decks.insert(PlayerId::new(1), deck.clone());
    decks.insert(PlayerId::new(2), deck);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];

    let agent_a = parse_agent(&options.agent_a, &options.profile_dir, options.rollout)?;
    let agent_b = parse_agent(&options.agent_b, &options.profile_dir, options.rollout)?;
    let factories = CompareAgents { a: &agent_a, b: &agent_b };
    // One seed per game when unmirrored, one per mirrored pair.
    let per_seed = u64::from(options.mirrored) + 1;
    let seeds_needed = (options.games as u64).div_ceil(per_seed);
    let config = CompareConfig {
        seeds: (options.seed..options.seed + seeds_needed).collect(),
        mirrored: options.mirrored,
        sprt: SprtConfig {
            alpha: options.alpha,
            beta: options.beta,
            elo0: options.elo0,
            elo1: options.elo1,
        },
        max_games: options.games,
    };
    let report = run_compare(&players, definitions, &decks, &factories, &config)
        .map_err(|error| error.to_string())?;
    println!("{}", report.to_json());
    Ok(())
}

/// Parses an agent specification into a per-game seat factory.
///
/// Agents: `heuristic`, `random`, `tunable:<profile>` (a named profile
/// from `--profile-dir`), and `mcts:<sims>` (the information-set MCTS
/// search agent).
///
/// # Errors
///
/// Returns an error message for an unknown or malformed agent name.
fn parse_agent(
    spec: &str,
    profile_dir: &Path,
    options_rollout: Option<lorcana_arena::RolloutPolicy>,
) -> Result<Box<dyn Fn(u64, usize) -> SeatAgent>, String> {
    if let Some(profile_name) = spec.strip_prefix("tunable:") {
        let profiles = StrategyProfile::load_dir(profile_dir)?;
        let profile_name = profile_name.to_owned();
        let profile =
            profiles.into_iter().find(|profile| profile.name == profile_name).ok_or_else(|| {
                format!("unknown profile {profile_name:?} in {}", profile_dir.display())
            })?;
        let weights = profile.weights;
        return Ok(Box::new(move |_seed, _seat| {
            SeatAgent::View(Box::new(TunableAgent::named(
                format!("tunable:{profile_name}"),
                weights.clone(),
            )))
        }));
    }
    if let Some(sims) = spec.strip_prefix("mcts:") {
        let simulations: u32 =
            sims.parse().map_err(|_| format!("mcts expects a simulation count, found {sims:?}"))?;
        let rollout = options_rollout;
        return Ok(Box::new(move |seed, seat| {
            SeatAgent::Search(Box::new(MctsAgent::new(
                seed,
                seat,
                MctsConfig {
                    simulations,
                    rollout_policy: rollout.unwrap_or(lorcana_arena::RolloutPolicy::Heuristic),
                    ..MctsConfig::default()
                },
            )))
        }));
    }
    match spec {
        "heuristic" => {
            Ok(Box::new(|_seed, _seat| SeatAgent::View(Box::new(HeuristicAgent::new()))))
        }
        "random" => {
            Ok(Box::new(|seed, seat| SeatAgent::View(Box::new(RandomAgent::new(seed, seat)))))
        }
        other => Err(format!(
            "unknown agent {other:?}; expected heuristic, random, tunable:<profile>, or mcts:<sims>"
        )),
    }
}

/// This repository's root, for the fixture defaults.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// The deterministic mirror deck: four copies of each vanilla definition
/// (characters first), capped at 60 cards and at the 4-copy limit. The
/// engine leaves deck legality to the legality module, so any inks play.
pub(crate) fn default_deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    let mut characters: Vec<&CardDefinition> = Vec::new();
    let mut others: Vec<&CardDefinition> = Vec::new();
    for definition in registry.definitions() {
        let vanilla = definition.abilities.is_empty()
            && definition.effects.is_empty()
            && definition.keywords.is_empty()
            && definition.play_options.is_empty();
        if !vanilla {
            continue;
        }
        if matches!(definition.kind, CardKind::Character { .. }) {
            characters.push(definition);
        } else {
            others.push(definition);
        }
    }
    let mut deck: Vec<CardDefinitionId> = Vec::with_capacity(60);
    for definition in characters.into_iter().chain(others) {
        for _ in 0..4 {
            if deck.len() >= 60 {
                return deck;
            }
            deck.push(definition.id.clone());
        }
    }
    deck
}

/// A deck from an explicit slug list: four copies of each slug, then
/// vanilla characters to 60 within the 4-copy limit. The probe deck for
/// tactical matchups (removal timing), not a legality-checked decklist.
///
/// # Errors
///
/// Returns an error message when a slug is not in the catalog.
pub(crate) fn fixed_deck(
    registry: &CardRegistry,
    slugs: &str,
) -> Result<Vec<CardDefinitionId>, String> {
    let mut deck: Vec<CardDefinitionId> = Vec::new();
    for slug in slugs.split(',') {
        let id: CardDefinitionId =
            slug.trim().parse().map_err(|error| format!("invalid card id {slug:?}: {error}"))?;
        if registry.definition(&id).is_none() {
            return Err(format!("unknown card id {id}"));
        }
        for _ in 0..4 {
            deck.push(id.clone());
        }
    }
    let mut characters: Vec<CardDefinitionId> = Vec::new();
    for definition in registry.definitions() {
        let vanilla = definition.abilities.is_empty()
            && definition.effects.is_empty()
            && definition.keywords.is_empty()
            && definition.play_options.is_empty();
        if vanilla && matches!(definition.kind, CardKind::Character { .. }) {
            characters.push(definition.id.clone());
        }
    }
    for id in characters {
        for _ in 0..4 {
            if deck.len() >= 60 {
                return Ok(deck);
            }
            deck.push(id.clone());
        }
    }
    Ok(deck)
}

/// The deterministic ability deck: four copies of each definition that
/// carries at least one encoded ability, effect, keyword, or play
/// option (characters first), capped at 60 cards and 4 copies. Interactive
/// cards give look-ahead something to exploit, unlike the vanilla deck.
pub(crate) fn ability_deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    let mut characters: Vec<&CardDefinition> = Vec::new();
    let mut others: Vec<&CardDefinition> = Vec::new();
    for definition in registry.definitions() {
        let interactive = !definition.abilities.is_empty()
            || !definition.effects.is_empty()
            || !definition.keywords.is_empty()
            || !definition.play_options.is_empty();
        if !interactive {
            continue;
        }
        if matches!(definition.kind, CardKind::Character { .. }) {
            characters.push(definition);
        } else {
            others.push(definition);
        }
    }
    let mut deck: Vec<CardDefinitionId> = Vec::with_capacity(60);
    for definition in characters.into_iter().chain(others) {
        for _ in 0..4 {
            if deck.len() >= 60 {
                return deck;
            }
            deck.push(definition.id.clone());
        }
    }
    deck
}
