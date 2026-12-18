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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use burn::optim::grad_clipping::GradientClippingConfig;
use burn::optim::{AdamConfig, GradientsParams, ModuleOptimizer};
use burn::prelude::*;

use burn::rl::Environment as _;
use lorcana_arena::{EpisodeConfig, EpisodeError};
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
    /// the guardrail. The default 0.05 sits above the healthy 0.02–0.04
    /// range observed in the smoke run — it bounds runaway policy drift,
    /// it is not a tuning target to approach.
    pub target_kl: Option<f32>,
    /// The per-episode probability that the non-learner seat plays a
    /// policy drawn from [`PpoConfig::opponent_pool`] instead of the
    /// mirror. In `[0, 1]`.
    pub snapshot_probability: f32,
    /// The directory holding the snapshot opponent pool; `None` keeps
    /// pure mirror self-play. A missing or empty pool behaves the same.
    pub opponent_pool: Option<PathBuf>,
    /// Self-play episodes collected per iteration.
    pub episodes_per_iteration: usize,
    /// Parallel worker threads.
    pub workers: usize,
    /// The run's master seed.
    pub seed: u64,
}

impl PpoConfig {
    /// The smoke-run profile: small enough for a laptop, complete enough
    /// to exercise every loop path.
    #[must_use]
    pub fn smoke(seed: u64) -> Self {
        Self {
            gamma: 0.99,
            lambda: 0.95,
            clip_epsilon: 0.2,
            entropy_bonus: 0.01,
            value_weight: 0.5,
            lore_weight: 0.05,
            end_reason_weight: 0.05,
            learning_rate: 3.0e-4,
            epochs: 2,
            minibatch_size: 32,
            grad_clip: 0.5,
            target_kl: Some(0.05),
            snapshot_probability: 0.25,
            opponent_pool: None,
            episodes_per_iteration: 8,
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
    /// Returns [`EpisodeError`] when a worker episode fails loudly.
    pub fn train_iteration(
        &mut self,
        players: &[Player],
        definitions: &[CardDefinition],
        decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    ) -> Result<UpdateMetrics, EpisodeError> {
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
        self.iteration += 1;
        self.last_metrics = Some(metrics);
        Ok(metrics)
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
