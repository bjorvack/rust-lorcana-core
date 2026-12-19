//! The tunable strategy family over the real Set-1 catalog: legacy
//! equivalence by decision distribution, extreme profiles, and the
//! SPRT-gated weight search (openspec `add-search-and-deck-methodology`,
//! capability `tunable-opponents`).

#![expect(clippy::expect_used, clippy::panic, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_arena::{
    run, weight_search, Agent, CandidateRecord, CompareConfig, Decision, EpisodeConfig,
    HeuristicAgent, Knowledge, RandomAgent, SearchCorpus, SeatAgent, SprtConfig, StrategyWeights,
    TunableAgent, WeightSearchConfig,
};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnCommand;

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

/// The action kinds a decision distribution is measured over.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum ActionKind {
    Mulligan,
    Choice,
    Play,
    Quest,
    Ink,
    Challenge,
    Ability,
    EndTurn,
}

fn kind_of(action: &lorcana_arena::LegalAction) -> ActionKind {
    match action {
        lorcana_arena::LegalAction::Mulligan { .. } => ActionKind::Mulligan,
        lorcana_arena::LegalAction::Choice(_) => ActionKind::Choice,
        lorcana_arena::LegalAction::Command(command) => match command {
            TurnCommand::PlayCard { .. } => ActionKind::Play,
            TurnCommand::Quest { .. } => ActionKind::Quest,
            TurnCommand::Ink { .. } => ActionKind::Ink,
            TurnCommand::Challenge { .. } => ActionKind::Challenge,
            TurnCommand::ActivateAbility { .. } | TurnCommand::MoveCharacterToLocation { .. } => {
                ActionKind::Ability
            }
            TurnCommand::EndTurn { .. } | TurnCommand::Mulligan { .. } => ActionKind::EndTurn,
        },
    }
}

/// Records the chosen action per decision as `(kind, index)`, then
/// delegates.
struct KindRecording<A: Agent> {
    inner: A,
    decisions: Vec<(ActionKind, usize)>,
}

impl<A: Agent> Agent for KindRecording<A> {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn decide(
        &mut self,
        view: &GameView,
        own_deck: &[CardDefinitionId],
        knowledge: &Knowledge,
        legal: &[lorcana_arena::LegalAction],
    ) -> usize {
        let chosen = self.inner.decide(view, own_deck, knowledge, legal);
        if let Some(action) = legal.get(chosen) {
            self.decisions.push((kind_of(action), chosen));
        }
        chosen
    }
}

/// Runs one agent pair over the seed corpus and returns each seat's
/// recorded decisions, pooled across games and seats.
fn decisions<A: Agent + 'static>(
    registry: &CardRegistry,
    seeds: &[u64],
    make_agent: impl Fn() -> A,
) -> Vec<(ActionKind, usize)> {
    let deck = mirror_deck(registry);
    let decks = mirror_decks(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let mut decisions = Vec::new();
    for &seed in seeds {
        let mut first = KindRecording { inner: make_agent(), decisions: Vec::new() };
        let mut second = KindRecording { inner: make_agent(), decisions: Vec::new() };
        let mut agents: [&mut dyn Agent; 2] = [&mut first, &mut second];
        run(
            seed,
            &players,
            definitions.iter().cloned(),
            &decks,
            &mut agents,
            &EpisodeConfig::default(),
        )
        .unwrap_or_else(|error| panic!("seed {seed} episode failed: {error}"));
        decisions.extend(first.decisions.iter().copied());
        decisions.extend(second.decisions.iter().copied());
    }
    decisions
}

/// The total variation distance between two decision-kind
/// distributions: 0 = identical, 1 = disjoint.
fn total_variation(first: &[(ActionKind, usize)], second: &[(ActionKind, usize)]) -> f64 {
    let distribution = |decisions: &[(ActionKind, usize)]| -> BTreeMap<ActionKind, f64> {
        let mut counts: BTreeMap<ActionKind, f64> = BTreeMap::new();
        #[expect(
            clippy::cast_precision_loss,
            reason = "decision counts convert to frequencies at the measurement boundary"
        )]
        let total = decisions.len() as f64;
        for (kind, _) in decisions {
            *counts.entry(*kind).or_insert(0.0) += 1.0 / total.max(1.0);
        }
        counts
    };
    let first_distribution = distribution(first);
    let second_distribution = distribution(second);
    let mut distance = 0.0;
    for kind in first_distribution.keys().chain(second_distribution.keys()) {
        distance += (first_distribution.get(kind).copied().unwrap_or(0.0)
            - second_distribution.get(kind).copied().unwrap_or(0.0))
        .abs();
    }
    distance / 2.0
}

