//! The PPO trainer: parallel self-play workers on the current policy, an
//! on-policy rollout buffer with GAE, clipped-objective updates with an
//! entropy bonus and gradient clipping, and deterministic
//! checkpoint/resume.
//!
//! The loop is hand-rolled on burn tensors (the recorded task-1 decision):
//! workers are scoped threads per iteration, each cloning the current
//! policy — the per-iteration respawn is the weight-sync cadence (design
//! D5/D7). Every sampling draw is keyed by
//! (run seed, iteration, episode, step), so a run resumes to the same
//! trajectory from its checkpoint.
//!
//! The non-learner seat can be handed to a snapshot opponent pool: per
//! episode, a seeded draw picks (with `snapshot_probability`) a random
//! policy from `opponent_pool` to play seat 2 while seat 1 — the learner
//! — keeps the current policy, and only the learner's transitions enter
//! the buffer. An empty, missing, or malformed pool degrades to mirror
//! self-play.
//!
//! Two guardrails halt the run loudly instead of letting it wander
//! (design D1/D2 of the `harden-training-loop` change): an iteration whose
//! entropy falls below [`PpoConfig::entropy_floor`] aborts with the
//! pre-halt checkpoint preserved, and checkpoint promotion is gated by an
//! exact binomial SPRT over the accumulated vs-heuristic outcome window,
//! which persists in the run cursor so a resume continues the window.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use burn::optim::grad_clipping::GradientClippingConfig;
use burn::optim::{AdamConfig, GradientsParams, ModuleOptimizer};
use burn::prelude::*;

use burn::rl::Environment as _;
use lorcana_arena::{
    win_rate_to_elo_diff, Decision, EpisodeConfig, EpisodeError, Outcome, Sprt, SprtConfig,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::game::GameResult;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, DecisionFeatures, Encoder, FEATURE_SCHEMA_VERSION};

use crate::buffer::{RolloutBuffer, TransitionRecord};
use crate::environment::EpisodeEnvironment;
use crate::policy::{mix, uniform_01, PolicyDriver};
use crate::{card_table_inputs, decisions_batch, CardTable, PlayPolicy, PolicyOutput};

/// PPO hyperparameters and the run profile.
#[derive(Clone, Debug)]
pub struct PpoConfig {
    /// The discount factor.
    pub gamma: f32,
    /// The GAE trade-off between bias and variance.
    pub lambda: f32,
    /// The clipped-surrogate epsilon.
    pub clip_epsilon: f32,
    /// The entropy-bonus weight.
    pub entropy_bonus: f32,
    /// The value-loss weight.
    pub value_weight: f32,
    /// The lore auxiliary-head weight.
    pub lore_weight: f32,
    /// The game-end auxiliary-head weight.
    pub end_reason_weight: f32,
    /// The Adam learning rate.
    pub learning_rate: f64,
    /// The PPO epochs per iteration.
    pub epochs: usize,
    /// The minibatch size (transitions).
    pub minibatch_size: usize,
    /// The gradient-norm clip.
    pub grad_clip: f32,
    /// The KL estimate above which an update aborts its remaining
    /// minibatches and epochs (the early-stop guardrail). `None` disables
    /// the guardrail. The default 0.03 sits inside the healthy 0.02–0.04
    /// range observed across both training runs, so the early-stop fires
    /// the moment an update leaves the band — the 2026-12-29 attempt
    /// showed the old 0.05 cap (tuned pre-Set-3) let drift accumulate
    /// across minibatches until the policy diverged past iteration ~300
    /// (the 2026-12-18 record's queued "per-iteration KL target tuning"
    /// follow-up).
    pub target_kl: Option<f32>,
    /// The per-episode probability that the non-learner seat plays a
    /// policy drawn from [`PpoConfig::opponent_pool`] instead of the
    /// mirror. In `[0, 1]`.
    pub snapshot_probability: f32,
    /// The directory holding the snapshot opponent pool; `None` keeps
    /// pure mirror self-play. A missing or empty pool behaves the same.
    pub opponent_pool: Option<PathBuf>,
    /// The entropy band's lower edge (design D2 of the
    /// `harden-training-loop` change): when an iteration's mean entropy
    /// falls below it, the trainer halts loudly with the pre-halt
    /// checkpoint preserved, and resume-with-tuning is the recovery
    /// path. `None` disables the halt. The default 0.25 sits under the
    /// healthy 0.35–0.9 band observed across both training runs.
    pub entropy_floor: Option<f32>,
    /// The entropy band's upper edge as an early warning (the 2026-12-18
    /// record's queued "entropy monitoring beyond the floor" follow-up):
    /// when an iteration's mean entropy exceeds it, the trainer logs a
    /// warning naming the value. Logged behavior only — unlike
    /// [`PpoConfig::entropy_floor`] this never halts the run; the 2026-12-29
    /// attempt's divergence (entropy 0.55 → 1.694) is what an operator
    /// needs to see coming. `None` disables the warning. The default 1.0
    /// sits just above the healthy 0.35–0.9 band.
    pub entropy_ceiling: Option<f32>,
    /// The promotion SPRT's false-accept rate (design D1): the
    /// probability of promoting a challenger that merely matches the
    /// incumbent.
    pub sprt_alpha: f64,
    /// The promotion SPRT's false-reject rate (design D1): the
    /// probability of never promoting a challenger that is +25 Elo
    /// better than the incumbent.
    pub sprt_beta: f64,
    /// Self-play episodes collected per iteration.
    pub episodes_per_iteration: usize,
    /// Parallel worker threads.
    pub workers: usize,
    /// The run's master seed.
    pub seed: u64,
}

