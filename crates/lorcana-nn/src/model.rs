//! The play policy stack: card encoder, state encoder, action encoder,
//! masked-softmax policy head, value head, and the lore / game-end
//! auxiliary heads.

use burn::module::Module;
use burn::nn::{Embedding, EmbeddingConfig, Linear, LinearConfig, Relu};
use burn::prelude::*;
use burn::tensor::activation::{log_softmax, softmax};

use crate::card_table::CardTable;
use crate::features::{ActionBatch, StateBatch};

/// The card-encoder embedding width.
pub const CARD_EMBED: usize = 64;
/// The definition-identity embedding width.
pub const DEF_EMBED_DIM: usize = 32;
/// The card-trunk hidden width.
pub const CARD_TRUNK: usize = 64;
/// The state-encoder hidden width (per pooled entity group and scalar
/// trunk).
pub const STATE_HIDDEN: usize = 128;
/// The final state-embedding width.
pub const STATE_EMBED: usize = 128;
/// The action-encoder hidden width.
pub const ACTION_HIDDEN: usize = 128;
/// The action-embedding width.
pub const ACTION_EMBED: usize = 64;
/// The modifier-slot hidden width.
pub const MODIFIER_HIDDEN: usize = 32;

/// The action-kind input width: the schema's shapes plus the unknown slot.
pub const ACTION_KIND_INPUT_WIDTH: usize = lorcana_encoding::ACTION_KIND_LEN + 1;

/// The object-slot dynamic width: control, ready, drying, damage, depth.
pub const OBJECT_DYN_WIDTH: usize = 5;

/// The hand-slot dynamic width: cost, inkable, kind one-hot, visibility
/// one-hot.
pub const HAND_DYN_WIDTH: usize = 10;

/// The modifier-slot dynamic width: amount, control, characteristic
/// one-hot, operation one-hot, target-known flag.
pub const MODIFIER_DYN_WIDTH: usize = 11;

/// The card encoder: definition-identity embedding plus an MLP over the
/// table row (numeric block and family multi-hots), projected to
/// [`CARD_EMBED`].
#[derive(Module, Debug)]
pub struct CardEncoder {
    definition: Embedding,
    trunk: Linear,
    act: Relu,
    project: Linear,
}

impl CardEncoder {
    fn new(row_width: usize, definition_rows: usize, device: &Device) -> Self {
        Self {
            definition: EmbeddingConfig::new(definition_rows, DEF_EMBED_DIM).init(device),
            trunk: LinearConfig::new(row_width, CARD_TRUNK).init(device),
            act: Relu::new(),
            project: LinearConfig::new(DEF_EMBED_DIM + CARD_TRUNK, CARD_EMBED).init(device),
        }
    }

    /// Embeds every table row: `[rows, CARD_EMBED]`.
    #[expect(
        clippy::cast_possible_wrap,
        reason = "table rows are bounded far below i64::MAX; the cast cannot wrap"
    )]
    fn forward(&self, table: &Tensor<2>) -> Tensor<2> {
        let rows = table.dims()[0];
        let indices = Tensor::<1, Int>::arange(0..rows as i64, &table.device()).reshape([1, rows]);
        let identity = self.definition.forward(indices).reshape([rows, DEF_EMBED_DIM]);
        let numeric = self.act.forward(self.trunk.forward(table.clone()));
        self.project.forward(Tensor::cat(vec![identity, numeric], 1))
    }
}

/// The state encoder: pooled entity groups plus the scalar trunk, merged
/// into the [`STATE_EMBED`] state representation.
#[derive(Module, Debug)]
pub struct StateEncoder {
    object: Linear,
    hand: Linear,
    modifier: Linear,
    scalar: Linear,
    act: Relu,
    merge: Linear,
}

impl StateEncoder {
    fn new(device: &Device) -> Self {
        Self {
            object: LinearConfig::new(CARD_EMBED + OBJECT_DYN_WIDTH, STATE_HIDDEN).init(device),
            hand: LinearConfig::new(CARD_EMBED + HAND_DYN_WIDTH, STATE_HIDDEN).init(device),
            modifier: LinearConfig::new(MODIFIER_DYN_WIDTH, MODIFIER_HIDDEN).init(device),
            scalar: LinearConfig::new(15, STATE_HIDDEN).init(device),
            act: Relu::new(),
            merge: LinearConfig::new(
                STATE_HIDDEN * 2 + MODIFIER_HIDDEN + STATE_HIDDEN,
                STATE_EMBED,
            )
            .init(device),
        }
    }

