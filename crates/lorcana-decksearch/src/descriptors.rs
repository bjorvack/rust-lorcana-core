//! The behavioral descriptors and their grid bands (design D6's
//! behavioral-first revision): the archive keys are bands over
//! composition-measured pace / aggression proxy, control density, and
//! curve position, all computed from typed card features through
//! [`lorcana_encoding::deck_measures`]. Ink pair and strategy label are
//! cell *metadata*, never keys.

use serde::{Deserialize, Serialize};

use lorcana_encoding::DeckMeasures;

/// The pace / aggression proxy's band count (the grid's first dimension).
pub const PACE_BANDS: usize = 4;

/// The control-density band count (the grid's second dimension).
pub const CONTROL_BANDS: usize = 4;

/// The curve-position band count (the grid's third dimension).
pub const CURVE_BANDS: usize = 4;

/// The default grid: 4 × 4 × 4 = 64 cells. Design D9's open question —
/// whether three descriptors are too coarse or too fine — is answered by
/// the first search's recorded spread, not by the default.
pub const DEFAULT_BANDS: (usize, usize, usize) = (PACE_BANDS, CONTROL_BANDS, CURVE_BANDS);

/// The pace range the bands span, `(lo, hi)`: the span legal decks reach
/// (measured 0.135–0.672 over 1,498 sampled decks, 2026-12-21; see
/// `docs/ai-arena.md` § Descriptor reachability), rounded inward to the
/// 5th–95th percentile. Values outside clamp into the end bands.
pub const PACE_RANGE: (f64, f64) = (0.15, 0.65);

/// The control-density range the bands span (measured 0.033–0.450).
pub const CONTROL_RANGE: (f64, f64) = (0.05, 0.40);

/// The mean-cost range the curve bands span (measured 1.85–5.97).
pub const CURVE_COST_RANGE: (f64, f64) = (2.0, 5.5);

/// An archive cell's grid coordinates: banded behavioral descriptors.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ArchiveKey {
    /// The pace band index, in `[0, PACE_BANDS)`.
    pub pace: u8,
    /// The control-density band index, in `[0, CONTROL_BANDS)`.
    pub control: u8,
    /// The curve band index, in `[0, CURVE_BANDS)`.
    pub curve: u8,
}

impl ArchiveKey {
    /// The key's band counts, in field order (the grid's dimensions).
    #[must_use]
    pub const fn bands(self) -> (usize, usize, usize) {
        (PACE_BANDS, CONTROL_BANDS, CURVE_BANDS)
    }
}

/// The grid's band counts (pace, control, curve).
pub type Bands = (usize, usize, usize);

impl std::fmt::Display for ArchiveKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "pace{}xcontrol{}xcurve{}", self.pace, self.control, self.curve)
    }
}

/// A deck's raw behavioral descriptor values (the measures the bands
/// quantize). Composed from the encoding crate's measures so the
/// classifier and the archive read one source of truth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Descriptors {
    /// The pace / aggression proxy, in `[0, 1]`.
    pub pace: f64,
    /// The control density (disruptive-op share), in `[0, 1]`.
    pub control_density: f64,
    /// The mean printed ink cost over all copies.
    pub mean_cost: f64,
}

impl Descriptors {
    /// Extracts the descriptors from the behavioral measures.
    #[must_use]
    pub const fn from_measures(measures: &DeckMeasures) -> Self {
        Self {
            pace: measures.pace,
            control_density: measures.control_density,
            mean_cost: measures.mean_cost,
        }
    }

    /// The deck's archive key over the given band counts.
    #[must_use]
    pub fn archive_key(&self, bands: Bands) -> ArchiveKey {
        ArchiveKey {
            pace: band_over(self.pace, PACE_RANGE, bands.0),
            control: band_over(self.control_density, CONTROL_RANGE, bands.1),
            curve: curve_band(self.mean_cost, bands.2),
        }
    }
}

/// The archive key for a deck's measures over the given band counts.
#[must_use]
pub fn archive_key(measures: &DeckMeasures, bands: Bands) -> ArchiveKey {
    Descriptors::from_measures(measures).archive_key(bands)
}

/// Bands a value in `[0, 1]` into `bands` equal-width intervals; values
/// outside the range clamp into the first or last band.
#[must_use]
pub fn band(value: f64, bands: usize) -> u8 {
    if value <= 0.0 || bands == 0 {
        return 0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "band counts are small integers; f64 represents them exactly"
    )]
    let bands = bands as f64;
    let index = (value * bands).floor().clamp(0.0, bands - 1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the clamped floor is a whole number in [0, bands); the truncation is the conversion"
    )]
    let flat = index as usize;
    u8::try_from(flat).unwrap_or(u8::MAX)
}

/// Bands `value` over `range = (lo, hi)` into `bands` equal-width
/// intervals; values outside the range clamp into the first or last band.
#[must_use]
pub fn band_over(value: f64, range: (f64, f64), bands: usize) -> u8 {
    let (lo, hi) = range;
    band((value - lo) / (hi - lo), bands)
}

/// Bands a mean ink cost over [`CURVE_COST_RANGE`] into `bands`
/// equal-width intervals (the single-card cost bands the mutation
/// taxonomy uses share the same banding).
#[must_use]
pub fn curve_band(value: f64, bands: usize) -> u8 {
    band_over(value, CURVE_COST_RANGE, bands)
}