impl PpoConfig {
    /// The smoke-run profile: small enough for a laptop, complete enough
    /// to exercise every loop path. Retuned 2026-12-29 for the
    /// 816-definition action space (see the
    /// `tune-ppo-for-current-vocabulary` design note): the pre-Set-3
    /// values stalled at 48% vs heuristic and diverged past iteration
    /// ~300 (entropy 0.55 → 1.694).
    #[must_use]
    pub fn smoke(seed: u64) -> Self {
        Self {
            gamma: 0.99,
            lambda: 0.95,
            clip_epsilon: 0.2,
            // The bonus weight is cut 0.01 → 0.003: on 816 definitions
            // the softmax already explores structurally, and 0.01 let
            // the bonus gradient overpower a noisy advantage signal —
            // the recorded divergence.
            entropy_bonus: 0.003,
            value_weight: 0.5,
            lore_weight: 0.05,
            end_reason_weight: 0.05,
            // 3.0e-4 → 2.5e-4: the 2026-12-29 run peaked at ~iteration
            // 100 and declined — a step-size symptom on top of drift;
            // with doubled episode volume and one more epoch the
            // learning speed per wall-clock is preserved.
            learning_rate: 2.5e-4,
            // 2 → 3: more signal per collected trajectory (collection is
            // the wall-clock bottleneck); the tighter KL target aborts
            // the extra epoch when drift leaves the healthy band.
            epochs: 3,
            minibatch_size: 32,
            grad_clip: 0.5,
            // 0.05 → 0.03: inside the healthy 0.02–0.04 KL band, so the
            // early-stop bounds accumulated drift, not just single
            // updates (the 2026-12-18 record's queued follow-up).
            target_kl: Some(0.03),
            snapshot_probability: 0.25,
            opponent_pool: None,
            entropy_floor: Some(0.25),
            // Early warning above the healthy 0.35–0.9 band; logged
            // only, never halts (the floor owns the halt contract).
            entropy_ceiling: Some(1.0),
            sprt_alpha: 0.05,
            sprt_beta: 0.05,
            // 8 → 16: halves the gradient variance per update — the
            // common root of both recorded failure modes (a noisy
            // advantage makes the entropy bonus relatively louder and
            // the policy peak noisy and early).
            episodes_per_iteration: 16,
            workers: 2,
            seed,
        }
    }

    /// The daytime profile: courteous for a laptop in active use — two
    /// workers, the same episode volume per iteration as the smoke run,
    /// with the iteration count owned by the runner's time cap.
    #[must_use]
    pub fn day(seed: u64) -> Self {
        Self { episodes_per_iteration: 12, workers: 2, ..Self::smoke(seed) }
    }
}

/// The batched PPO inputs for one minibatch.
struct Minibatch {
    features: Vec<DecisionFeatures>,
    chosen: Vec<usize>,
    old_log_probs: Vec<f32>,
    advantages: Vec<f32>,
    returns: Vec<f32>,
}

/// One worker episode's output.
pub struct EpisodeOutput {
    /// The episode's transitions, in order.
    pub transitions: Vec<TransitionRecord>,
    /// The episode's outcome.
    pub result: GameResult,
    /// Each seat's lore at episode end.
    pub final_lore: BTreeMap<PlayerId, u32>,
}

/// Why a training iteration aborted. Every variant is a loud halt: the
/// on-disk checkpoint stays the pre-halt state, and a resume replays the
/// offending iteration deterministically.
#[derive(Debug)]
pub enum TrainingError {
    /// A worker episode failed.
    Episode(EpisodeError),
    /// An iteration's entropy fell below [`PpoConfig::entropy_floor`]
    /// (design D2 of the `harden-training-loop` change).
    EntropyFloor {
        /// The one-based number of the offending iteration — the runner's
        /// progress log names the same number.
        iteration: usize,
        /// The observed mean entropy.
        entropy: f32,
        /// The configured floor the entropy fell below.
        floor: f32,
    },
}

impl From<EpisodeError> for TrainingError {
    fn from(error: EpisodeError) -> Self {
        Self::Episode(error)
    }
}

impl fmt::Display for TrainingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Episode(error) => write!(f, "{error}"),
            Self::EntropyFloor { iteration, entropy, floor } => write!(
                f,
                "iteration {iteration}: entropy {entropy:.3} fell below the floor {floor:.3} — \
                 halting before the policy drifts further; the last checkpoint is the pre-halt \
                 state, so resume from it after raising `entropy_floor` or the entropy bonus"
            ),
        }
    }
}

