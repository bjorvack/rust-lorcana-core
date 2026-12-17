//! The card feature table: every vocabulary definition's
//! [`CardFeatures`] flattened into one row-major float matrix.
//!
//! The model runs its card encoder over this table once per forward pass
//! and gathers rows for state slots and action references, so every pass
//! sees current weights and the table itself is plain data. Row widths
//! derive from the vocabulary's family sizes, and the vocabulary hash is
//! bound into artifacts, so a table can never be paired with a model whose
//! row layout it does not match.

use std::collections::BTreeMap;

use lorcana_core::schema::CardDefinitionId;
use lorcana_encoding::{CardFeatures, CardVocabulary, UNKNOWN_DEFINITION_INDEX};

/// The flattened per-definition card inputs.
///
/// Each row is the numeric block followed by one multi-hot block per
/// vocabulary family; every block reserves its last slot for the unknown
/// bucket. The exact layout is [`CardTable::row_width`] wide and derived
/// from the vocabulary, so it can only be built against the vocabulary it
/// was generated from (the artifact contract binds the hash).
#[derive(Clone, Debug)]
pub struct CardTable {
    /// The vocabulary the rows were built against.
    vocabulary: CardVocabulary,
    /// Per-family multi-hot widths (family size + unknown slot).
    family_widths: Vec<usize>,
    /// Row-major `[definitions + 1, row_width]`; the last row is the
    /// unknown row (all zeros).
    rows: Vec<f32>,
}

impl CardTable {
    /// The row layout: the 15-float numeric block, then one multi-hot
    /// block per family in vocabulary order, each family's width being its
    /// size plus the unknown slot.
    ///
    /// Numeric block: cost, inkable, kind one-hot (4), song, strength,
    /// willpower, lore, inks one-hot (6).
    #[must_use]
    pub fn row_width(vocabulary: &CardVocabulary) -> usize {
        15 + vocabulary.classifications.len()
            + vocabulary.keywords.len()
            + vocabulary.effect_ops.len()
            + vocabulary.trigger_kinds.len()
            + vocabulary.play_options.len()
            + 5
    }

    /// Builds the table for `vocabulary` from every known definition's
    /// features.
    #[must_use]
    pub fn new(
        vocabulary: &CardVocabulary,
        features: &BTreeMap<CardDefinitionId, CardFeatures>,
    ) -> Self {
        let family_widths = [
            vocabulary.classifications.len() + 1,
            vocabulary.keywords.len() + 1,
            vocabulary.effect_ops.len() + 1,
            vocabulary.trigger_kinds.len() + 1,
            vocabulary.play_options.len() + 1,
        ];
        let row_width = Self::row_width(vocabulary);
        let unknown_row = vocabulary.definitions.len();
        let mut rows = vec![0.0; (unknown_row + 1) * row_width];
        for (id, card) in features {
            if let Some(row_index) = vocabulary.definition_index(id) {
                write_row(
                    &mut rows[row_index * row_width..(row_index + 1) * row_width],
                    card,
                    &family_widths,
                );
            }
        }
        Self { vocabulary: vocabulary.clone(), family_widths: family_widths.to_vec(), rows }
    }

    /// The vocabulary the table was built against.
    #[must_use]
    pub fn vocabulary(&self) -> &CardVocabulary {
        &self.vocabulary
    }

    /// The multi-hot widths per family, in row order.
    #[must_use]
    pub fn family_widths(&self) -> &[usize] {
        &self.family_widths
    }

    /// The number of embedding rows: one per definition plus the unknown
    /// row.
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.vocabulary.definitions.len() + 1
    }

    /// The embedding row a definition index addresses; the unknown
    /// sentinel maps to the table's unknown row.
    #[must_use]
    pub fn row_of(&self, definition_index: usize) -> usize {
        if definition_index == UNKNOWN_DEFINITION_INDEX
            || definition_index >= self.vocabulary.definitions.len()
        {
            self.vocabulary.definitions.len()
        } else {
            definition_index
        }
    }

    /// The flattened row data, row-major.
    #[must_use]
    pub fn rows(&self) -> &[f32] {
        &self.rows
    }
}

/// Multi-hot writes: set one 1.0 per listed index, mapping out-of-range
/// indices (unknown bucket indices) to the block's unknown slot.
fn multi_hot(row: &mut [f32], offset: usize, width: usize, indices: &[usize]) {
    for index in indices {
        let slot = if *index < width - 1 { *index } else { width - 1 };
        row[offset + slot] = 1.0;
    }
}

fn write_row(row: &mut [f32], card: &CardFeatures, family_widths: &[usize]) {
    row[0] = card.cost;
    row[1] = card.inkable;
    row[2 + card.kind] = 1.0;
    row[6] = card.song;
    row[7] = card.strength;
    row[8] = card.willpower;
    row[9] = card.lore;
    row[10..16].copy_from_slice(&card.inks);
    let mut offset = 15;
    for (width, values) in family_widths.iter().copied().zip([
        &card.classifications,
        &card.keywords,
        &card.effect_ops,
        &card.trigger_kinds,
        &card.play_options,
    ]) {
        multi_hot(row, offset, width, values);
        offset += width;
    }
}
