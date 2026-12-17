//! Episode behavior over the real Set-1 catalog: determinism, batch
//! equivalence, the redaction boundary, and choice enumeration in play
//! (openspec `add-ai-arena-foundation`, capabilities `arena-episodes` and
//! `arena-agents`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_arena::{
    run, run_batch, Agent, Answer, EpisodeConfig, EpisodeRecord, Knowledge, LegalAction,
    RandomAgent,
};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::expression::values::Zone;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::CardInstanceId;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::{Player, Visibility};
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

/// Whether the definition is a plain card with no abilities, effects,
/// keywords, or play options.
fn is_vanilla(definition: &CardDefinition) -> bool {
    definition.abilities.is_empty()
        && definition.effects.is_empty()
        && definition.keywords.is_empty()
        && definition.play_options.is_empty()
}

fn is_character(definition: &CardDefinition) -> bool {
    matches!(definition.kind, CardKind::Character { .. })
}

/// A 60-card deck: four copies each of the fixed slugs plus four copies
/// each of vanilla cards. The engine does not enforce deck-ink legality —
/// that is the legality module's test domain — so any inks play fine.
fn build_deck(registry: &CardRegistry, fixed: &[&str]) -> Vec<CardDefinitionId> {
    let mut deck: Vec<CardDefinitionId> = Vec::new();
    for slug in fixed {
        let id: CardDefinitionId = slug.parse().expect("valid id");
        for _ in 0..4 {
            deck.push(id.clone());
        }
    }
    let candidates: Vec<CardDefinitionId> = registry
        .definitions()
        .filter(|definition| is_vanilla(definition))
        .map(|definition| definition.id.clone())
        .collect();
    assert!(candidates.len() >= 15, "catalog must fill the deck within the copy limit");
    while deck.len() < 60 {
        let mut added = false;
        for id in &candidates {
            while deck.len() < 60 && deck.iter().filter(|entry| *entry == id).count() < 4 {
                deck.push(id.clone());
                added = true;
            }
        }
        assert!(added, "catalog must fill the deck within the copy limit");
    }
    deck
}

fn two_players() -> Vec<Player> {
    vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))]
}

fn decks_with(deck: Vec<CardDefinitionId>) -> BTreeMap<PlayerId, Vec<CardDefinitionId>> {
    let mut decks = BTreeMap::new();
    decks.insert(PlayerId::new(1), deck.clone());
    decks.insert(PlayerId::new(2), deck);
    decks
}