impl std::error::Error for TrainingError {}

/// The PPO trainer over one model, card table, and encoder.
pub struct PpoTrainer {
    /// The run profile.
    pub config: PpoConfig,
    /// The current policy and its inputs.
    pub driver: PolicyDriver,
    /// The feature encoder (vocabulary + definitions).
    pub encoder: Encoder,
    /// The Adam optimizer with gradient clipping.
    optimizer: ModuleOptimizer,
    /// The iteration cursor.
    pub iteration: usize,
    /// Diagnostics from the last update.
    pub last_metrics: Option<UpdateMetrics>,
    /// The transitions collected by the most recent iteration, after the
    /// learner-seat filter.
    last_transitions: Vec<TransitionRecord>,
    /// The promotion window's outcome sequence (design D1 of the
    /// `harden-training-loop` change): the vs-heuristic results
    /// accumulated since the incumbent was set. Persisted in the run
    /// cursor so a resume continues the window.
    promotion_window: Vec<Outcome>,
}

/// Losses and statistics from one PPO update.
#[derive(Clone, Copy, Debug)]
pub struct UpdateMetrics {
    /// The clipped policy loss.
    pub policy_loss: f32,
    /// The value loss.
    pub value_loss: f32,
    /// The mean entropy over the update.
    pub entropy: f32,
    /// The KL estimate between the behavior and updated policy.
    pub approximate_kl: f32,
    /// How many minibatches were actually applied — fewer than the
    /// planned epochs × chunks count when the KL early-stop fired.
    pub minibatches: usize,
}

/// The incumbent's recorded vs-heuristic baseline, read from
/// `best/best.json` (design D1 of the `harden-training-loop` change):
/// the promotion gate's H0 rate and the game count behind it.
#[derive(Clone, Copy, Debug)]
pub struct IncumbentBaseline {
    /// The incumbent's vs-heuristic win rate.
    pub rate: f64,
    /// The number of games the rate was measured over.
    pub games: usize,
}

/// The promotion gate's verdict for one checkpoint evaluation (design D1
/// of the `harden-training-loop` change).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PromotionVerdict {
    /// The evaluation promotes: no incumbent existed (the run's first
    /// evaluation) or the SPRT decided H1 for the challenger.
    Promote,
    /// The SPRT is undecided: the window keeps accumulating and the
    /// incumbent stands.
    Hold,
    /// The SPRT decided H0: the window resets and the incumbent stands.
    Reject,
}

impl PpoTrainer {
    /// Builds a trainer with a freshly initialized model.
    ///
    /// # Errors
    ///
    /// Returns the encoder's vocabulary verification error.
    pub fn new(
        config: PpoConfig,
        policy: PlayPolicy,
        table: CardTable,
        encoder: Encoder,
        device: &Device,
    ) -> Result<Self, lorcana_encoding::EncodeError> {
        let optimizer = AdamConfig::new()
            .with_grad_clipping(Some(GradientClippingConfig::Norm(config.grad_clip)))
            .init();
        // The Flex-vs-Autodiff device keys are distinct in burn 0.22: a
        // policy initialized on the plain Flex device has untracked
        // params and `backward` panics. Move the policy onto the
        // trainer's autodiff device whatever the caller initialized it
        // on.
        let policy = policy.to_device(device);
        Ok(Self {
            driver: PolicyDriver::new(policy, table, device),
            encoder,
            config,
            optimizer,
            iteration: 0,
            last_metrics: None,
            last_transitions: Vec::new(),
            promotion_window: Vec::new(),
        })
    }

    /// The transitions collected by the most recent iteration, after the
    /// learner-seat filter, in collection order.
    #[must_use]
    pub fn last_transitions(&self) -> &[TransitionRecord] {
        &self.last_transitions
    }

    /// The card table this trainer's model runs against.
    #[must_use]
    pub const fn table(&self) -> &CardTable {
        self.driver.table()
    }

    /// The vocabulary the model and table are bound to.
    #[must_use]
    pub fn vocabulary(&self) -> &CardVocabulary {
        self.driver.table().vocabulary()
    }

    /// The trained policy's driver, for evaluation.
    #[must_use]
    pub fn driver(&self) -> &PolicyDriver {
        &self.driver
    }

    /// The encoder the trainer builds observations with.
    #[must_use]
    pub fn encoder(&self) -> &Encoder {
        &self.encoder
    }

