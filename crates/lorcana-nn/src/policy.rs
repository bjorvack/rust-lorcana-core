//! The policy driver: encodes an episode observation, runs the model,
//! and samples (or argmaxes) an action with its log-probability and value
//! estimate.
//!
//! Sampling is deterministic per seed: a split-mix64 stream keyed by the
//! episode seed and the decision step drives the categorical draw, so a
//! worker's trajectory reproduces exactly.

use burn::prelude::*;

use lorcana_encoding::{DecisionFeatures, Encoder};

use crate::environment::EpisodeObservation;
use crate::{card_table_inputs, decision_batch, CardTable, PlayPolicy};

/// A sampled decision: the chosen index, its behavior log-probability,
/// and the value estimate.
#[derive(Clone, Copy, Debug)]
pub struct SampledDecision {
    /// The chosen enumeration index.
    pub index: usize,
    /// The log-probability the policy assigned to the choice.
    pub log_prob: f32,
    /// The value estimate of the decision state.
    pub value: f32,
}

/// The policy driver over one model and card table.
pub struct PolicyDriver {
    policy: PlayPolicy,
    table: CardTable,
    table_inputs: Tensor<2>,
}

impl PolicyDriver {
    /// Builds a driver over a model, card table, and encoder (the encoder
    /// supplies the precomputed card features the table was built from).
    #[must_use]
    pub fn new(policy: PlayPolicy, table: CardTable, device: &Device) -> Self {
        let table_inputs = card_table_inputs(&table, device);
        Self { policy, table, table_inputs }
    }

    /// The model, for weight sync and checkpointing.
    #[must_use]
    pub fn policy(&self) -> &PlayPolicy {
        &self.policy
    }

    /// The model, mutably.
    #[must_use]
    pub fn policy_mut(&mut self) -> &mut PlayPolicy {
        &mut self.policy
    }

    /// The card table.
    #[must_use]
    pub const fn table(&self) -> &CardTable {
        &self.table
    }

    /// The model's device.
    #[must_use]
    pub fn device(&self) -> Device {
        self.table_inputs.device()
    }

    /// Decides one observation: forward, then sample (or argmax when
    /// `deterministic`), returning the choice with its log-prob and value.
    #[must_use]
    pub fn decide(
        &self,
        encoder: &Encoder,
        observation: &EpisodeObservation,
        step: usize,
        seed: u64,
        deterministic: bool,
    ) -> SampledDecision {
        let decision = encode_observation(encoder, &self.table, observation);
        let (state, actions) = decision_batch(&self.table, &decision, &self.table_inputs.device());
        let output = self.policy.forward(&self.table_inputs, &state, &actions);
        let probs = flatten(&output.probs);
        let value = flatten(&output.value)[0];
        let chosen = if deterministic {
            probs.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(index, _)| index)
        } else {
            let stream = u64::try_from(step).unwrap_or(u64::MAX);
            sample_categorical(&probs, mix(seed, stream))
        };
        let log_prob = flatten(&output.log_probs)[chosen];
        SampledDecision { index: chosen, log_prob, value }
    }
}

/// Flattens an f32 tensor to a vector.
#[expect(
    clippy::expect_used,
    reason = "extracting f32 from an f32 tensor cannot fail; a failure is a backend defect, not caller input"
)]
fn flatten(tensor: &Tensor<2>) -> Vec<f32> {
    tensor.to_data().as_slice::<f32>().expect("f32 tensor").to_vec()
}

/// Encodes one observation into decision features; the acting seat's view
/// is the observation's own.
#[must_use]
pub fn encode_observation(
    encoder: &Encoder,
    _table: &CardTable,
    observation: &EpisodeObservation,
) -> DecisionFeatures {
    let state = encoder.encode_state(&observation.view);
    let actions: Vec<_> = observation
        .legal
        .iter()
        .map(|action| encoder.encode_action(&observation.view, action))
        .collect();
    DecisionFeatures {
        state,
        actions,
        // The chosen index is decided by the policy, not the encoder; the
        // recorded decision overwrites it at collection time.
        chosen: 0,
        low_confidence: false,
    }
}

/// Split-mix64: a deterministic, allocation-free stream keyed by a seed
/// and a step counter.
#[must_use]
pub fn mix(seed: u64, step: u64) -> u64 {
    let mut z = seed
        .wrapping_add(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(step.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A uniform draw in `[0, 1)` from a split-mix64 stream.
#[must_use]
pub fn uniform_01(stream: u64) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the 53-bit draw fits f32's needs; the low bits only add tie-break noise"
    )]
    let uniform = (stream >> 11) as f32 / (1u64 << 53) as f32;
    uniform
}

/// Draws one index from `probs` with a uniform draw in `[0, 1)` derived
/// from `stream`.
#[must_use]
pub fn sample_categorical(probs: &[f32], stream: u64) -> usize {
    let uniform = uniform_01(stream);
    let mut cumulative = 0.0f32;
    for (index, probability) in probs.iter().enumerate() {
        cumulative += probability;
        if uniform < cumulative {
            return index;
        }
    }
    probs.len().saturating_sub(1)
}