#[test]
fn random_episodes_complete_across_a_seed_corpus() {
    let registry = set_one_registry();
    let deck = build_deck(&registry, &[]);
    let decks = decks_with(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    for seed in 1..=8 {
        let mut agents: [&mut dyn Agent; 2] =
            [&mut RandomAgent::new(seed, 0), &mut RandomAgent::new(seed, 1)];
        let record = run(
            seed,
            &players,
            definitions.clone(),
            &decks,
            &mut agents,
            &EpisodeConfig::default(),
        )
        .unwrap_or_else(|error| panic!("seed {seed} episode failed: {error}"));
        assert!(record.steps > 0);
    }
}

#[test]
fn the_same_seed_replays_identically() {
    let registry = set_one_registry();
    let deck = build_deck(&registry, &[]);
    let decks = decks_with(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let mut first: [&mut dyn Agent; 2] = [&mut RandomAgent::new(7, 0), &mut RandomAgent::new(7, 1)];
    let mut second: [&mut dyn Agent; 2] =
        [&mut RandomAgent::new(7, 0), &mut RandomAgent::new(7, 1)];
    let a = run(7, &players, definitions.clone(), &decks, &mut first, &EpisodeConfig::default())
        .expect("first");
    let b = run(7, &players, definitions, &decks, &mut second, &EpisodeConfig::default())
        .expect("second");
    assert_eq!(a, b);
}

#[test]
fn batch_and_sequential_runs_agree() {
    let registry = set_one_registry();
    let deck = build_deck(&registry, &[]);
    let decks = decks_with(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let seeds: Vec<u64> = (11..=16).collect();

    let parallel = run_batch(
        &seeds,
        &players,
        definitions.clone(),
        &decks,
        |seed| vec![Box::new(RandomAgent::new(seed, 0)), Box::new(RandomAgent::new(seed, 1))],
        &EpisodeConfig::default(),
        3,
    );
    let sequential = run_batch(
        &seeds,
        &players,
        definitions,
        &decks,
        |seed| vec![Box::new(RandomAgent::new(seed, 0)), Box::new(RandomAgent::new(seed, 1))],
        &EpisodeConfig::default(),
        1,
    );
    assert_eq!(parallel.len(), sequential.len());
    for (fast, slow) in parallel.into_iter().zip(sequential) {
        assert_eq!(fast.seed, slow.seed);
        assert_eq!(fast.outcome, slow.outcome, "seed {} diverged", fast.seed);
    }
}

/// Records every view and enumeration an agent sees, preferring character
/// plays so characters reach play before actions target them.
struct RecordingAgent {
    kinds: BTreeMap<CardDefinitionId, bool>,
    inner: RandomAgent,
    views: Vec<GameView>,
    seen_actions: Vec<LegalAction>,
}

impl RecordingAgent {
    fn new(registry: &CardRegistry, seed: u64, seat: usize) -> Self {
        let kinds = registry
            .definitions()
            .map(|definition| (definition.id.clone(), is_character(definition)))
            .collect();
        Self {
            kinds,
            inner: RandomAgent::new(seed, seat),
            views: Vec::new(),
            seen_actions: Vec::new(),
        }
    }

    fn prefer_character(&self, view: &GameView, legal: &[LegalAction]) -> Option<usize> {
        legal.iter().position(|action| match action {
            LegalAction::Command(TurnCommand::PlayCard { card, .. }) => view
                .instances
                .get(card)
                .and_then(|instance| instance.definition_id.as_ref())
                .and_then(|definition| self.kinds.get(definition))
                .copied()
                .unwrap_or(false),
            _ => false,
        })
    }
}

impl Agent for RecordingAgent {
    fn name(&self) -> &'static str {
        "recording"
    }

    fn decide(
        &mut self,
        view: &GameView,
        _own_deck: &[CardDefinitionId],
        knowledge: &Knowledge,
        legal: &[LegalAction],
    ) -> usize {
        self.views.push(view.clone());
        self.seen_actions.extend(legal.iter().cloned());
        self.prefer_character(view, legal)
            .unwrap_or_else(|| self.inner.decide(view, &[], knowledge, legal))
    }
}

/// The visible face of one instance in a view.
fn seen_definition(view: &GameView, card: CardInstanceId) -> Option<CardDefinitionId> {
    view.instances.get(&card).and_then(|instance| instance.definition_id.clone())
}

/// No agent ever sees a hidden definition: an opponent-owned card in a
/// private zone that is face-down carries no definition in the view.
#[test]
fn agents_never_see_hidden_cards() {
    let registry = set_one_registry();
    let deck = build_deck(&registry, &[]);
    let decks = decks_with(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let mut home: Vec<RecordingAgent> =
        vec![RecordingAgent::new(&registry, 21, 0), RecordingAgent::new(&registry, 21, 1)];
    {
        let [first, second] = home.as_mut_slice() else { unreachable!("two seats") };
        let mut agents: [&mut dyn Agent; 2] = [first, second];
        run(21, &players, definitions, &decks, &mut agents, &EpisodeConfig::default())
            .expect("episode");
    }
    assert!(home.iter().all(|agent| !agent.views.is_empty()), "agents saw decisions");
    for (seat, agent) in home.iter().enumerate() {
        let own = players[seat].id();
        for view in &agent.views {
            for (card, instance_view) in &view.instances {
                let Some(location) = &instance_view.location else { continue };
                let private = matches!(location.zone, Zone::Hand | Zone::Deck);
                let hidden_from_this_seat = instance_view.owner != own && private;
                if hidden_from_this_seat && instance_view.visibility == Visibility::FaceDown {
                    assert_eq!(
                        seen_definition(view, *card),
                        None,
                        "seat {seat} saw the face of hidden card {card}"
                    );
                }
            }
        }
    }
}

/// Cards choices and optional clauses surface as enumerated answers during
/// play: Smash targets characters; Just in Time offers the optional clause.
#[test]
fn choice_effects_surface_enumerated_answers() {
    let registry = set_one_registry();
    let deck = build_deck(&registry, &["smash", "just-in-time"]);
    let decks = decks_with(deck);
    let players = two_players();
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();

    let mut saw_card_selection = false;
    let mut saw_optional = false;
    for seed in 31..=34 {
        let mut home: Vec<RecordingAgent> =
            vec![RecordingAgent::new(&registry, seed, 0), RecordingAgent::new(&registry, seed, 1)];
        let [first, second] = home.as_mut_slice() else { unreachable!("two seats") };
        let mut agents: [&mut dyn Agent; 2] = [first, second];
        let record: EpisodeRecord = run(
            seed,
            &players,
            definitions.clone(),
            &decks,
            &mut agents,
            &EpisodeConfig::default(),
        )
        .unwrap_or_else(|error| panic!("seed {seed} episode failed: {error}"));
        assert!(record.steps > 0);
        for action in home.iter().flat_map(|agent| &agent.seen_actions) {
            match action {
                LegalAction::Choice(Answer::Cards(cards)) if cards.len() >= 2 => {
                    saw_card_selection = true;
                }
                LegalAction::Choice(Answer::Optional(_)) => saw_optional = true,
                _ => {}
            }
        }
    }
    assert!(saw_card_selection || saw_optional, "no choice enumeration surfaced across the corpus");
}