    /// Encodes a batch of states: `[B, STATE_EMBED]`.
    ///
    /// `card_embeddings` is the full-table embedding `[V, CARD_EMBED]`;
    /// slot rows gather from it by definition index.
    fn forward(
        &self,
        state: &StateBatch,
        card_embeddings: &Tensor<2>,
        card_table_rows: usize,
    ) -> Tensor<2> {
        // Pooled in-play objects: gather each slot's card embedding, concat
        // the dynamic scalars, project, then mask-mean over valid slots.
        let object_identity =
            gather_rows(card_embeddings, &state.object_definition_index, card_table_rows);
        let object_input = Tensor::cat(vec![object_identity, state.object_dyn.clone()], 2);
        let object_encoded = self.act.forward(self.object.forward(object_input));
        let object_pooled = masked_mean(object_encoded, &state.object_valid);

        let hand_identity =
            gather_rows(card_embeddings, &state.hand_definition_index, card_table_rows);
        let hand_input = Tensor::cat(vec![hand_identity, state.hand_dyn.clone()], 2);
        let hand_encoded = self.act.forward(self.hand.forward(hand_input));
        let hand_pooled = masked_mean(hand_encoded, &state.hand_valid);

        let modifier_pooled =
            masked_mean(self.modifier.forward(state.modifier_dyn.clone()), &state.modifier_valid);

        let scalar = self.act.forward(self.scalar.forward(state.scalars.clone()));
        self.merge
            .forward(Tensor::cat(vec![object_pooled, hand_pooled, modifier_pooled, scalar], 1))
    }
}

/// The action encoder: command-kind one-hot, the referenced card's
/// embedding, the target card's embedding, and the parameter scalars.
#[derive(Module, Debug)]
pub struct ActionEncoder {
    mlp: Linear,
    act: Relu,
    project: Linear,
}

impl ActionEncoder {
    fn new(device: &Device) -> Self {
        Self {
            mlp: LinearConfig::new(ACTION_KIND_INPUT_WIDTH + CARD_EMBED * 2 + 8, ACTION_HIDDEN)
                .init(device),
            act: Relu::new(),
            project: LinearConfig::new(ACTION_HIDDEN, ACTION_EMBED).init(device),
        }
    }

    /// Encodes a padded action batch: `[B, A, ACTION_EMBED]`.
    fn forward(
        &self,
        actions: &ActionBatch,
        card_embeddings: &Tensor<2>,
        card_table_rows: usize,
    ) -> Tensor<3> {
        let identity = gather_rows(card_embeddings, &actions.definition_index, card_table_rows);
        let target =
            gather_rows(card_embeddings, &actions.target_definition_index, card_table_rows);
        let input = Tensor::cat(
            vec![actions.kind_one_hot.clone(), identity, target, actions.scalars.clone()],
            2,
        );
        self.project.forward(self.act.forward(self.mlp.forward(input)))
    }
}

/// The play policy: state encoder, action encoder, and the heads. The
/// policy head scores each enumerated candidate against the state
/// embedding (a masked softmax over per-candidate scores, D2); the value
/// and auxiliary heads read only the state embedding (D6).
#[derive(Module, Debug)]
pub struct PlayPolicy {
    card_encoder: CardEncoder,
    state_encoder: StateEncoder,
    action_encoder: ActionEncoder,
    policy: Linear,
    value: Linear,
    lore: Linear,
    end_reason: Linear,
}

/// Configuration for [`PlayPolicy`]; sizes the embedding tables from the
/// vocabulary the model will run against.
#[derive(Module, Debug)]
pub struct PlayPolicyConfig {
    /// The card-table row width (vocabulary-derived).
    pub card_row_width: usize,
    /// The embedding-table row count (definitions + unknown).
    pub definition_rows: usize,
}

impl PlayPolicyConfig {
    /// Builds the configuration for a table.
    #[must_use]
    pub fn from_table(table: &CardTable) -> Self {
        Self {
            card_row_width: CardTable::row_width(table.vocabulary()),
            definition_rows: table.row_count(),
        }
    }

    /// Initializes the model on `device`.
    #[must_use]
    pub fn init(&self, device: &Device) -> PlayPolicy {
        PlayPolicy {
            card_encoder: CardEncoder::new(self.card_row_width, self.definition_rows, device),
            state_encoder: StateEncoder::new(device),
            action_encoder: ActionEncoder::new(device),
            policy: LinearConfig::new(STATE_EMBED, ACTION_EMBED).init(device),
            value: LinearConfig::new(STATE_EMBED, 1).init(device),
            lore: LinearConfig::new(STATE_EMBED, 1).init(device),
            end_reason: LinearConfig::new(STATE_EMBED, 3).init(device),
        }
    }
}