    /// Runs one PPO iteration: parallel workers collect episodes on the
    /// current policy, the buffer computes GAE, and the update runs the
    /// configured epochs over deterministic minibatches.
    ///
    /// # Errors
    ///
    /// Returns [`TrainingError::Episode`] when a worker episode fails
    /// loudly, or [`TrainingError::EntropyFloor`] when the iteration's
    /// entropy falls below [`PpoConfig::entropy_floor`] — a loud halt
    /// that fires before the cursor advances, so the on-disk checkpoint
    /// stays the pre-halt state (design D2).
    #[expect(
        clippy::too_many_lines,
        reason = "the rollout collection, buffer, update, and the two entropy-band guardrails read as one iteration sequence; splitting it would hide the guardrail-before-cursor-advance ordering"
    )]
    pub fn train_iteration(
        &mut self,
        players: &[Player],
        definitions: &[CardDefinition],
        decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    ) -> Result<UpdateMetrics, TrainingError> {
        let episodes = self.config.episodes_per_iteration;
        let workers = self.config.workers.min(episodes);
        let iteration = self.iteration;
        let seed = self.config.seed;
        let pool = pool_snapshots(self.config.opponent_pool.as_deref());
        // Seat 1 is the learner; seat 2 may be handed to a pool snapshot.
        let opponent_seat = players.get(1).map_or(PlayerId::new(2), Player::id);
        let snapshot_probability = self.config.snapshot_probability;
        // One malformed-snapshot warning per iteration, however many
        // episodes draw the broken file.
        let warned_pool = AtomicBool::new(false);

        let mut outputs: Vec<EpisodeOutput> = Vec::with_capacity(episodes);
        {
            let policy = self.driver.policy();
            let table = self.driver.table();
            let encoder = &self.encoder;
            let device = self.driver.device();
            let pool = &pool;
            let warned_pool = &warned_pool;
            let per_worker = episodes.div_ceil(workers);
            let chunk: Vec<Result<Vec<EpisodeOutput>, EpisodeError>> = thread::scope(|scope| {
                let handles: Vec<_> = (0..workers)
                    .map(|worker| {
                        let device = device.clone();
                        scope.spawn(move || {
                            let driver = PolicyDriver::new(policy.clone(), table.clone(), &device);
                            let start = worker * per_worker;
                            let end = (start + per_worker).min(episodes);
                            (start..end)
                                .map(|episode| {
                                    let stream = u64::try_from(iteration)
                                        .unwrap_or(u64::MAX)
                                        .wrapping_mul(10_003)
                                        .wrapping_add(u64::try_from(episode).unwrap_or(u64::MAX));
                                    let episode_seed = mix(seed, stream);
                                    let opponent = select_opponent(
                                        pool,
                                        snapshot_probability,
                                        table,
                                        &device,
                                        episode_seed,
                                        opponent_seat,
                                        warned_pool,
                                    );
                                    let opponent =
                                        opponent.as_ref().map(|(driver, seat)| (driver, *seat));
                                    run_episode(
                                        &driver,
                                        opponent,
                                        encoder,
                                        players,
                                        definitions,
                                        decks,
                                        episode_seed,
                                    )
                                })
                                .collect()
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|handle| match handle.join() {
                        Ok(result) => result,
                        // A panicking worker is a loud abort: the panic
                        // message rode through the join handle.
                        Err(panic) => std::panic::resume_unwind(panic),
                    })
                    .collect()
            });
            for chunk_outputs in chunk {
                for output in chunk_outputs? {
                    outputs.push(output);
                }
            }
        }
        outputs.sort_by_key(|output| {
            output.transitions.first().map_or(0, |transition| transition.decision.turn)
        });
        self.last_transitions =
            outputs.iter().flat_map(|output| output.transitions.iter().cloned()).collect();

        let mut buffer = RolloutBuffer::new();
        let mut bounds: Vec<(usize, usize)> = Vec::with_capacity(outputs.len());
        for output in &outputs {
            let start = buffer.len();
            for transition in &output.transitions {
                buffer.push(transition.clone());
            }
            bounds.push((start, buffer.len()));
            buffer.finalize_episode(start, buffer.len(), output.result, &output.final_lore);
        }
        let targets = buffer.compute_gae(self.config.gamma, self.config.lambda, &bounds);
        let metrics = self.update(&buffer, &targets);
        // The entropy-band halt fires before the cursor advances (design
        // D2): the on-disk checkpoint stays the pre-halt state, and a
        // resume replays this iteration deterministically — the same
        // update reproduces the same sub-floor entropy and halts again.
        if let Some(floor) = self.config.entropy_floor {
            if metrics.entropy < floor {
                return Err(TrainingError::EntropyFloor {
                    iteration: self.iteration + 1,
                    entropy: metrics.entropy,
                    floor,
                });
            }
        }
        // The ceiling is an early warning, not a halt (the 2026-12-18
        // record's queued "entropy monitoring beyond the floor"
        // follow-up): the 2026-12-29 divergence climbed through the
        // healthy band unnoticed — the operator sees it coming here,
        // while the floor keeps owning the loud-halt contract.
        if let Some(ceiling) = self.config.entropy_ceiling {
            if metrics.entropy > ceiling {
                eprintln!(
                    "warning: iteration {}: entropy {:.3} exceeds the ceiling {ceiling:.3} — \
                     the policy is spreading over the action space; watch for divergence",
                    self.iteration + 1,
                    metrics.entropy
                );
            }
        }
        self.iteration += 1;
        self.last_metrics = Some(metrics);
        Ok(metrics)
    }

    /// The promotion window's outcome sequence: the vs-heuristic results
    /// accumulated since the incumbent was set (design D1). Empty after
    /// a promotion (the challenger starts a fresh window as incumbent)
    /// or a decided H0 (the window resets).
    #[must_use]
    pub fn promotion_window(&self) -> &[Outcome] {
        &self.promotion_window
    }

    /// Records one checkpoint evaluation's vs-heuristic outcomes into
    /// the promotion window and returns the promotion gate's verdict
    /// (design D1 of the `harden-training-loop` change).
    ///
    /// The first evaluation of a run — `baseline` is `None`, no
    /// incumbent exists — always promotes. Against an incumbent, the
    /// window's outcomes drive an exact binomial SPRT whose H0 claims
    /// the challenger plays at the incumbent's recorded rate (`elo0 = 0`
    /// relative) and whose H1 claims +25 Elo over it, at the configured
    /// [`PpoConfig::sprt_alpha`] / [`PpoConfig::sprt_beta`] error rates;
    /// only an H1 decision promotes. A decided H0 resets the window with
    /// the incumbent unchanged, so a later challenger starts fresh.
    ///
    /// `wins` and `losses` are the evaluation's vs-heuristic game
    /// results; [`crate::eval::EvalReport::heuristic_game_counts`]
    /// derives them from a report.
    #[must_use]
    pub fn promotion_verdict(
        &mut self,
        baseline: Option<IncumbentBaseline>,
        wins: usize,
        losses: usize,
    ) -> PromotionVerdict {
        let Some(baseline) = baseline else {
            // No incumbent: the promoted evaluation starts the next
            // window empty — its games established the new floor.
            self.promotion_window.clear();
            return PromotionVerdict::Promote;
        };
        self.promotion_window.extend(
            std::iter::repeat(Outcome::Win)
                .take(wins)
                .chain(std::iter::repeat(Outcome::Loss).take(losses)),
        );
        // The recorded rate converts to an absolute Elo bound; an exact
        // 0/1 rate clamps by half a game so the bound stays in the
        // conversion's domain (the same clamp the series estimator
        // documents). The decision is a pure function of the outcome
        // sequence, so the persisted window replays to the same LLR.
        let games = baseline.games.max(1);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the game count converts to a float rate at the promotion boundary"
        )]
        let total = games as f64;
        let rate = baseline.rate.clamp(0.5 / total, 1.0 - 0.5 / total);
        let Some(elo0) = win_rate_to_elo_diff(rate) else {
            // A non-finite recorded rate cannot anchor a hypothesis
            // pair; hold the gate rather than guess a baseline.
            return PromotionVerdict::Hold;
        };
        let mut sprt = Sprt::new(&SprtConfig {
            alpha: self.config.sprt_alpha,
            beta: self.config.sprt_beta,
            elo0,
            elo1: elo0 + PROMOTION_ELO_MARGIN,
        });
        sprt.replay(self.promotion_window.iter().copied());
        match sprt.decision() {
            Decision::H1 => {
                self.promotion_window.clear();
                PromotionVerdict::Promote
            }
            Decision::H0 => {
                self.promotion_window.clear();
                PromotionVerdict::Reject
            }
            Decision::Undecided => PromotionVerdict::Hold,
        }
    }

    /// The clipped-surrogate PPO update over the collected buffer.
    fn update(&mut self, buffer: &RolloutBuffer, targets: &[(f32, f32)]) -> UpdateMetrics {
        let transitions = buffer.transitions();
        let features: Vec<DecisionFeatures> = transitions
            .iter()
            .map(|transition| {
                let mut encoded = encode_decision(&self.encoder, &transition.decision);
                encoded.chosen = transition.decision.chosen;
                encoded
            })
            .collect();
        let advantages: Vec<f32> = targets.iter().map(|(advantage, _)| *advantage).collect();
        let returns: Vec<f32> = targets.iter().map(|(_, return_)| *return_).collect();
        // Advantage normalization per iteration keeps the update scale
        // independent of the reward spread.
        let (mean, std) = statistics(&advantages);
        let norm = |value: f32| if std > 1.0e-6 { (value - mean) / std } else { 0.0 };

        let mut policy_loss = 0.0f32;
        let mut value_loss = 0.0f32;
        let mut entropy = 0.0f32;
        let mut kl = 0.0f32;
        let mut steps = 0usize;

        let stream = u64::try_from(self.iteration).unwrap_or(u64::MAX);
        let order = deterministic_shuffle(transitions.len(), mix(self.config.seed, stream));
        let mut device = Some(self.driver.device());
        'update: for _epoch in 0..self.config.epochs {
            for minibatch in order.chunks(self.config.minibatch_size) {
                let batch: Minibatch = Minibatch {
                    features: minibatch.iter().map(|&index| features[index].clone()).collect(),
                    chosen: minibatch
                        .iter()
                        .map(|&index| transitions[index].decision.chosen)
                        .collect(),
                    old_log_probs: minibatch
                        .iter()
                        .map(|&index| transitions[index].log_prob)
                        .collect(),
                    advantages: minibatch.iter().map(|&index| norm(advantages[index])).collect(),
                    returns: minibatch.iter().map(|&index| returns[index]).collect(),
                };
                let device_ref = device.get_or_insert_with(|| self.driver.device());
                let metrics = self.update_minibatch(&batch, device_ref);
                policy_loss += metrics.policy_loss;
                value_loss += metrics.value_loss;
                entropy += metrics.entropy;
                kl += metrics.approximate_kl;
                steps += 1;
                // Early-stop guardrail: once the policy has drifted past
                // the target KL, further minibatches (this epoch and the
                // remaining epochs) would compound the drift, not
                // correct it.
                if self.config.target_kl.is_some_and(|target| metrics.approximate_kl > target) {
                    break 'update;
                }
            }
            // Epochs after the first use the *updated* policy; the driver
            // already holds it because the optimizer swaps models by value.
        }
        let _ = &mut device;
        #[expect(
            clippy::cast_precision_loss,
            reason = "the update-step count is small; f32 width loss is intended"
        )]
        let count = steps.max(1) as f32;
        UpdateMetrics {
            policy_loss: policy_loss / count,
            value_loss: value_loss / count,
            entropy: entropy / count,
            approximate_kl: kl / count,
            minibatches: steps,
        }
    }

    /// One minibatch's forward + backward + optimizer step.
    fn update_minibatch(&mut self, batch: &Minibatch, device: &Device) -> UpdateMetrics {
        let table_inputs = card_table_inputs(self.driver.table(), device);
        let (state, actions) = decisions_batch(self.driver.table(), &batch.features, device);
        let output: PolicyOutput = self.driver.policy().forward(&table_inputs, &state, &actions);
        let batch_size = batch.features.len();
        let width = output.log_probs.dims()[1];

        // Gather the chosen candidates' log-probs with a one-hot mask.
        let mut mask = vec![0.0f32; batch_size * width];
        for (slot, &chosen) in batch.chosen.iter().enumerate() {
            mask[slot * width + chosen.min(width - 1)] = 1.0;
        }
        let mask = Tensor::<1>::from_floats(mask.as_slice(), device).reshape([batch_size, width]);
        // [B, A] x [B, A] summed over candidates is already [B, 1].
        let new_log_probs = (output.log_probs.clone() * mask.clone()).sum_dim(1);

        let advantages =
            Tensor::<1>::from_floats(batch.advantages.as_slice(), device).reshape([batch_size, 1]);
        let old_log_probs = Tensor::<1>::from_floats(batch.old_log_probs.as_slice(), device)
            .reshape([batch_size, 1]);
        let ratio = (new_log_probs.clone() - old_log_probs.clone()).exp().clamp(0.0f32, 10.0);
        let unclipped = ratio.clone() * advantages.clone();
        let clipped = ratio.clamp(1.0 - self.config.clip_epsilon, 1.0 + self.config.clip_epsilon)
            * advantages;
        let policy_loss = -Tensor::min_pair(unclipped, clipped).mean();

        let returns =
            Tensor::<1>::from_floats(batch.returns.as_slice(), device).reshape([batch_size, 1]);
        let value_loss = (output.value.clone() - returns).powf_scalar(2.0).mean();

        // Entropy over the valid candidates only: padding log-probs are
        // -INF, so they are masked to zero before the p*logp product
        // (0 * -inf would be NaN).
        let invalid = actions.valid.clone().equal(Tensor::zeros_like(&actions.valid));
        let safe_log_probs = output.log_probs.clone().mask_fill(invalid, 0.0);
        let entropy_per = -(output.probs.clone() * safe_log_probs).sum_dim(1).mean();

        let loss = policy_loss.clone() + self.config.value_weight * value_loss.clone()
            - self.config.entropy_bonus * entropy_per.clone();

        let gradients = loss.backward();
        let grads = GradientsParams::from_grads(gradients, self.driver.policy());
        let updated =
            self.optimizer.step(self.config.learning_rate, self.driver.policy().clone(), grads);
        *self.driver.policy_mut() = updated;

        // Diagnostics read off the pre-update tensors.
        let kl_per = scalar(&(old_log_probs.clone() - new_log_probs));
        UpdateMetrics {
            policy_loss: scalar(&policy_loss),
            value_loss: scalar(&value_loss),
            entropy: scalar(&entropy_per),
            approximate_kl: kl_per,
            minibatches: 1,
        }
    }

    /// Writes the checkpoint: model weights (vocabulary-bound), the
    /// optimizer record, and the run cursor.
    ///
    /// # Errors
    ///
    /// Returns the artifact or io error message.
    pub fn checkpoint(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        crate::artifact::save(self.driver.policy(), &dir.join("model.bpk"), self.vocabulary())
            .map_err(|error| error.to_string())?;
        self.optimizer
            .to_record()
            .save(dir.join("optimizer.bpk"))
            .map_err(|error| error.to_string())?;
        let cursor = RunCursor {
            iteration: self.iteration,
            seed: self.config.seed,
            feature_schema_version: FEATURE_SCHEMA_VERSION,
            vocab_sha256: self.vocabulary().content_sha256().to_owned(),
            promotion_window: self.promotion_window.clone(),
        };
        let text = ron::to_string(&cursor).map_err(|error| error.to_string())?;
        std::fs::write(dir.join("cursor.ron"), text).map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Restores a checkpoint's weights, optimizer state, and cursor.
    ///
    /// # Errors
    ///
    /// Returns the artifact or io error message, or a vocabulary-binding
    /// mismatch.
    pub fn resume(&mut self, dir: &Path) -> Result<(), String> {
        let cursor_text =
            std::fs::read_to_string(dir.join("cursor.ron")).map_err(|error| error.to_string())?;
        let cursor: RunCursor = ron::from_str(&cursor_text).map_err(|error| error.to_string())?;
        if cursor.vocab_sha256 != self.vocabulary().content_sha256() {
            return Err(format!(
                "checkpoint vocabulary hash {} does not match the runtime's {}",
                cursor.vocab_sha256,
                self.vocabulary().content_sha256()
            ));
        }
        if cursor.feature_schema_version != FEATURE_SCHEMA_VERSION {
            return Err(format!(
                "checkpoint feature-schema version {} does not match the runtime's {}",
                cursor.feature_schema_version, FEATURE_SCHEMA_VERSION
            ));
        }
        let restored =
            crate::artifact::load(&dir.join("model.bpk"), &self.driver.device(), self.vocabulary())
                .map_err(|error| error.to_string())?;
        *self.driver.policy_mut() = restored;

        let record = burn::optim::OptimizerRecord::load(dir.join("optimizer.bpk"))
            .map_err(|error| error.to_string())?;
        let optimizer = std::mem::replace(
            &mut self.optimizer,
            AdamConfig::new()
                .with_grad_clipping(Some(GradientClippingConfig::Norm(self.config.grad_clip)))
                .init(),
        );
        self.optimizer = optimizer.load_record(record);
        self.iteration = cursor.iteration;
        self.promotion_window = cursor.promotion_window;
        Ok(())
    }
}

