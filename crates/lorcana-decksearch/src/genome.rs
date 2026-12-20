//! A deck as data: definition-ID counts with the identity and decklist
//! conversions the search, the archive, and the exporters share.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use lorcana_cards::legality::{DeckEntry, DeckList};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Ink};
use lorcana_core::sha256::sha256_hex;

/// One candidate deck: copies per definition ID. Ordering is
/// deterministic (definition-ID sorted), so a genome's identity, hash,
/// and serialized form are stable.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Genome {
    counts: BTreeMap<CardDefinitionId, u32>,
}

impl Genome {
    /// Builds a genome from definition-ID counts.
    #[must_use]
    pub fn new(counts: BTreeMap<CardDefinitionId, u32>) -> Self {
        Self { counts }
    }

    /// Builds a genome from (definition, copies) pairs.
    #[must_use]
    pub fn from_pairs(pairs: impl IntoIterator<Item = (CardDefinitionId, u32)>) -> Self {
        Self { counts: pairs.into_iter().collect() }
    }

    /// The counts, in definition-ID order.
    #[must_use]
    pub fn counts(&self) -> &BTreeMap<CardDefinitionId, u32> {
        &self.counts
    }

    /// Mutable count access for the mutation operator (crate-internal:
    /// the taxonomy is the only writer outside the constructors).
    pub(crate) fn counts_mut(&mut self) -> &mut BTreeMap<CardDefinitionId, u32> {
        &mut self.counts
    }

    /// The per-copy decklist a seat plays: definitions sorted, each
    /// repeated by its copy count — exactly what `TurnMachine::setup`
    /// places in the seat's deck zone.
    #[must_use]
    pub fn decklist(&self) -> Vec<CardDefinitionId> {
        let mut list = Vec::new();
        for (definition, count) in &self.counts {
            for _ in 0..usize::try_from(*count).unwrap_or(0) {
                list.push(definition.clone());
            }
        }
        list
    }

    /// The deck's total copies.
    #[must_use]
    pub fn total_copies(&self) -> u32 {
        self.counts.values().copied().sum()
    }

    /// The `DeckList` legality validation consumes: inks are the sorted
    /// union of the member definitions' inks, entries are sorted by
    /// definition ID.
    #[must_use]
    pub fn to_deck_list(
        &self,
        definitions: &BTreeMap<CardDefinitionId, CardDefinition>,
    ) -> DeckList {
        let mut inks: Vec<Ink> = Vec::new();
        for definition in self.counts.keys() {
            if let Some(card) = definitions.get(definition) {
                inks.extend(card.inks.as_slice().iter().copied());
            }
        }
        inks.sort();
        inks.dedup();
        DeckList {
            inks,
            entries: self
                .counts
                .iter()
                .map(|(definition, copies)| DeckEntry {
                    definition: definition.clone(),
                    copies: *copies,
                })
                .collect(),
        }
    }

    /// The identity hash: SHA-256 over the sorted `definition count`
    /// lines (the anchors importer's deck identity).
    ///
    /// # Panics
    ///
    /// Never in practice: the input is a bounded in-memory string, and
    /// the hashing function's only failure is input length.
    #[must_use]
    pub fn identity_hash(&self) -> String {
        let mut content = String::new();
        for (definition, count) in &self.counts {
            content.push_str(definition.as_str());
            content.push(' ');
            content.push_str(&count.to_string());
            content.push('\n');
        }
        // The input is a bounded in-memory string, so hashing cannot
        // fail; the empty fallback never collides with a real deck.
        sha256_hex(content.as_bytes()).unwrap_or_default()
    }

    /// The 64-bit fitness-seed material: the identity hash's leading 16
    /// hex characters. Games keyed on this plus the run seed are
    /// deterministic per (run seed, genome) and independent of evaluation
    /// order.
    #[must_use]
    pub fn seed_hash(&self) -> u64 {
        let hash = self.identity_hash();
        u64::from_str_radix(hash.get(0..16).unwrap_or("0"), 16).unwrap_or(0)
    }
}
