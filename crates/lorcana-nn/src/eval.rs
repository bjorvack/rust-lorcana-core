//! The evaluation harness: fixed-seed mirrored-seat win rates against the
//! arena's reference agents, with the staged gates (G0 sanity, G1 ≥ 90%
//! vs random, G2 ≥ 50% vs heuristic) enforced and reported, plus the
//! success-bar anchor gate (≥ 55% against heuristic-piloted tournament
//! decks, design D5/D6).
//!
//! Every game runs twice — once per seat assignment — so a seat
//! advantage cannot flatter the policy. The corpus identifier names the
//! seeds, so any report is reproducible from it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use lorcana_arena::{run, Agent, EpisodeConfig, EpisodeError, HeuristicAgent, RandomAgent};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{classify, deck_measures, Encoder, StrategyLabel};

use crate::environment::EpisodeObservation;
use crate::policy::PolicyDriver;
use crate::trainer::UpdateMetrics;

/// One imported tournament deck the policy faces as an anchor opponent:
/// the heuristic agent pilots this decklist while the policy keeps its
/// own (design D5). Anchors are evaluation-only data (design D7): nothing
/// here feeds the training buffer or the opponent snapshot pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorDeck {
    /// The identity hash: SHA-256 over the sorted definition/count list.
    hash: String,
    /// The source deck's name, for reports.
    name: String,
    /// The identity-level deck: definition ids and copy counts.
    cards: BTreeMap<CardDefinitionId, u32>,
}

impl AnchorDeck {
    /// Builds an anchor deck from its identity parts.
    #[must_use]
    pub fn new(hash: String, name: String, cards: BTreeMap<CardDefinitionId, u32>) -> Self {
        Self { hash, name, cards }
    }

    /// The identity hash.
    #[must_use]
    pub fn hash(&self) -> &str {
        &self.hash
    }

    /// The source deck's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The per-copy decklist the seat plays: definitions sorted, each
    /// repeated by its copy count. This is exactly what
    /// `TurnMachine::setup` places in the seat's deck zone.
    #[must_use]
    pub fn decklist(&self) -> Vec<CardDefinitionId> {
        // `std::iter::repeat_n` postdates the workspace MSRV.
        let mut list = Vec::new();
        for (definition, count) in &self.cards {
            let count = usize::try_from(*count).unwrap_or(0);
            for _ in 0..count {
                list.push(definition.clone());
            }
        }
        list
    }
}

/// The on-disk shape of one anchor file (written by `lorcana-cli
/// import-anchors`); fields the evaluation does not need deserialize as
/// absent.
#[derive(serde::Deserialize)]
struct AnchorFileRecord {
    hash: String,
    name: String,
    cards: Vec<AnchorCardRecord>,
}

/// The on-disk shape of one anchor file's card entry.
#[derive(serde::Deserialize)]
struct AnchorCardRecord {
    definition: CardDefinitionId,
    count: u32,
}

/// The on-disk shape of the `anchors.json` index.
#[derive(serde::Deserialize)]
struct AnchorIndexRecord {
    anchors: Vec<AnchorIndexEntry>,
}

/// The on-disk shape of one `anchors.json` index entry.
#[derive(serde::Deserialize)]
struct AnchorIndexEntry {
    hash: String,
}