/// The resumable run cursor.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RunCursor {
    /// The iteration the checkpoint follows.
    pub iteration: usize,
    /// The run's master seed.
    pub seed: u64,
    /// The feature-schema version the run trained under.
    pub feature_schema_version: u32,
    /// The vocabulary hash the run's model is bound to.
    pub vocab_sha256: String,
    /// The promotion window's outcome sequence (design D1 of the
    /// `harden-training-loop` change): the vs-heuristic results
    /// accumulated since the incumbent was set, so a resume continues
    /// the window. Absent in checkpoints written before the gate
    /// existed; those resume with an empty window.
    #[serde(default)]
    pub promotion_window: Vec<Outcome>,
}

/// Encodes one raw decision record into features.
#[must_use]
pub fn encode_decision(
    encoder: &Encoder,
    record: &lorcana_arena::DecisionRecord,
) -> DecisionFeatures {
    let state = encoder.encode_state(&record.view);
    let actions: Vec<_> =
        record.legal.iter().map(|action| encoder.encode_action(&record.view, action)).collect();
    DecisionFeatures { state, actions, chosen: record.chosen, low_confidence: false }
}

/// Deterministic Fisher-Yates over `len` elements keyed by `stream`.
#[must_use]
pub fn deterministic_shuffle(len: usize, stream: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..len).collect();
    for index in (1..len).rev() {
        let draw = mix(stream, u64::try_from(index).unwrap_or(u64::MAX));
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the modulus is bounded by the buffer length; the cast cannot truncate"
        )]
        let swap = (draw % u64::try_from(index + 1).unwrap_or(u64::MAX)) as usize;
        order.swap(index, swap);
    }
    order
}

