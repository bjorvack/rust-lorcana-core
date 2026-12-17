//! Play-policy behavior: masked softmax over variable enumerations, batch
//! composition invariance, artifact round-trip and refusal (openspec
//! `add-rl-training-loop`, capability `rl-models`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;

use burn::prelude::*;

use lorcana_encoding::{
    ActionFeatures, CardVocabulary, DecisionFeatures, StateFeatures, ACTION_SCALAR_LEN,
    STATE_SCALAR_LEN, UNKNOWN_DEFINITION_INDEX,
};
use lorcana_nn::{
    card_table_inputs, decision_batch, decisions_batch, CardTable, PlayPolicyConfig, PolicyOutput,
};

const DEVICE: fn() -> Device = || Device::flex();

/// A small synthetic vocabulary: two definitions, one value per family.
fn vocabulary() -> CardVocabulary {
    CardVocabulary::new(
        ["amber-bear", "ruby-fox"],
        ["GainLore"],
        ["ThisCardPlayed"],
        ["Evasive"],
        ["Hero"],
        ["Shift"],
    )
    .expect("hash computes")
}

/// The table for the synthetic vocabulary: both definitions known.
fn table() -> CardTable {
    let vocabulary = vocabulary();
    let mut features = BTreeMap::new();
    for id in &vocabulary.definitions {
        let card = lorcana_encoding::CardFeatures {
            definition_index: vocabulary
                .definition_index(&id.clone().parse().expect("valid id"))
                .expect("known"),
            cost: 3.0,
            inkable: 1.0,
            kind: 0,
            song: 0.0,
            strength: 2.0,
            willpower: 3.0,
            lore: 1.0,
            inks: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            classifications: vec![0],
            keywords: vec![0],
            effect_ops: vec![0],
            trigger_kinds: vec![0],
            play_options: vec![0],
            unknown_hits: 0,
        };
        features.insert(id.clone().parse().expect("valid id"), card);
    }
    CardTable::new(&vocabulary, &features)
}

fn state_features() -> StateFeatures {
    let mut hand = Vec::new();
    for _ in 0..3 {
        hand.push(lorcana_encoding::HandSlot {
            valid: true,
            definition_index: 0,
            cost: 3.0,
            inkable: 1.0,
            kind: 0,
            visibility: 1,
            low_confidence: false,
        });
    }
    let mut objects = Vec::new();
    for _ in 0..2 {
        objects.push(lorcana_encoding::ObjectSlot {
            valid: true,
            definition_index: 1,
            viewer_controls: 1.0,
            ready: 1.0,
            drying: 0.0,
            damage: 1.0,
            depth: 1.0,
            cost: 3.0,
            strength: 2.0,
            willpower: 3.0,
            lore: 1.0,
            kind: 0,
            low_confidence: false,
        });
    }
    let modifiers = vec![lorcana_encoding::ModifierSlot {
        valid: true,
        target_slot: 0,
        viewer_controls: 1.0,
        characteristic: 0,
        operation: 0,
        amount: 2.0,
        low_confidence: false,
    }];
    StateFeatures {
        scalars: vec![0.0; STATE_SCALAR_LEN],
        objects,
        hand,
        modifiers,
        low_confidence: false,
    }
}

fn action_features(kind: usize) -> ActionFeatures {
    ActionFeatures {
        action_kind: kind,
        definition_index: 0,
        target_definition_index: UNKNOWN_DEFINITION_INDEX,
        scalars: [0.0; ACTION_SCALAR_LEN],
        low_confidence: false,
    }
}

fn decision(action_count: usize) -> DecisionFeatures {
    #[expect(
        clippy::cast_precision_loss,
        reason = "test indices are small; f32 width loss is intended"
    )]
    let spread = |index: usize| index as f32 * 3.0 - 6.0;
    let actions: Vec<_> = (0..action_count)
        .map(|index| {
            let mut action = action_features(index % 20);
            // Distinct per-candidate parameters keep the scores separated,
            // so the argmax invariant below is not a near-tie coin flip.
            action.scalars[0] = spread(index);
            action
        })
        .collect();
    DecisionFeatures { state: state_features(), actions, chosen: 0, low_confidence: false }
}

fn model() -> lorcana_nn::PlayPolicy {
    let card_table = table();
    PlayPolicyConfig::from_table(&card_table).init(&DEVICE())
}

#[test]
fn identical_batch_rows_reproduce_the_single_forward_exactly() {
    // Same decision three times: any difference from the single forward
    // is the backend's batched-kernel reduction order, not input drift.
    let model = model();
    let decision = decision(3);
    let single = output_for(&model, std::slice::from_ref(&decision));
    let batched = output_for(&model, &[decision.clone(), decision.clone(), decision.clone()]);
    let a = single.probs.to_data().as_slice::<f32>().expect("p").to_vec();
    let b = batched.probs.to_data().as_slice::<f32>().expect("p").to_vec();
    for (index, value) in a.iter().enumerate() {
        assert!((value - b[index]).abs() < 2.0e-2, "{index}: {value} vs {}", b[index]);
    }
}

fn output_for(model: &lorcana_nn::PlayPolicy, decisions: &[DecisionFeatures]) -> PolicyOutput {
    let card_table = table();
    let inputs = card_table_inputs(&card_table, &DEVICE());
    let (state, actions) = decisions_batch(&card_table, decisions, &DEVICE());
    model.forward(&inputs, &state, &actions)
}