/// Loads the anchor corpus from an import output directory: every anchor
/// file the `anchors.json` index lists, definitions verified against the
/// game's definitions so an unknown id fails at load, not mid-eval.
///
/// # Errors
///
/// Returns an error message when the index or an anchor file cannot be
/// read or parsed, an anchor's definition is unknown to the game, or a
/// count is zero.
pub fn load_anchors(dir: &Path, definitions: &[CardDefinition]) -> Result<Vec<AnchorDeck>, String> {
    let known: BTreeSet<&CardDefinitionId> =
        definitions.iter().map(|definition| &definition.id).collect();
    let index_path = dir.join("anchors.json");
    let index_text = std::fs::read_to_string(&index_path)
        .map_err(|error| format!("cannot read {}: {error}", index_path.display()))?;
    let index: AnchorIndexRecord = serde_json::from_str(&index_text)
        .map_err(|error| format!("cannot parse {}: {error}", index_path.display()))?;
    let mut anchors = Vec::new();
    for entry in &index.anchors {
        let path = dir.join(format!("{}.json", entry.hash));
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let record: AnchorFileRecord = serde_json::from_str(&text)
            .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
        let mut cards = BTreeMap::new();
        for card in &record.cards {
            if card.count == 0 {
                return Err(format!(
                    "{}: definition {} has a zero count",
                    path.display(),
                    card.definition
                ));
            }
            if !known.contains(&card.definition) {
                return Err(format!(
                    "{}: definition {} is unknown to the game's definitions",
                    path.display(),
                    card.definition
                ));
            }
            cards.insert(card.definition.clone(), card.count);
        }
        if record.hash != entry.hash {
            return Err(format!(
                "{}: file hash {} does not match the index entry {}",
                path.display(),
                record.hash,
                entry.hash
            ));
        }
        anchors.push(AnchorDeck::new(record.hash, record.name, cards));
    }
    Ok(anchors)
}

/// Resolves the anchor corpus for a checkpoint evaluation: the runner's
/// fast-cadence mode (`--no-anchors`, design D3 of the
/// `harden-training-loop` change) skips the corpus entirely even when
/// the committed directory exists; otherwise the directory's index
/// loads, and an absent directory degrades to no anchors (the historic
/// reference-agent-only corpus).
///
/// # Errors
///
/// Returns an error message when anchors are enabled and the corpus
/// cannot be read or parsed.
pub fn resolve_anchors(
    dir: &Path,
    include: bool,
    definitions: &[CardDefinition],
) -> Result<Vec<AnchorDeck>, String> {
    if !include || !dir.exists() {
        return Ok(Vec::new());
    }
    load_anchors(dir, definitions)
}

/// The evaluation profile.
#[derive(Clone, Debug)]
pub struct EvalConfig {
    /// The games per opponent, before seat mirroring doubles them.
    pub games_per_opponent: usize,
    /// The corpus master seed; game seeds derive from it deterministically.
    pub seed: u64,
    /// The anchor corpus: heuristic-piloted tournament decks the policy
    /// faces in addition to the reference agents. Empty means no anchor
    /// games run and the anchor gate reports `None`.
    pub anchors: Vec<AnchorDeck>,
}

impl EvalConfig {
    /// The smoke-corpus profile: no anchors.
    #[must_use]
    pub const fn smoke() -> Self {
        Self { games_per_opponent: 4, seed: 0xE0, anchors: Vec::new() }
    }
}

/// Which reference agent an evaluation ran against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opponent {
    /// The seeded uniform-random reference agent.
    Random,
    /// The scripted heuristic reference agent.
    Heuristic,
}

/// The gate states of one evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GateStates {
    /// G0 sanity: losses finite, KL bounded, entropy finite.
    pub sanity: Option<bool>,
    /// G1: at least 90% win rate against the random agent.
    pub vs_random: Option<bool>,
    /// G2: at least 50% win rate against the heuristic agent.
    pub vs_heuristic: Option<bool>,
    /// The success bar (design D6): at least 55% across the anchor
    /// corpus; `None` when no anchors are configured. Serialized only
    /// when present so absent-anchor reports keep their historic shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vs_anchors: Option<bool>,
    /// Whether the anchor corpus is too small to trust (fewer than 3
    /// anchors): the gate reports, but its verdict is provisional.
    /// Serialized only when set, for the same reason.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vs_anchors_provisional: bool,
}

/// One evaluation's report.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct EvalReport {
    /// Win rates per opponent over the mirrored corpus.
    pub win_rates: BTreeMap<String, f64>,
    /// The games behind each win rate.
    pub games: BTreeMap<String, usize>,
    /// The enforced gate states.
    pub gates: GateStates,
    /// The corpus identifier (seed and size).
    pub corpus_id: String,
    /// The checkpoint identity: its vocabulary hash.
    pub checkpoint_identity: String,
    /// Whether the checkpoint is promoted (all applicable gates pass).
    pub promoted: bool,
    /// Win rates per anchor, keyed by identity hash. Serialized only
    /// when anchors ran, so absent-anchor reports keep their historic
    /// shape.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub anchor_win_rates: BTreeMap<String, f64>,
    /// The games behind each anchor win rate, keyed by identity hash.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub anchor_games: BTreeMap<String, usize>,
    /// Each anchor's structural strategy label (design D6's classifier),
    /// keyed by identity hash. Serialized only when anchors ran.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub anchor_strategies: BTreeMap<String, String>,
    /// Win rates per strategy label across the anchor corpus (games-
    /// weighted; the report stops saying "77% overall" and starts saying
    /// "98% vs Control, 57% vs Aggro"). Serialized only when anchors ran.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub strategy_win_rates: BTreeMap<String, f64>,
}