/// Reads the first element of a scalar tensor.
#[expect(
    clippy::expect_used,
    reason = "extracting f32 from an f32 tensor cannot fail; a failure is a backend defect, not caller input"
)]
fn scalar<const R: usize>(tensor: &Tensor<R>) -> f32 {
    tensor.to_data().as_slice::<f32>().expect("f32 tensor")[0]
}

/// Mean and population standard deviation.
fn statistics(values: &[f32]) -> (f32, f32) {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the transition count is small; f32 width loss is intended"
    )]
    let count = values.len().max(1) as f32;
    let mean = values.iter().sum::<f32>() / count;
    let variance = values.iter().map(|value| (value - mean) * (value - mean)).sum::<f32>() / count;
    (mean, variance.sqrt())
}

/// Runs one episode, returning its transitions and outcome.
///
/// `opponent` seats the non-learner seat with a pool snapshot's policy;
/// that seat's decisions drive the game but never enter the buffer —
/// only the learner seat's transitions are recorded. `None` is mirror
/// self-play: both seats play `driver` and every transition is recorded.
fn run_episode(
    driver: &PolicyDriver,
    opponent: Option<(&PolicyDriver, PlayerId)>,
    encoder: &Encoder,
    players: &[Player],
    definitions: &[CardDefinition],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    episode_seed: u64,
) -> Result<EpisodeOutput, EpisodeError> {
    let mut environment = EpisodeEnvironment::new(
        episode_seed,
        players,
        definitions.to_vec(),
        decks,
        &EpisodeConfig::default(),
    )?;
    let mut transitions: Vec<TransitionRecord> = Vec::new();
    let mut step = 0usize;
    let outcome = loop {
        let observation = environment.state();
        if observation.legal.is_empty() {
            break environment.result();
        }
        let (acting, learner_transition): (&PolicyDriver, bool) = match opponent {
            Some((opponent_driver, seat)) if observation.actor == seat => (opponent_driver, false),
            _ => (driver, true),
        };
        let sampled = acting.decide(encoder, &observation, step, episode_seed, false);
        if learner_transition {
            transitions.push(TransitionRecord {
                decision: lorcana_arena::DecisionRecord {
                    turn: observation.turn,
                    player: observation.actor,
                    view: observation.view.clone(),
                    legal: observation.legal.clone(),
                    chosen: sampled.index,
                    agent: "policy".to_owned(),
                },
                log_prob: sampled.log_prob,
                value: sampled.value,
                actor: observation.actor,
                reward: 0.0,
                done: false,
                aux: None,
            });
        }
        let result = environment.step_checked(sampled.index)?;
        step += 1;
        if result.done {
            break environment.result();
        }
    };
    let Some(result) = outcome else {
        return Err(EpisodeError::Stuck { step: environment.steps() });
    };
    let final_lore = environment.state().view.lore.clone();
    Ok(EpisodeOutput { transitions, result, final_lore })
}

