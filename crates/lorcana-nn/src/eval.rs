//! The evaluation harness: fixed-seed mirrored-seat win rates against the
//! arena's reference agents, with the staged gates (G0 sanity, G1 ≥ 90%
//! vs random, G2 ≥ 50% vs heuristic) enforced and reported.
//!
//! Every game runs twice — once per seat assignment — so a seat
//! advantage cannot flatter the policy. The corpus identifier names the
//! seeds, so any report is reproducible from it.

use std::collections::BTreeMap;
use std::path::Path;

use lorcana_arena::{run, Agent, EpisodeConfig, EpisodeError, HeuristicAgent, RandomAgent};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::Encoder;

use crate::environment::EpisodeObservation;
use crate::policy::{encode_observation, PolicyDriver};
use crate::trainer::UpdateMetrics;
use crate::{card_table_inputs, decision_batch};

/// The evaluation profile.
#[derive(Clone, Copy, Debug)]
pub struct EvalConfig {
    /// The games per opponent, before seat mirroring doubles them.
    pub games_per_opponent: usize,
    /// The corpus master seed; game seeds derive from it deterministically.
    pub seed: u64,
}

impl EvalConfig {
    /// The smoke-corpus profile.
    #[must_use]
    pub const fn smoke() -> Self {
        Self { games_per_opponent: 4, seed: 0xE0 }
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
        let decision = encode_observation(self.encoder, self.driver.table(), &observation);
        let device = self.driver.device();
        let (state, actions) = decision_batch(self.driver.table(), &decision, &device);
        let output = self.driver.policy().forward(
            &card_table_inputs(self.driver.table(), &device),
            &state,
            &actions,
        );
        let probs = flatten(&output.probs);
        if probs.is_empty() {
            return 0;
        }
        probs.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(index, _)| index)
    }
}

/// Flattens an f32 tensor; an extraction failure leaves an empty vector
/// and the caller falls back to the first action.
#[expect(
    clippy::expect_used,
    reason = "extracting f32 from an f32 tensor cannot fail; a failure is a backend defect, not caller input"
)]
fn flatten(tensor: &burn::prelude::Tensor<2>) -> Vec<f32> {
    tensor.to_data().as_slice::<f32>().expect("f32 tensor").to_vec()
}

/// Plays one game: the policy against `opponent`, `policy_first` naming
/// the policy's seat. Returns whether the policy won.
#[allow(clippy::too_many_arguments)]
fn play_game(
    driver: &PolicyDriver,
    encoder: &Encoder,
    opponent: Opponent,
    seed: u64,
    policy_first: bool,
    players: &[Player],
    definitions: &[CardDefinition],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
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
    let record =
        run(seed, players, definitions.to_vec(), decks, &mut agents, &EpisodeConfig::default())?;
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

    let sanity = metrics.map(|metrics| {
        metrics.policy_loss.is_finite()
            && metrics.value_loss.is_finite()
            && metrics.entropy.is_finite()
            && metrics.approximate_kl.abs() < 1.0
    });
    let gate_states = GateStates {
        sanity,
        vs_random: Some(win_rates["random"] >= 0.90),
        vs_heuristic: Some(win_rates["heuristic"] >= 0.50),
    };
    let promoted = gate_states.sanity.unwrap_or(false) && gate_states.vs_random.unwrap_or(false);
    Ok(EvalReport {
        win_rates,
        games,
        gates: gate_states,
        corpus_id: format!("smoke-v1:{}x{}", config.seed, config.games_per_opponent),
        checkpoint_identity: driver.table().vocabulary().content_sha256().to_owned(),
        promoted,
    })
}

/// The corpus's deterministic game seed per index and opponent slot.
const fn mix_corpus(seed: u64, index: usize, slot: usize) -> u64 {
    seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (slot as u64).wrapping_mul(0xD1B5_4A32_D192_ED03)
}

impl EvalReport {
    /// Whether this report improves on `best`: strictly higher
    /// vs-heuristic win rate, ties broken by vs-random.
    ///
    /// # Panics
    ///
    /// Panics when either report lacks the `heuristic` or `random`
    /// win-rate key; reports produced by [`evaluate`] always carry both.
    #[must_use]
    pub fn beats(&self, best: &EvalReport) -> bool {
        let key = |report: &Self| (report.win_rates["heuristic"], report.win_rates["random"]);
        key(self) > key(best)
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

/// Tracks the best evaluation seen so far — vs-heuristic win rate,
/// ties broken by vs-random — so the runner can retain a second
/// checkpoint under the run's `best/` directory. That directory doubles
/// as the snapshot opponent pool for rollouts.
#[derive(Clone, Debug, Default)]
pub struct BestTracker {
    best: Option<BestCheckpoint>,
}

impl BestTracker {
    /// An empty tracker; the first evaluation is always promoted.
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

    /// Whether `report` improves on the best recorded evaluation; the
    /// first evaluation always does.
    #[must_use]
    pub fn should_promote(&self, report: &EvalReport) -> bool {
        self.best.as_ref().map_or(true, |best| report.beats(&best.report))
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