/// Drives the policy from the redacted seat view inside the arena's
/// `Agent` boundary; deterministic (argmax) so evaluations reproduce.
pub struct PolicyAgent<'a> {
    driver: &'a PolicyDriver,
    encoder: &'a Encoder,
}

impl<'a> PolicyAgent<'a> {
    /// Builds a policy agent over a driver and encoder.
    #[must_use]
    pub const fn new(driver: &'a PolicyDriver, encoder: &'a Encoder) -> Self {
        Self { driver, encoder }
    }
}

impl Agent for PolicyAgent<'_> {
    fn name(&self) -> &'static str {
        "policy"
    }

    fn decide(
        &mut self,
        view: &GameView,
        _own_deck: &[CardDefinitionId],
        _knowledge: &lorcana_arena::Knowledge,
        legal: &[lorcana_arena::LegalAction],
    ) -> usize {
        let observation = EpisodeObservation {
            view: view.clone(),
            legal: legal.to_vec(),
            actor: view.players.active(),
            turn: view.turn.number,
        };
        // The driver's deterministic path, not a hand-rolled forward: the
        // driver reuses its precomputed card-table inputs, while a
        // separate forward here rebuilt the full table tensor on every
        // decision. That per-decision rebuild was the checkpoint eval's
        // dominant allocation, and its churn ratcheted the eval loop's
        // RSS ~25 MB per eval-game on a constrained host (the
        // 2026-12-29 promotion attempt's SIGKills).
        self.driver.decide(self.encoder, &observation, 0, 0, true).index
    }
}

/// Builds the per-game seat decks: the policy seat keeps its assigned
/// deck; the opponent seat plays the anchor's decklist when one is set
/// (the heuristic pilots it, design D5), else its own assigned deck.
/// This map is exactly what `TurnMachine::setup` places into the seats.
#[must_use]
pub fn matchup_decks(
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    policy_first: bool,
    anchor: Option<&AnchorDeck>,
) -> BTreeMap<PlayerId, Vec<CardDefinitionId>> {
    // The harness corpus is strictly two-seat: the policy's seat index
    // picks player 1 or 2 (`usize::from(!policy_first)`), the opponent
    // seat takes the other.
    let policy_id = PlayerId::new(u64::from(!policy_first) + 1);
    let opponent_id = PlayerId::new(u64::from(policy_first) + 1);
    let mut matchup = decks.clone();
    if let Some(anchor) = anchor {
        matchup.insert(opponent_id, anchor.decklist());
    }
    debug_assert!(matchup.contains_key(&policy_id), "the policy seat always has a deck");
    matchup
}