/// The Elo margin H1 claims over the incumbent's recorded rate (design
/// D1 of the `harden-training-loop` change: `elo1 = +25` relative).
const PROMOTION_ELO_MARGIN: f64 = 25.0;

/// The split-mix streams for the per-episode opponent-pool draws,
/// distinct from the decision-step stream (which counts steps from
/// zero).
const OPPONENT_SELECT_STREAM: u64 = 0x0_BE1;
const OPPONENT_INDEX_STREAM: u64 = 0x0_BE2;

/// Picks one episode's opponent policy: with `probability`, a random
/// snapshot from `pool` plays the given seat; otherwise `None` (both
/// seats mirror the learner policy). A malformed snapshot warns once and
/// falls back to the mirror for this episode — a worker never crashes
/// on the pool.
fn select_opponent(
    pool: &[PathBuf],
    probability: f32,
    table: &CardTable,
    device: &Device,
    episode_seed: u64,
    opponent_seat: PlayerId,
    warned: &AtomicBool,
) -> Option<(PolicyDriver, PlayerId)> {
    if probability <= 0.0 || pool.is_empty() {
        return None;
    }
    if uniform_01(mix(episode_seed, OPPONENT_SELECT_STREAM)) >= probability {
        return None;
    }
    let draw = mix(episode_seed, OPPONENT_INDEX_STREAM);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the modulus is bounded by the pool length; the cast cannot truncate"
    )]
    let index = (draw % u64::try_from(pool.len()).unwrap_or(u64::MAX)) as usize;
    let path = &pool[index];
    match crate::artifact::load(path, device, table.vocabulary()) {
        Ok(policy) => Some((PolicyDriver::new(policy, table.clone(), device), opponent_seat)),
        Err(error) => {
            if !warned.swap(true, Ordering::Relaxed) {
                eprintln!(
                    "warning: opponent snapshot {} failed to load ({error}); \
                     falling back to mirror",
                    path.display()
                );
            }
            None
        }
    }
}

