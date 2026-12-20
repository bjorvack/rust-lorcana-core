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

/// The mean cost the curve bands normalize over: a mean cost at or above
/// this saturates the top band.
pub const CURVE_COST_MAX: f64 = 8.0;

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
            pace: band(self.pace, bands.0),
            control: band(self.control_density, bands.1),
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

/// Bands a mean ink cost over `[0, CURVE_COST_MAX]` into `bands`
/// equal-width intervals (the single-card cost bands the mutation
/// taxonomy uses share the same banding).
#[must_use]
pub fn curve_band(value: f64, bands: usize) -> u8 {
    band(value / CURVE_COST_MAX, bands)
}