/// Plays one game: the policy against `opponent`, `policy_first` naming
/// the policy's seat. With `anchor` set the opponent seat plays the
/// anchor's decklist, piloted by the heuristic. Returns whether the
/// policy won.
///
/// Deliberately main-thread: a watcher-guided variant ran each game on
/// its own scoped thread to release the game's allocator arena at game
/// end, but glibc caches thread arenas instead of freeing them, so 48
/// sequential game arenas summed to a ~3,445 MB eval spike — worse than
/// the main-thread path's bounded 2,719 MB (see
/// `runs/witness-after-*`). What actually bounds the eval loop is the
/// churn reduction below plus the driver-path fix: the first eval
/// extends the heap once to its working set, and every later eval
/// reuses it flat.
#[expect(
    clippy::too_many_arguments,
    reason = "the game's seat setup is one coherent call: drivers, seed, seating, corpus, and deck lists"
)]
fn play_game(
    driver: &PolicyDriver,
    encoder: &Encoder,
    opponent: Opponent,
    seed: u64,
    policy_first: bool,
    players: &[Player],
    definitions: &[CardDefinition],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    anchor: Option<&AnchorDeck>,
) -> Result<bool, EpisodeError> {
    let mut policy_agent = PolicyAgent::new(driver, encoder);
    let mut opponent_agent: Box<dyn Agent> = match opponent {
        Opponent::Random => Box::new(RandomAgent::new(seed, usize::from(!policy_first))),
        Opponent::Heuristic => Box::new(HeuristicAgent::new()),
    };
    let mut agents: [&mut dyn Agent; 2] = if policy_first {
        [&mut policy_agent, opponent_agent.as_mut()]
    } else {
        [opponent_agent.as_mut(), &mut policy_agent]
    };
    let matchup = matchup_decks(decks, policy_first, anchor);
    // Lazy per-game clone: `TurnMachine::setup` consumes the definitions
    // one at a time, so materializing an owned catalog `Vec` per game
    // (`definitions.to_vec()`) allocated and freed an extra whole-catalog
    // block on every eval game for no benefit.
    let record = run(
        seed,
        players,
        definitions.iter().cloned(),
        &matchup,
        &mut agents,
        &EpisodeConfig::default(),
    )?;
    let policy_seat = usize::from(!policy_first);
    let policy_id = players.get(policy_seat).map_or(PlayerId::new(1), Player::id);
    Ok(record.result.winner == policy_id)
}

