//! Conversion from encoding features to padded tensor batches.
//!
//! Definition indices map through [`CardTable::row_of`], which sends the
//! unknown sentinel to the table's unknown row, so a redacted reference
//! can never index out of bounds. Variable-shape data (per-decision
//! candidate lists) pads to the batch's longest enumeration with a
//! validity mask; every tensor is deterministic given the same features.

use burn::prelude::*;

use lorcana_encoding::{
    ActionFeatures, DecisionFeatures, StateFeatures, MAX_HAND_CARDS, MAX_STATE_MODIFIERS,
    MAX_STATE_OBJECTS, STATE_SCALAR_LEN,
};

use crate::card_table::CardTable;
use crate::model::{ACTION_KIND_INPUT_WIDTH, HAND_DYN_WIDTH, MODIFIER_DYN_WIDTH, OBJECT_DYN_WIDTH};

/// A padded batch of state features: `[B, ...]` tensors.
#[derive(Clone, Debug)]
pub struct StateBatch {
    /// `[B, STATE_SCALAR_LEN]`.
    pub scalars: Tensor<2>,
    /// `[B, MAX_STATE_OBJECTS]` definition-table row indices.
    pub object_definition_index: Tensor<2, Int>,
    /// `[B, MAX_STATE_OBJECTS, OBJECT_DYN_WIDTH]`.
    pub object_dyn: Tensor<3>,
    /// `[B, MAX_STATE_OBJECTS]` slot-validity mask.
    pub object_valid: Tensor<2>,
    /// `[B, MAX_HAND_CARDS]` definition-table row indices.
    pub hand_definition_index: Tensor<2, Int>,
    /// `[B, MAX_HAND_CARDS, HAND_DYN_WIDTH]`.
    pub hand_dyn: Tensor<3>,
    /// `[B, MAX_HAND_CARDS]` slot-validity mask.
    pub hand_valid: Tensor<2>,
    /// `[B, MAX_STATE_MODIFIERS, MODIFIER_DYN_WIDTH]`.
    pub modifier_dyn: Tensor<3>,
    /// `[B, MAX_STATE_MODIFIERS]` slot-validity mask.
    pub modifier_valid: Tensor<2>,
}

/// A padded batch of action features: `[B, A, ...]` tensors where `A` is
/// the batch's longest enumeration.
#[derive(Clone, Debug)]
pub struct ActionBatch {
    /// `[B, A, ACTION_KIND_INPUT_WIDTH]` one-hot command kinds (plus the
    /// unknown slot).
    pub kind_one_hot: Tensor<3>,
    /// `[B, A]` definition-table row indices of the referenced cards.
    pub definition_index: Tensor<2, Int>,
    /// `[B, A]` definition-table row indices of the referenced targets.
    pub target_definition_index: Tensor<2, Int>,
    /// `[B, A, 8]` parameter scalars.
    pub scalars: Tensor<3>,
    /// `[B, A]` candidate-validity mask (the enumeration mask).
    pub valid: Tensor<2>,
}