/// Lists the pool directory's model snapshots — its `model.bpk` files,
/// sorted by path so selection is deterministic. The checkpoint layout
/// writes `optimizer.bpk` and `cursor.ron` alongside, which are not
/// loadable policies. A missing or unreadable directory yields an empty
/// pool (mirror play).
#[must_use]
pub fn pool_snapshots(dir: Option<&Path>) -> Vec<PathBuf> {
    let Some(dir) = dir else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut snapshots: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path.file_name().is_some_and(|name| name == std::ffi::OsStr::new("model.bpk"))
        })
        .collect();
    snapshots.sort();
    snapshots
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins the retuned defaults (the tune-ppo-for-current-vocabulary
    /// design note): the 2026-12-29 attempt ran the pre-Set-3 values and
    /// stalled at 48% vs heuristic before diverging — a silent revert of
    /// any of these must be visible in review, not rediscovered in a
    /// promotion run.
    #[test]
    fn the_smoke_profile_carries_the_retuned_defaults() {
        let config = PpoConfig::smoke(0x00D1);
        assert_eq!(config.entropy_bonus, 0.003, "cut from 0.01: the divergence lever");
        assert_eq!(config.target_kl, Some(0.03), "inside the healthy 0.02-0.04 KL band");
        assert_eq!(config.epochs, 3);
        assert_eq!(config.learning_rate, 2.5e-4);
        assert_eq!(config.episodes_per_iteration, 16);
        assert_eq!(config.entropy_ceiling, Some(1.0), "the early warning above the healthy band");
        // The proposal requires keeping the floor halt.
        assert_eq!(config.entropy_floor, Some(0.25), "the entropy-floor halt stays");
    }
}