/// Evaluates the current policy against both reference agents over the
/// fixed mirrored corpus, enforcing the staged gates.
///
/// `metrics` carries the trainer's last update for the G0 sanity gate;
/// `None` marks G0 not applicable (an untrained model can still be
/// measured, just not promoted).
///
/// # Errors
///
/// Returns [`EpisodeError`] when a corpus episode fails loudly.
#[expect(
    clippy::too_many_lines,
    reason = "the evaluation's reference-opponent games, anchor games, gates, and report read as one sequence"
)]
pub fn evaluate(
    driver: &PolicyDriver,
    encoder: &Encoder,
    config: &EvalConfig,
    metrics: Option<UpdateMetrics>,
    players: &[Player],
    definitions: &[CardDefinition],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
) -> Result<EvalReport, EpisodeError> {
    let mut wins = [0usize; 2];
    for index in 0..config.games_per_opponent {
        for (slot, opponent) in [Opponent::Random, Opponent::Heuristic].into_iter().enumerate() {
            let seed = mix_corpus(config.seed, index, slot);
            for policy_first in [true, false] {
                if play_game(
                    driver,
                    encoder,
                    opponent,
                    seed,
                    policy_first,
                    players,
                    definitions,
                    decks,
                    None,
                )? {
                    wins[slot] += 1;
                }
            }
        }
    }
    let total = config.games_per_opponent * 2;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the corpus size is small; the cast cannot truncate"
    )]
    let rate = |wins: usize| f64::from(wins as u32) / f64::from(total as u32);
    let mut win_rates = BTreeMap::new();
    win_rates.insert("random".to_owned(), rate(wins[0]));
    win_rates.insert("heuristic".to_owned(), rate(wins[1]));
    let mut games = BTreeMap::new();
    games.insert("random".to_owned(), total);
    games.insert("heuristic".to_owned(), total);

    // Anchor games: the policy keeps its deck, the heuristic pilots the
    // anchor deck, both turn orders (design D5). The anchor slot space
    // starts after the reference opponents so seeds never collide.
    let tally = run_anchor_games(driver, encoder, config, players, definitions, decks)?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the corpus size is small; the cast cannot truncate"
    )]
    let anchor_rate = |anchor: &AnchorDeck| {
        let wins = tally.wins.get(anchor.hash()).copied().unwrap_or(0);
        let games = tally.games.get(anchor.hash()).copied().unwrap_or(0);
        f64::from(wins as u32) / f64::from(games as u32)
    };
    let anchor_win_rates: BTreeMap<String, f64> = config
        .anchors
        .iter()
        .map(|anchor| (anchor.hash().to_owned(), anchor_rate(anchor)))
        .collect();

    // Per-strategy breakdown (design D6): each anchor's structural
    // strategy from the behavioral classifier, win rates games-weighted
    // per label.
    let labels = anchor_labels(&config.anchors, definitions);
    let mut anchor_strategies: BTreeMap<String, String> = BTreeMap::new();
    let mut strategy_totals: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for anchor in &config.anchors {
        let Some(label) = labels.get(anchor.hash()) else { continue };
        anchor_strategies.insert(anchor.hash().to_owned(), label.as_str().to_owned());
        let wins = tally.wins.get(anchor.hash()).copied().unwrap_or(0);
        let games = tally.games.get(anchor.hash()).copied().unwrap_or(0);
        let totals = strategy_totals.entry(label.as_str()).or_default();
        totals.0 += wins;
        totals.1 += games;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "per-strategy game counts convert to a float rate at the reporting boundary"
    )]
    let strategy_win_rates: BTreeMap<String, f64> = strategy_totals
        .into_iter()
        .filter(|(_, (_, games))| *games > 0)
        .map(|(label, (wins, games))| (label.to_owned(), wins as f64 / games as f64))
        .collect();

    let sanity = metrics.map(|metrics| {
        metrics.policy_loss.is_finite()
            && metrics.value_loss.is_finite()
            && metrics.entropy.is_finite()
            && metrics.approximate_kl.abs() < 1.0
    });
    let vs_anchors = if config.anchors.is_empty() {
        None
    } else {
        #[expect(
            clippy::cast_precision_loss,
            reason = "corpus sizes are small; the ratio only feeds a threshold compare"
        )]
        let corpus_rate = tally.wins.values().sum::<usize>() as f64
            / tally.games.values().sum::<usize>().max(1) as f64;
        Some(corpus_rate >= 0.55)
    };
    let vs_anchors_provisional = !config.anchors.is_empty() && config.anchors.len() < 3;
    let gate_states = GateStates {
        sanity,
        vs_random: Some(win_rates["random"] >= 0.90),
        vs_heuristic: Some(win_rates["heuristic"] >= 0.50),
        vs_anchors,
        vs_anchors_provisional,
    };
    let promoted = gate_states.sanity.unwrap_or(false) && gate_states.vs_random.unwrap_or(false);
    let corpus_anchors = if config.anchors.is_empty() {
        String::new()
    } else {
        format!("+{}a", config.anchors.len())
    };
    Ok(EvalReport {
        win_rates,
        games,
        gates: gate_states,
        corpus_id: format!(
            "smoke-v1:{}x{}{corpus_anchors}",
            config.seed, config.games_per_opponent
        ),
        checkpoint_identity: driver.table().vocabulary().content_sha256().to_owned(),
        promoted,
        anchor_win_rates,
        anchor_games: tally.games,
        anchor_strategies,
        strategy_win_rates,
    })
}

/// Each anchor's structural strategy label from the behavioral
/// classifier (composition-measured, deterministic per decklist).
fn anchor_labels(
    anchors: &[AnchorDeck],
    definitions: &[CardDefinition],
) -> BTreeMap<String, StrategyLabel> {
    anchors
        .iter()
        .map(|anchor| {
            let measures = deck_measures(anchor.cards.iter().filter_map(|(id, count)| {
                definitions
                    .iter()
                    .find(|definition| &definition.id == id)
                    .map(|definition| (definition, *count))
            }));
            (anchor.hash().to_owned(), classify(&measures, None))
        })
        .collect()
}

/// The corpus's deterministic game seed per index and opponent slot.
const fn mix_corpus(seed: u64, index: usize, slot: usize) -> u64 {
    seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (slot as u64).wrapping_mul(0xD1B5_4A32_D192_ED03)
}

/// The anchor corpus's per-hash tallies.
#[derive(Default)]
struct AnchorTally {
    /// Games won by the policy per anchor hash.
    wins: BTreeMap<String, usize>,
    /// Games played per anchor hash.
    games: BTreeMap<String, usize>,
}