fn state_tensors(state: &StateFeatures, table: &CardTable, device: &Device) -> StateBatch {
    let mut object_index = Vec::with_capacity(MAX_STATE_OBJECTS);
    let mut object_dyn = Vec::with_capacity(MAX_STATE_OBJECTS * OBJECT_DYN_WIDTH);
    let mut object_valid = Vec::with_capacity(MAX_STATE_OBJECTS);
    for slot in state.objects.iter().take(MAX_STATE_OBJECTS) {
        object_index.push(row_index(table, slot.definition_index));
        object_dyn.extend_from_slice(&[
            slot.viewer_controls,
            slot.ready,
            slot.drying,
            slot.damage,
            slot.depth,
        ]);
        object_valid.push(f32::from(slot.valid));
    }
    pad_scalar(&mut object_index, MAX_STATE_OBJECTS);
    pad_scalar(&mut object_dyn, MAX_STATE_OBJECTS * OBJECT_DYN_WIDTH);
    pad_scalar(&mut object_valid, MAX_STATE_OBJECTS);

    let mut hand_index = Vec::with_capacity(MAX_HAND_CARDS);
    let mut hand_dyn = Vec::with_capacity(MAX_HAND_CARDS * HAND_DYN_WIDTH);
    let mut hand_valid = Vec::with_capacity(MAX_HAND_CARDS);
    for slot in state.hand.iter().take(MAX_HAND_CARDS) {
        hand_index.push(row_index(table, slot.definition_index));
        let mut dyn_row = [0.0f32; HAND_DYN_WIDTH];
        dyn_row[0] = slot.cost;
        dyn_row[1] = slot.inkable;
        dyn_row[2 + slot.kind.min(3)] = 1.0;
        dyn_row[6 + slot.visibility.min(3)] = 1.0;
        hand_dyn.extend_from_slice(&dyn_row);
        hand_valid.push(f32::from(slot.valid));
    }
    pad_scalar(&mut hand_index, MAX_HAND_CARDS);
    pad_scalar(&mut hand_dyn, MAX_HAND_CARDS * HAND_DYN_WIDTH);
    pad_scalar(&mut hand_valid, MAX_HAND_CARDS);

    let mut modifier_dyn = Vec::with_capacity(MAX_STATE_MODIFIERS * MODIFIER_DYN_WIDTH);
    let mut modifier_valid = Vec::with_capacity(MAX_STATE_MODIFIERS);
    for slot in state.modifiers.iter().take(MAX_STATE_MODIFIERS) {
        let mut dyn_row = [0.0f32; MODIFIER_DYN_WIDTH];
        dyn_row[0] = slot.amount;
        dyn_row[1] = slot.viewer_controls;
        dyn_row[2 + slot.characteristic.min(2)] = 1.0;
        dyn_row[5 + slot.operation.min(4)] = 1.0;
        dyn_row[10] = f32::from(slot.target_slot != MAX_STATE_OBJECTS);
        modifier_dyn.extend_from_slice(&dyn_row);
        modifier_valid.push(f32::from(slot.valid));
    }
    pad_scalar(&mut modifier_dyn, MAX_STATE_MODIFIERS * MODIFIER_DYN_WIDTH);
    pad_scalar(&mut modifier_valid, MAX_STATE_MODIFIERS);

    StateBatch {
        scalars: Tensor::<1>::from_floats(state.scalars.as_slice(), device)
            .reshape([1, STATE_SCALAR_LEN]),
        object_definition_index: Tensor::<1, _>::from_ints(object_index.as_slice(), device)
            .reshape([1, MAX_STATE_OBJECTS]),
        object_dyn: Tensor::<1>::from_floats(object_dyn.as_slice(), device).reshape([
            1,
            MAX_STATE_OBJECTS,
            OBJECT_DYN_WIDTH,
        ]),
        object_valid: Tensor::<1>::from_floats(object_valid.as_slice(), device)
            .reshape([1, MAX_STATE_OBJECTS]),
        hand_definition_index: Tensor::<1, _>::from_ints(hand_index.as_slice(), device)
            .reshape([1, MAX_HAND_CARDS]),
        hand_dyn: Tensor::<1>::from_floats(hand_dyn.as_slice(), device).reshape([
            1,
            MAX_HAND_CARDS,
            HAND_DYN_WIDTH,
        ]),
        hand_valid: Tensor::<1>::from_floats(hand_valid.as_slice(), device)
            .reshape([1, MAX_HAND_CARDS]),
        modifier_dyn: Tensor::<1>::from_floats(modifier_dyn.as_slice(), device).reshape([
            1,
            MAX_STATE_MODIFIERS,
            MODIFIER_DYN_WIDTH,
        ]),
        modifier_valid: Tensor::<1>::from_floats(modifier_valid.as_slice(), device)
            .reshape([1, MAX_STATE_MODIFIERS]),
    }
}

fn action_tensors(
    actions: &[ActionFeatures],
    enumeration_len: usize,
    table: &CardTable,
    device: &Device,
) -> ActionBatch {
    let width = ACTION_KIND_INPUT_WIDTH;
    let mut kind = vec![0.0f32; enumeration_len * width];
    let mut definition_index = vec![0i64; enumeration_len];
    let mut target_definition_index = vec![0i64; enumeration_len];
    let mut scalars = vec![0.0f32; enumeration_len * 8];
    let mut valid = vec![0.0f32; enumeration_len];
    for (slot, action) in actions.iter().enumerate() {
        let kind_slot = action.action_kind.min(lorcana_encoding::ACTION_KIND_LEN);
        kind[slot * width + kind_slot] = 1.0;
        definition_index[slot] = row_index(table, action.definition_index);
        target_definition_index[slot] = row_index(table, action.target_definition_index);
        scalars[slot * 8..(slot + 1) * 8].copy_from_slice(&action.scalars);
        valid[slot] = 1.0;
    }
    ActionBatch {
        kind_one_hot: Tensor::<1>::from_floats(kind.as_slice(), device).reshape([
            1,
            enumeration_len,
            width,
        ]),
        definition_index: Tensor::<1, _>::from_ints(definition_index.as_slice(), device)
            .reshape([1, enumeration_len]),
        target_definition_index: Tensor::<1, _>::from_ints(
            target_definition_index.as_slice(),
            device,
        )
        .reshape([1, enumeration_len]),
        scalars: Tensor::<1>::from_floats(scalars.as_slice(), device).reshape([
            1,
            enumeration_len,
            8,
        ]),
        valid: Tensor::<1>::from_floats(valid.as_slice(), device).reshape([1, enumeration_len]),
    }
}

