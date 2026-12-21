//! MAP-Elites deck search over behavioral descriptors (openspec
//! `add-search-and-deck-methodology`, capability `deck-map-elites`,
//! design D6).
//!
//! The crate evolves legality-valid decks across a grid of *behavioral*
//! descriptors — pace / aggression proxy, control density, curve position
//! (design D6's 2026-12-18 behavioral-first revision). Each archive cell
//! holds the highest-fitness genome that lands in it, where fitness is a
//! fixed-budget game set against the configured fitness-opponent suite
//! (the tunable strategy profiles plus the reference heuristic — named a
//! *suite*, never an opponent *pool*, to avoid colliding with the
//! training lever's snapshot pool).
//!
//! Seams:
//!
//! - [`Genome`]: a deck as definition-ID counts; the search never
//!   generates illegal decks — every mutation proposes through
//!   [`mutations::Mutator`], which validates through `FormatRules` with a
//!   bounded propose-validate-retry and reports exhaustion as a skip.
//! - [`archive::Archive`]: the grid; ink pair and strategy label ride on
//!   cells as *metadata*, never as keys.
//! - [`fitness::evaluate`]: deterministic per (run seed, genome, suite,
//!   budget).
//! - [`search::run`]: the loop — anchors-seeded (or random-seeded)
//!   init, stratified across the strategy basins, mutation-driven
//!   children, archive-recorded elites.
//! - [`export`]: the archive JSON plus every elite as an
//!   arena-playable decklist in the anchors fixture's shape.
//! - [`synergy`]: the optional mined-pairs shaping term; an absent or
//!   hash-mismatched artifact leaves fitness unshaped without error.

pub mod archive;
pub mod descriptors;
pub mod export;
pub mod fitness;
pub mod genome;
pub mod mutations;
pub mod reachability;
pub mod search;
pub mod synergy;

pub use archive::{Archive, Cell, CellMetadata};
pub use descriptors::{
    archive_key, band, band_over, curve_band, Bands, Descriptors, CONTROL_BANDS, CONTROL_RANGE,
    CURVE_BANDS, CURVE_COST_RANGE, DEFAULT_BANDS, PACE_BANDS, PACE_RANGE,
};
pub use fitness::{evaluate, FitnessConfig, FitnessOpponent, FitnessScore, OpponentSuite};
pub use genome::Genome;
pub use mutations::{
    mutate, MutationKind, MutationOutcome, Mutator, MUTATION_KINDS, REPAIR_RETRIES,
};
pub use search::{run, SearchConfig, SearchOutcome, SpreadReport, StrategySummary};
pub use synergy::{load, LoadOutcome, SynergyShaping, SHAPING_WEIGHT};