/// Runs the anchor corpus: per anchor, `games_per_opponent` mirrored
/// games (the policy keeps its deck, the heuristic pilots the anchor
/// deck, both turn orders).
fn run_anchor_games(
    driver: &PolicyDriver,
    encoder: &Encoder,
    config: &EvalConfig,
    players: &[Player],
    definitions: &[CardDefinition],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
) -> Result<AnchorTally, EpisodeError> {
    let mut tally = AnchorTally::default();
    for (anchor_index, anchor) in config.anchors.iter().enumerate() {
        let slot = 2 + anchor_index;
        for index in 0..config.games_per_opponent {
            let seed = mix_corpus(config.seed, index, slot);
            for policy_first in [true, false] {
                if play_game(
                    driver,
                    encoder,
                    Opponent::Heuristic,
                    seed,
                    policy_first,
                    players,
                    definitions,
                    decks,
                    Some(anchor),
                )? {
                    *tally.wins.entry(anchor.hash().to_owned()).or_default() += 1;
                }
                *tally.games.entry(anchor.hash().to_owned()).or_default() += 1;
            }
        }
    }
    Ok(tally)
}

impl EvalReport {
    /// The vs-heuristic game counts behind the report: `(wins, games)`.
    /// The promotion gate accumulates them as an outcome sequence
    /// (design D1 of the `harden-training-loop` change); the win count
    /// round-trips exactly through the report's rate for corpus sizes an
    /// evaluation produces. A report without heuristic games counts as
    /// zero games.
    #[must_use]
    pub fn heuristic_game_counts(&self) -> (usize, usize) {
        let games = self.games.get("heuristic").copied().unwrap_or(0);
        if games == 0 {
            return (0, 0);
        }
        let rate = self.win_rates.get("heuristic").copied().unwrap_or(0.0);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the corpus size converts to a float rate at the reporting boundary"
        )]
        let total = games as f64;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the rounded product is a non-negative whole game count within the corpus size"
        )]
        let wins = (rate * total).round() as usize;
        // A corrupt report's rate above 1 never inflates the count past
        // the games actually played.
        (wins.min(games), games)
    }
}

/// The promoted best checkpoint's record: the evaluation report and the
/// iteration that produced it. Serialized as `<run>/best/best.json`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct BestCheckpoint {
    /// The run iteration whose checkpoint was promoted.
    pub iteration: usize,
    /// The promoted evaluation report.
    pub report: EvalReport,
}

/// Tracks the promoted best evaluation — the incumbent record under the
/// run's `best/` directory, restored on resume — so the runner retains
/// the checkpoint that leads the snapshot opponent pool for rollouts.
/// The promotion *decision* is the trainer's SPRT gate
/// ([`crate::trainer::PpoTrainer::promotion_verdict`], design D1 of the
/// `harden-training-loop` change); this tracker owns the record and its
/// `best.json` artifact.
#[derive(Clone, Debug, Default)]
pub struct BestTracker {
    best: Option<BestCheckpoint>,
}

impl BestTracker {
    /// An empty tracker; the run's first promotion writes it.
    #[must_use]
    pub const fn new() -> Self {
        Self { best: None }
    }

    /// Restores the tracker from a previously written `best.json`, so a
    /// resumed run keeps promoting only against the recorded best
    /// instead of re-promoting its first evaluation.
    ///
    /// # Errors
    ///
    /// Returns an error message when the file exists but cannot be read
    /// or parsed.
    pub fn load(dir: &Path) -> Result<Option<Self>, String> {
        let path = dir.join("best.json");
        if !path.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let best: BestCheckpoint = serde_json::from_str(&text)
            .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
        Ok(Some(Self { best: Some(best) }))
    }

    /// Records a promoted evaluation and writes `best.json` under `dir`
    /// (the run's `best/` directory). Callers write the model checkpoint
    /// into the same directory before committing.
    ///
    /// # Errors
    ///
    /// Returns an error message when the record cannot be serialized or
    /// the file cannot be written.
    pub fn commit(
        &mut self,
        dir: &Path,
        iteration: usize,
        report: EvalReport,
    ) -> Result<(), String> {
        let record = BestCheckpoint { iteration, report };
        let json = serde_json::to_string_pretty(&record)
            .map_err(|error| format!("best report: {error}"))?;
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
        let path = dir.join("best.json");
        std::fs::write(&path, json)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        self.best = Some(record);
        Ok(())
    }

