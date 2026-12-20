//! The MAP-Elites archive: a grid over banded behavioral descriptors in
//! which each occupied cell holds its highest-fitness genome. Better
//! replaces within a cell (strictly greater fitness — ties keep the
//! incumbent, so the archive is a deterministic function of the record
//! sequence); distinct cells coexist by construction of the key.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use lorcana_core::schema::Ink;

use crate::descriptors::{ArchiveKey, DEFAULT_BANDS};
use crate::genome::Genome;
use lorcana_encoding::StrategyLabel;

/// A cell's non-key metadata: the deck's ink pair and its structural
/// strategy label (design D6: useful for humans reading the archive,
/// never grid keys).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellMetadata {
    /// The deck's selected inks, in the schema's ink order.
    pub inks: Vec<Ink>,
    /// The strategy classifier's label for the deck.
    pub strategy: StrategyLabel,
}

/// One occupied archive cell: its key, its elite genome, the fitness that
/// won the cell, and how the elite got there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// The cell's grid coordinates.
    pub key: ArchiveKey,
    /// The elite deck.
    pub genome: Genome,
    /// The elite's fitness (win rate over the fixed-budget game set,
    /// plus any synergy shaping).
    pub fitness: f64,
    /// How many fitness games backed the elite's score.
    pub games: usize,
    /// The generation that produced the elite (0 = the init population).
    pub generation: usize,
    /// The ink pair and strategy label (metadata, not keys).
    pub metadata: CellMetadata,
}

/// The archive grid: key -> the cell's elite. Iteration is in
/// key order, so every consumer sees a deterministic sequence.
#[derive(Clone, Debug)]
pub struct Archive {
    bands: crate::descriptors::Bands,
    cells: BTreeMap<ArchiveKey, Cell>,
}

impl Default for Archive {
    fn default() -> Self {
        Self::new(DEFAULT_BANDS)
    }
}

impl Archive {
    /// An empty archive over the given band counts.
    #[must_use]
    pub fn new(bands: crate::descriptors::Bands) -> Self {
        Self { bands, cells: BTreeMap::new() }
    }

    /// The grid's band counts.
    #[must_use]
    pub const fn bands(&self) -> crate::descriptors::Bands {
        self.bands
    }

    /// Records a candidate into its cell. A candidate with *strictly*
    /// greater fitness than the incumbent replaces it; equal fitness
    /// keeps the incumbent, so the archive contents are a deterministic
    /// function of the record order. Returns whether the candidate
    /// entered the archive.
    pub fn record(&mut self, candidate: Cell) -> bool {
        match self.cells.get(&candidate.key) {
            Some(incumbent) if candidate.fitness <= incumbent.fitness => false,
            _ => {
                self.cells.insert(candidate.key, candidate);
                true
            }
        }
    }

    /// The cell's elite, when the cell is occupied.
    #[must_use]
    pub fn cell(&self, key: &ArchiveKey) -> Option<&Cell> {
        self.cells.get(key)
    }

    /// Every occupied cell, in key order.
    pub fn occupied(&self) -> impl Iterator<Item = &Cell> {
        self.cells.values()
    }

    /// How many cells are occupied.
    #[must_use]
    pub fn occupied_len(&self) -> usize {
        self.cells.len()
    }

    /// The grid's total cell count (the band counts' product).
    #[must_use]
    pub fn total_cells(&self) -> usize {
        self.bands.0 * self.bands.1 * self.bands.2
    }
}