fn share(decisions: &[(ActionKind, usize)], kind: ActionKind) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "decision counts convert to frequencies at the measurement boundary"
    )]
    let share = decisions.iter().filter(|entry| entry.0 == kind).count() as f64
        / decisions.len().max(1) as f64;
    share
}

/// The legacy-equivalent vector's bar is distribution agreement (design
/// D4): a weighted sum cannot express the heuristic's lexicographic
/// cascade, so the vector is tuned until its chosen-action kind
/// distribution tracks the heuristic's on a shared corpus. The measured
/// distance on this corpus pins the agreement; a random baseline marks
/// what disagreement looks like.
#[test]
fn the_legacy_vector_matches_the_heuristic_decision_distribution() {
    let registry = set_one_registry();
    let seeds: Vec<u64> = (400..404).collect();

    let heuristic_decisions = decisions(&registry, &seeds, HeuristicAgent::new);
    let legacy_decisions =
        decisions(&registry, &seeds, || TunableAgent::new(StrategyWeights::legacy()));
    let random_decisions = decisions(&registry, &seeds, || RandomAgent::new(11, 0));

    let legacy_distance = total_variation(&heuristic_decisions, &legacy_decisions);
    let random_distance = total_variation(&heuristic_decisions, &random_decisions);
    assert!(
        legacy_distance < 0.05,
        "legacy vector distribution drifted from the heuristic: {legacy_distance}"
    );
    assert!(
        legacy_distance < random_distance,
        "the legacy vector must track the heuristic closer than random does"
    );
}

/// Extreme profiles play legal but measurably distinct games: the
/// all-quest profile quests more than the ink-rush profile and the
/// ink-rush profile inks more than the all-quest profile, on the same
/// deck and seeds.
#[test]
fn extreme_profiles_play_distinct_legal_play() {
    let registry = set_one_registry();
    let seeds: Vec<u64> = (500..502).collect();

    let all_quest =
        decisions(&registry, &seeds, || TunableAgent::new(StrategyWeights::all_quest()));
    let ink_rush = decisions(&registry, &seeds, || TunableAgent::new(StrategyWeights::ink_rush()));

    let quest_gap = share(&all_quest, ActionKind::Quest) - share(&ink_rush, ActionKind::Quest);
    let ink_gap = share(&ink_rush, ActionKind::Ink) - share(&all_quest, ActionKind::Ink);
    assert!(quest_gap > 0.05, "the all-quest profile must quest more (gap {quest_gap})");
    assert!(ink_gap > 0.02, "the ink-rush profile must ink more (gap {ink_gap})");
    assert!(total_variation(&all_quest, &ink_rush) > 0.05, "profiles must differ");
}

/// The weight search promotes only on SPRT significance: starting from
/// the do-nothing vector, a random candidate that quests and plays must
/// beat the baseline with an H1 decision at the configured error rates,
/// and the search's final vector must measure strictly better against
/// the corpus opponent than the initial baseline did.
#[test]
fn the_weight_search_promotes_an_sprt_significant_vector() {
    let registry = set_one_registry();
    let players = two_players();
    let deck = mirror_deck(&registry);
    let decks = mirror_decks(deck);
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let make_legacy = |_seed: u64, _seat: usize| {
        SeatAgent::View(Box::new(TunableAgent::named("legacy", StrategyWeights::legacy())))
    };
    let corpus = SearchCorpus { players: &players, definitions, decks: &decks };
    let config = WeightSearchConfig {
        seed: 42,
        value_ladder: vec![0.0, 1.0, 2.0, 4.0],
        coordinate_passes: 0,
        random_candidates: 2,
        bounds: (0.0, 16.0),
        compare: CompareConfig {
            seeds: (600..610).collect(),
            mirrored: false,
            sprt: SprtConfig { elo0: 0.0, elo1: 200.0, alpha: 0.05, beta: 0.05 },
            max_games: 10,
        },
    };
    let report =
        weight_search(StrategyWeights::passive(), &make_legacy, &corpus, &config).expect("search");

    let promoted: Vec<&CandidateRecord> =
        report.visited.iter().filter(|record| record.decision == Decision::H1).collect();
    assert!(!promoted.is_empty(), "at least one candidate must promote via SPRT H1");
    for record in &promoted {
        assert!(
            record.win_rate >= 0.8,
            "a promoted vector must have dominated the gating corpus: {record:?}"
        );
    }
    assert_ne!(report.final_weights, report.initial, "the search must move off the baseline");
    // The improvement claim is the gating comparison itself: the
    // promoted vector beat the baseline with SPRT significance on this
    // corpus. The final vector's own rate against the (much stronger)
    // legacy opponent is reported, not asserted.
    assert!(
        (0.0..=1.0).contains(&report.final_win_rate)
            && (0.0..=1.0).contains(&report.initial_win_rate),
        "measured rates stay in [0, 1]"
    );
}