/// One forward pass's outputs. Padded tensors keep `-INF` logits in every
/// padding slot so a softmax over a row scores only that row's
/// enumeration.
#[derive(Clone, Debug)]
pub struct PolicyOutput {
    /// Log-probabilities over the padded candidates: `[B, A]`.
    pub log_probs: Tensor<2>,
    /// Softmax probabilities over the padded candidates: `[B, A]`.
    pub probs: Tensor<2>,
    /// The state value estimate: `[B, 1]`.
    pub value: Tensor<2>,
    /// The predicted viewer lore total: `[B, 1]` (auxiliary head).
    pub lore: Tensor<2>,
    /// The predicted game-end class logits `[B, 3]`: lore-20, deck-out,
    /// not-ended (auxiliary head).
    pub end_reason: Tensor<2>,
    /// The state embedding: `[B, STATE_EMBED]`.
    pub state_embed: Tensor<2>,
}

impl PlayPolicy {
    /// Runs one batched forward pass.
    ///
    /// `table_inputs` is the card table as a `[rows, row_width]` tensor on
    /// this model's device (the caller caches it per device).
    #[must_use]
    pub fn forward(
        &self,
        table_inputs: &Tensor<2>,
        state: &StateBatch,
        actions: &ActionBatch,
    ) -> PolicyOutput {
        let card_table_rows = table_inputs.dims()[0];
        let card_embeddings = self.card_encoder.forward(table_inputs);
        let state_embed = self.state_encoder.forward(state, &card_embeddings, card_table_rows);
        let action_embed = self.action_encoder.forward(actions, &card_embeddings, card_table_rows);

        // The policy head projects the state into the action-embedding
        // space and scores every candidate with a scaled dot product:
        // [B, 1, E] x [B, E, A] -> [B, A]. The 1/sqrt(E) scale keeps the
        // logits O(1) (robustness to backend reduction-order noise in
        // PPO's ratio) and the pre-clamp at +-15 bounds the softmax.
        // Padding rows score -1e9 (not -INF): the softmax underflows to
        // exact zeros either way, but a finite mask keeps the backward
        // pass free of 0 * inf NaNs.
        #[expect(
            clippy::cast_precision_loss,
            reason = "the embedding width is a small constant; f32 width loss is intended"
        )]
        let scale = 1.0 / (ACTION_EMBED as f32).sqrt();
        let projected =
            self.policy.forward(state_embed.clone()).mul_scalar(scale).unsqueeze_dim::<3>(1);
        let scores =
            projected.matmul(action_embed.transpose()).squeeze_dim::<2>(1).clamp(-15.0f32, 15.0);
        let invalid = actions.valid.clone().equal(Tensor::zeros_like(&actions.valid));
        let masked = scores.mask_fill(invalid, -1.0e9);
        let log_probs = log_softmax(masked.clone(), 1);
        let probs = softmax(masked, 1);
        PolicyOutput {
            log_probs,
            probs,
            value: self.value.forward(state_embed.clone()),
            lore: self.lore.forward(state_embed.clone()),
            end_reason: self.end_reason.forward(state_embed.clone()),
            state_embed,
        }
    }
}

/// Gathers embedding rows for a padded index batch: `[B, L, E]`.
///
/// Unknown-sentinel indices clamp to the table's last (unknown) row so a
/// redacted reference cannot index out of bounds; the slot's validity flag
/// keeps it out of the pooled mean.
#[expect(
    clippy::cast_possible_wrap,
    reason = "table rows are bounded far below i64::MAX; the cast cannot wrap"
)]
fn gather_rows(embeddings: &Tensor<2>, indices: &Tensor<2, Int>, rows: usize) -> Tensor<3> {
    let last = (rows - 1) as i64;
    let clamped = indices.clone().clamp(0i64, last);
    let [batch, slots] = indices.dims();
    let flat = clamped.reshape([batch * slots]);
    embeddings.clone().select(0, flat).reshape([batch, slots, embeddings.dims()[1]])
}

/// Masked mean over slot rows: `[B, L, E]`, `[B, L]` -> `[B, E]`. Batches
/// with no valid slots return zeros (the count denominator clamps at one).
fn masked_mean(slots: Tensor<3>, valid: &Tensor<2>) -> Tensor<2> {
    let mask = valid.clone().unsqueeze_dim::<3>(2);
    let summed = (slots * mask.clone()).sum_dim(1).squeeze_dim::<2>(1);
    let count = mask.sum_dim(1).squeeze_dim::<2>(1).clamp(1.0f32, f32::INFINITY);
    summed / count
}