    /// The best checkpoint recorded so far, if any.
    #[must_use]
    pub const fn best(&self) -> Option<&BestCheckpoint> {
        self.best.as_ref()
    }
}

#[cfg(test)]
mod tests {
    //! The eval agent's inference path. The checkpoint eval's memory
    //! retention (watcher evidence from the 2026-12-29 promotion attempt:
    //! RSS 1,474 MB across training → 2,958 MB after one 48-game eval,
    //! never returned — ~26 MB per eval-game) lived in the agent's
    //! hand-rolled forward, which rebuilt the full card-table tensor on
    //! every decision. The fix routes the agent through the driver's
    //! deterministic path, which reuses its precomputed table inputs;
    //! this module pins that routing.

    use std::collections::BTreeMap;

    use super::*;
    use burn::prelude::*;

    use lorcana_core::state::game::TurnState;
    use lorcana_core::state::id::{CardInstanceId, ObjectInstanceId};
    use lorcana_core::turn::TurnCommand;
    use lorcana_encoding::CardVocabulary;

    use crate::{CardTable, PlayPolicyConfig};

    /// A driver and encoder over the committed vocabulary. The table
    /// keeps its full vocabulary-shaped row count (the allocation shape
    /// the eval loop runs against); the rows themselves are not under
    /// test, so no card catalog is loaded.
    fn driver_and_encoder() -> (PolicyDriver, Encoder) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fixtures")
            .join("vocab")
            .join("card-vocab.ron");
        let text = std::fs::read_to_string(&path).expect("vocab fixture exists");
        let vocabulary: CardVocabulary = ron::from_str(&text).expect("vocab parses");
        vocabulary.verify().expect("committed vocabulary verifies");
        let definitions = BTreeMap::new();
        let encoder = Encoder::new(vocabulary.clone(), &definitions).expect("encoder builds");
        let table = CardTable::new(&vocabulary, &BTreeMap::new());
        let policy = PlayPolicyConfig::from_table(&table).init(&Device::flex());
        let driver = PolicyDriver::new(policy, table, &Device::flex());
        (driver, encoder)
    }

    /// A command-action decision surface: four turn commands over
    /// unknown references (the table's unknown row), exercising the
    /// same encode → batch → forward path a corpus game runs.
    fn surface() -> (GameView, Vec<lorcana_arena::LegalAction>) {
        let player = PlayerId::new(1);
        let view = GameView {
            players: lorcana_core::state::PlayerOrder::new(vec![player, PlayerId::new(2)])
                .expect("two players"),
            turn: TurnState::new(player),
            lore: BTreeMap::new(),
            instances: BTreeMap::new(),
            objects: BTreeMap::new(),
            modifiers: Vec::new(),
        };
        let legal = vec![
            lorcana_arena::LegalAction::Command(TurnCommand::Ink { card: CardInstanceId::new(1) }),
            lorcana_arena::LegalAction::Command(TurnCommand::PlayCard {
                card: CardInstanceId::new(2),
                option: None,
                shift_target: None,
                enter_exerted: false,
            }),
            lorcana_arena::LegalAction::Command(TurnCommand::Quest {
                object: ObjectInstanceId::new(1),
            }),
            lorcana_arena::LegalAction::Command(TurnCommand::EndTurn { player }),
        ];
        (view, legal)
    }

    #[test]
    fn the_eval_agent_decides_through_the_driver() {
        let (driver, encoder) = driver_and_encoder();
        let (view, legal) = surface();
        let observation = EpisodeObservation {
            view: view.clone(),
            legal: legal.clone(),
            actor: view.players.active(),
            turn: view.turn.number,
        };
        let mut agent = PolicyAgent::new(&driver, &encoder);
        let agent_index = agent.decide(&view, &[], &lorcana_arena::Knowledge::default(), &legal);
        let driver_index = driver.decide(&encoder, &observation, 0, 0, true).index;
        assert!(agent_index < legal.len(), "the agent chose outside the enumeration");
        assert_eq!(
            agent_index, driver_index,
            "the eval agent must decide with the driver's deterministic path"
        );
    }
}