/// The card table as a `[rows, row_width]` tensor on `device`.
#[must_use]
pub fn card_table_inputs(table: &CardTable, device: &Device) -> Tensor<2> {
    let width = CardTable::row_width(table.vocabulary());
    Tensor::<1>::from_floats(table.rows(), device).reshape([table.row_count(), width])
}

/// Encodes one decision point as single-item batches.
#[must_use]
pub fn decision_batch(
    table: &CardTable,
    decision: &DecisionFeatures,
    device: &Device,
) -> (StateBatch, ActionBatch) {
    (
        state_tensors(&decision.state, table, device),
        action_tensors(&decision.actions, decision.actions.len(), table, device),
    )
}

/// Zero-pads `values` to `len`, so a conversion over unpadded slot
/// lists still fills the fixed-capacity tensor shape.
fn pad_scalar<T: Clone + Default>(values: &mut Vec<T>, len: usize) {
    values.resize(len, T::default());
}

/// The table row as an embedding index; rows are bounded by the table
/// size, so the wrap cast cannot engage.
#[expect(
    clippy::cast_possible_wrap,
    reason = "row indices are bounded by the table size; the cast cannot wrap"
)]
fn row_index(table: &CardTable, definition_index: usize) -> i64 {
    table.row_of(definition_index) as i64
}

fn state_tensors_batched(
    states: &[&StateFeatures],
    table: &CardTable,
    device: &Device,
) -> StateBatch {
    let batch = states.len();
    let mut scalars = Vec::with_capacity(batch * STATE_SCALAR_LEN);
    let mut object_index = Vec::with_capacity(batch * MAX_STATE_OBJECTS);
    let mut object_dyn = Vec::with_capacity(batch * MAX_STATE_OBJECTS * OBJECT_DYN_WIDTH);
    let mut object_valid = Vec::with_capacity(batch * MAX_STATE_OBJECTS);
    let mut hand_index = Vec::with_capacity(batch * MAX_HAND_CARDS);
    let mut hand_dyn = Vec::with_capacity(batch * MAX_HAND_CARDS * HAND_DYN_WIDTH);
    let mut hand_valid = Vec::with_capacity(batch * MAX_HAND_CARDS);
    let mut modifier_dyn = Vec::with_capacity(batch * MAX_STATE_MODIFIERS * MODIFIER_DYN_WIDTH);
    let mut modifier_valid = Vec::with_capacity(batch * MAX_STATE_MODIFIERS);
    for state in states {
        scalars.extend(state.scalars.iter().copied());
        for slot in state.objects.iter().take(MAX_STATE_OBJECTS) {
            object_index.push(row_index(table, slot.definition_index));
            object_dyn.extend_from_slice(&[
                slot.viewer_controls,
                slot.ready,
                slot.drying,
                slot.damage,
                slot.depth,
            ]);
            object_valid.push(f32::from(slot.valid));
        }
        for slot in state.hand.iter().take(MAX_HAND_CARDS) {
            hand_index.push(row_index(table, slot.definition_index));
            let mut dyn_row = [0.0f32; HAND_DYN_WIDTH];
            dyn_row[0] = slot.cost;
            dyn_row[1] = slot.inkable;
            dyn_row[2 + slot.kind.min(3)] = 1.0;
            dyn_row[6 + slot.visibility.min(3)] = 1.0;
            hand_dyn.extend_from_slice(&dyn_row);
            hand_valid.push(f32::from(slot.valid));
        }
        for slot in state.modifiers.iter().take(MAX_STATE_MODIFIERS) {
            let mut dyn_row = [0.0f32; MODIFIER_DYN_WIDTH];
            dyn_row[0] = slot.amount;
            dyn_row[1] = slot.viewer_controls;
            dyn_row[2 + slot.characteristic.min(2)] = 1.0;
            dyn_row[5 + slot.operation.min(4)] = 1.0;
            dyn_row[10] = f32::from(slot.target_slot != MAX_STATE_OBJECTS);
            modifier_dyn.extend_from_slice(&dyn_row);
            modifier_valid.push(f32::from(slot.valid));
        }
    }
    pad_scalar(&mut scalars, batch * STATE_SCALAR_LEN);
    pad_scalar(&mut object_index, batch * MAX_STATE_OBJECTS);
    pad_scalar(&mut object_dyn, batch * MAX_STATE_OBJECTS * OBJECT_DYN_WIDTH);
    pad_scalar(&mut object_valid, batch * MAX_STATE_OBJECTS);
    pad_scalar(&mut hand_index, batch * MAX_HAND_CARDS);
    pad_scalar(&mut hand_dyn, batch * MAX_HAND_CARDS * HAND_DYN_WIDTH);
    pad_scalar(&mut hand_valid, batch * MAX_HAND_CARDS);
    pad_scalar(&mut modifier_dyn, batch * MAX_STATE_MODIFIERS * MODIFIER_DYN_WIDTH);
    pad_scalar(&mut modifier_valid, batch * MAX_STATE_MODIFIERS);
    StateBatch {
        scalars: Tensor::<1>::from_floats(scalars.as_slice(), device)
            .reshape([batch, STATE_SCALAR_LEN]),
        object_definition_index: Tensor::<1, Int>::from_ints(object_index.as_slice(), device)
            .reshape([batch, MAX_STATE_OBJECTS]),
        object_dyn: Tensor::<1>::from_floats(object_dyn.as_slice(), device).reshape([
            batch,
            MAX_STATE_OBJECTS,
            OBJECT_DYN_WIDTH,
        ]),
        object_valid: Tensor::<1>::from_floats(object_valid.as_slice(), device)
            .reshape([batch, MAX_STATE_OBJECTS]),
        hand_definition_index: Tensor::<1, Int>::from_ints(hand_index.as_slice(), device)
            .reshape([batch, MAX_HAND_CARDS]),
        hand_dyn: Tensor::<1>::from_floats(hand_dyn.as_slice(), device).reshape([
            batch,
            MAX_HAND_CARDS,
            HAND_DYN_WIDTH,
        ]),
        hand_valid: Tensor::<1>::from_floats(hand_valid.as_slice(), device)
            .reshape([batch, MAX_HAND_CARDS]),
        modifier_dyn: Tensor::<1>::from_floats(modifier_dyn.as_slice(), device).reshape([
            batch,
            MAX_STATE_MODIFIERS,
            MODIFIER_DYN_WIDTH,
        ]),
        modifier_valid: Tensor::<1>::from_floats(modifier_valid.as_slice(), device)
            .reshape([batch, MAX_STATE_MODIFIERS]),
    }
}