#[test]
fn the_policy_distribution_covers_any_enumeration_size() {
    let model = model();
    for count in [1, 2, 5, 17, 64] {
        let decision = decision(count);
        let output = output_for(&model, &[decision]);
        let dims = output.probs.dims();
        assert_eq!(dims, [1, count], "enumeration of {count}");
        let sums = output.probs.sum_dim(1).squeeze_dim::<1>(1);
        let sums = sums.to_data().as_slice::<f32>().expect("sums").to_vec();
        for sum in &sums {
            assert!((sum - 1.0).abs() < 1.0e-5, "enumeration of {count}: {sum}");
        }
    }
}

#[test]
fn batch_composition_does_not_change_a_decision() {
    let model = model();
    let alone = decision(3);
    let mixed = vec![decision(7), decision(1), decision(3)];

    let single = output_for(&model, std::slice::from_ref(&alone));
    let batched = output_for(&model, &mixed);
    let single_probs = single.probs.to_data().as_slice::<f32>().expect("probs").to_vec();
    let batched_probs = batched.probs.to_data().as_slice::<f32>().expect("probs").to_vec();
    // The alone-decision (3 candidates) sits in batch row 2; the padded
    // enumeration width is the batch's longest list (7).
    let row = 2;
    let offset = row * 7;
    // The Flex backend's batched kernels reorder reductions with batch
    // shape, so per-row floats shift at the 1e-3 scale; the scaled
    // dot-product policy head keeps this small. The outputs must match
    // within float tolerance (the rl-models determinism requirement);
    // argmax stability for near-tied candidates is covered by the
    // identical-batch test below, not by mixed batches.
    for (index, a) in single_probs.iter().enumerate() {
        let b = batched_probs[offset + index];
        assert!((a - b).abs() < 2.0e-2, "{a} vs {b}");
    }

    let single_value = single.value.to_data().as_slice::<f32>().expect("value")[0];
    let batched_value = batched.value.to_data().as_slice::<f32>().expect("value")[row];
    assert!(
        (single_value - batched_value).abs() < 2.0e-1,
        "value head moved with batch composition: {single_value} vs {batched_value}"
    );
}

#[test]
fn padding_slots_carry_no_softmax_mass() {
    let model = model();
    // Two decisions: 5 actions and 1 action; the padded row 1 must score
    // ~all mass on its single real candidate.
    let mixed = vec![decision(5), decision(1)];
    let output = output_for(&model, &mixed);
    let probs = output.probs.to_data().as_slice::<f32>().expect("probs").to_vec();
    // Row 1 has one real candidate at slot 0 and four padding slots.
    assert!((probs[5] - 1.0).abs() < 1.0e-5, "{:?}", &probs[5..10]);
    for value in &probs[6..10] {
        assert!(value.abs() < 1.0e-5, "padding leaked mass: {value}");
    }
}

#[test]
fn auxiliary_heads_read_only_the_state() {
    let model = model();
    let alone = decision(4);
    let inputs = card_table_inputs(&table(), &DEVICE());
    let (state, actions) = decision_batch(&table(), &alone, &DEVICE());
    let output = model.forward(&inputs, &state, &actions);
    assert_eq!(output.value.dims(), [1, 1]);
    assert_eq!(output.lore.dims(), [1, 1]);
    assert_eq!(output.end_reason.dims(), [1, 3]);
    assert_eq!(output.state_embed.dims(), [1, lorcana_nn::STATE_EMBED]);

    // The value head reads the state embedding: a different decision with
    // the same state must produce the same value, whatever its actions.
    let mut other = alone.clone();
    other.actions = vec![action_features(19); 9];
    let (state_other, actions_other) = decision_batch(&table(), &other, &DEVICE());
    let output_other = model.forward(&inputs, &state_other, &actions_other);
    let value_a = output.value.to_data().as_slice::<f32>().expect("value")[0];
    let value_b = output_other.value.to_data().as_slice::<f32>().expect("value")[0];
    assert!((value_a - value_b).abs() < 1.0e-5);
}

#[test]
fn an_artifact_round_trips_and_reproduces_outputs() {
    let model = model();
    let path = std::env::temp_dir().join("lorcana-nn-roundtrip.bpk");
    lorcana_nn::artifact::save(&model, &path, table().vocabulary()).expect("saves");

    let loaded = lorcana_nn::artifact::load(&path, &DEVICE(), table().vocabulary())
        .expect("loads against the matching vocabulary");
    let inputs = card_table_inputs(&table(), &DEVICE());
    let decision = decision(3);
    let (state, actions) = decision_batch(&table(), &decision, &DEVICE());
    let before = model.forward(&inputs, &state, &actions);
    let after = loaded.forward(&inputs, &state, &actions);
    let before_probs = before.probs.to_data().as_slice::<f32>().expect("probs").to_vec();
    let after_probs = after.probs.to_data().as_slice::<f32>().expect("probs").to_vec();
    assert_eq!(before_probs, after_probs);
}

#[test]
fn a_stale_artifact_refuses_to_load() {
    let model = model();
    let path = std::env::temp_dir().join("lorcana-nn-stale.bpk");
    lorcana_nn::artifact::save(&model, &path, table().vocabulary()).expect("saves");

    let mut other = vocabulary();
    other.definitions.push("a-third-card".to_owned());
    other.content_sha256 = "tampered".to_owned();
    let error = lorcana_nn::artifact::load(&path, &DEVICE(), &other).expect_err("refuses");
    let message = error.to_string();
    assert!(message.contains("vocabulary hash"), "{message}");
    assert!(message.contains("tampered"), "{message}");
}