fn action_tensors_batched(
    decisions: &[&DecisionFeatures],
    table: &CardTable,
    device: &Device,
) -> ActionBatch {
    let batch = decisions.len();
    let enumeration = decisions.iter().map(|decision| decision.actions.len()).max().unwrap_or(1);
    let width = ACTION_KIND_INPUT_WIDTH;
    let mut kind = vec![0.0f32; batch * enumeration * width];
    let mut definition_index = vec![0i64; batch * enumeration];
    let mut target_definition_index = vec![0i64; batch * enumeration];
    let mut scalars = vec![0.0f32; batch * enumeration * 8];
    let mut valid = vec![0.0f32; batch * enumeration];
    for (slot, decision) in decisions.iter().enumerate() {
        for (candidate, action) in decision.actions.iter().enumerate() {
            let index = slot * enumeration + candidate;
            let kind_slot = action.action_kind.min(lorcana_encoding::ACTION_KIND_LEN);
            kind[index * width + kind_slot] = 1.0;
            definition_index[index] = row_index(table, action.definition_index);
            target_definition_index[index] = row_index(table, action.target_definition_index);
            scalars[index * 8..(index + 1) * 8].copy_from_slice(&action.scalars);
            valid[index] = 1.0;
        }
    }
    ActionBatch {
        kind_one_hot: Tensor::<1>::from_floats(kind.as_slice(), device).reshape([
            batch,
            enumeration,
            width,
        ]),
        definition_index: Tensor::<1, Int>::from_ints(definition_index.as_slice(), device)
            .reshape([batch, enumeration]),
        target_definition_index: Tensor::<1, Int>::from_ints(
            target_definition_index.as_slice(),
            device,
        )
        .reshape([batch, enumeration]),
        scalars: Tensor::<1>::from_floats(scalars.as_slice(), device).reshape([
            batch,
            enumeration,
            8,
        ]),
        valid: Tensor::<1>::from_floats(valid.as_slice(), device).reshape([batch, enumeration]),
    }
}

/// Encodes several decision points as one padded batch; the enumeration
/// dimension pads to the batch's longest list and the validity mask keeps
/// padding out of the softmax and the pooled means.
#[must_use]
pub fn decisions_batch(
    table: &CardTable,
    decisions: &[DecisionFeatures],
    device: &Device,
) -> (StateBatch, ActionBatch) {
    let states: Vec<&StateFeatures> = decisions.iter().map(|decision| &decision.state).collect();
    let refs: Vec<&DecisionFeatures> = decisions.iter().collect();
    (state_tensors_batched(&states, table, device), action_tensors_batched(&refs, table, device))
}
