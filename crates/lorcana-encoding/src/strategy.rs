//! The structural strategy classifier (openspec
//! `add-search-and-deck-methodology`, design D6's behavioral-first
//! revision, 2026-12-18): behavioral measures computed from typed card
//! features feed an ordered rule cascade that assigns one strategy label
//! per decklist.
//!
//! Everything here is composition-based and rotation-proof: the measures
//! read the typed AST through [`crate::card::definition_families`], never
//! rules text, and never a card ID. The classifier is a pure function of
//! its inputs — deterministic per decklist — and serde-only so it runs
//! inside the wasm client.
//!
//! Thresholds are hand-documented constants (see the cascade below) and
//! calibrate against the anchor corpus once human-labeled tournament
//! decks are available — the labeled anchors are the ground truth the
//! thresholds must reproduce.
//!
//! The ordered cascade (first match wins):
//!
//! 1. **Combo** — win-condition concentration high: the share of copies
//!    that are win-con characters (lore ≥ [`WINCON_CHARACTER_LORE_MIN`])
//!    is at least [`COMBO_WINCON_SHARE`], and either the biggest win-con
//!    character holds at least [`COMBO_CONCENTRATION`] of those copies or
//!    (when synergy priors exist) at least
//!    [`COMBO_HIGH_LIFT_SHARE`] of the deck's copies sit in high-lift
//!    pairs.
//! 2. **Disruption** — the discard-operator share of the deck is at
//!    least [`DISRUPTION_DISCARD_SHARE`].
//! 3. **Control** — control density (disruptive-op share) is at least
//!    [`CONTROL_CONTROL_DENSITY`] while pace is below [`CONTROL_PACE_MAX`].
//! 4. **Aggro** — pace is at least [`AGGRO_PACE_MIN`] while the curve
//!    (mean ink cost) is at most [`AGGRO_MEAN_COST_MAX`].
//! 5. **Ramp** — acceleration share (cost-reduction / extra-ink effects)
//!    is at least [`RAMP_ACCEL_SHARE`] while the curve is at least
//!    [`RAMP_MEAN_COST_MIN`].
//! 6. **Tempo / Midrange** — the residual; pace at or above the standing
//!    median [`PACE_MEDIAN`] labels Tempo, below labels Midrange.

use serde::{Deserialize, Serialize};

use lorcana_core::schema::{CardDefinition, CardKind};

use crate::card::definition_families;

/// The cost at or under which a character counts as "cheap" for the pace
/// proxy (the deck's cheap-character density).
pub const CHEAP_CHARACTER_COST_MAX: u8 = 2;

/// The lore at or above which a character counts as a win-condition
/// character (the combo cascade's concentration suite).
pub const WINCON_CHARACTER_LORE_MIN: i32 = 2;

/// Combo: the minimum share of the deck's copies that are win-con
/// characters.
pub const COMBO_WINCON_SHARE: f64 = 0.20;

/// Combo: the share of the win-con suite's copies the single most-copied
/// win-con character must hold.
pub const COMBO_CONCENTRATION: f64 = 0.35;

/// Combo: the share of the deck's copies inside high-lift synergy pairs
/// that satisfies the concentration clause when synergy priors exist.
pub const COMBO_HIGH_LIFT_SHARE: f64 = 0.20;

/// Disruption: the minimum share of copies carrying a discard operator.
pub const DISRUPTION_DISCARD_SHARE: f64 = 0.12;

/// Control: the minimum control density (disruptive-op share).
pub const CONTROL_CONTROL_DENSITY: f64 = 0.25;

/// Control: the maximum pace under which high control density reads as
/// control rather than aggressive disruption.
pub const CONTROL_PACE_MAX: f64 = 0.40;

/// Aggro: the minimum pace.
pub const AGGRO_PACE_MIN: f64 = 0.55;

/// Aggro: the maximum mean ink cost (the low curve clause).
pub const AGGRO_MEAN_COST_MAX: f64 = 3.0;

/// Ramp: the minimum acceleration share (cost-reduction / extra-ink
/// effects).
pub const RAMP_ACCEL_SHARE: f64 = 0.08;

/// Ramp: the minimum mean ink cost (the high curve clause).
pub const RAMP_MEAN_COST_MIN: f64 = 4.0;

/// The standing pace median the residual cascade splits on; the value
/// calibrates against the anchor corpus (the labeled decks' pace median)
/// as they accumulate.
pub const PACE_MEDIAN: f64 = 0.45;

/// The lore-per-cost ratio at which the pace proxy's efficiency term
/// saturates (a character suite gaining its cost in lore is maximally
/// efficient).
pub const PACE_LORE_PER_COST_NORM: f64 = 1.0;

/// The lift at or above which a mined pair counts as high-lift for the
/// classifier's synergy clause and the deck search's shaping term.
pub const SYNERGY_HIGH_LIFT: f64 = 1.5;

/// The effect-operation family names the control-density measure counts
/// as disruptive: banish, damage, discard, and return-to-hand operators
/// (design D6's behavioral-first note).
pub const DISRUPTIVE_OPS: [&str; 6] =
    ["Banish", "DealDamage", "PutDamage", "Discard", "MoveCards", "MoveReferencedCards"];

/// The effect-operation family names the acceleration share counts:
/// cost-reduction and extra-ink effects, static or created.
pub const ACCELERATION_OPS: [&str; 3] =
    ["CreatePaymentReduction", "StaticPaymentReduction", "StaticAdditionalInk"];

/// The structural strategy labels, in cascade order.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum StrategyLabel {
    /// Win-condition concentration (the cascade's first rule).
    Combo,
    /// Discard-operator share high.
    Disruption,
    /// Control density high while pace is low.
    Control,
    /// Pace high while the curve is low.
    Aggro,
    /// Acceleration share high while the curve is high.
    Ramp,
    /// The residual, pace at or above the standing median.
    Tempo,
    /// The residual, pace below the standing median.
    Midrange,
}

impl StrategyLabel {
    /// The label's stable name (report keys, archive metadata).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Combo => "Combo",
            Self::Disruption => "Disruption",
            Self::Control => "Control",
            Self::Aggro => "Aggro",
            Self::Ramp => "Ramp",
            Self::Tempo => "Tempo",
            Self::Midrange => "Midrange",
        }
    }

    /// Every label, in cascade order.
    #[must_use]
    pub const fn all() -> [Self; 7] {
        [
            Self::Combo,
            Self::Disruption,
            Self::Control,
            Self::Aggro,
            Self::Ramp,
            Self::Tempo,
            Self::Midrange,
        ]
    }
}

impl std::fmt::Display for StrategyLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The behavioral measures one deck's composition produces. Every share
/// is over the deck's copies; every rate is a plain `f64` in `[0, 1]`
/// except the mean cost and the lore-per-cost ratio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeckMeasures {
    /// Total copies in the deck.
    pub total_copies: usize,
    /// The mean printed ink cost over all copies.
    pub mean_cost: f64,
    /// The share of copies that are characters costing at most
    /// [`CHEAP_CHARACTER_COST_MAX`].
    pub cheap_character_density: f64,
    /// Summed character lore over summed character cost (0.0 with no
    /// characters).
    pub lore_per_cost: f64,
    /// The pace / aggression proxy: half cheap-character density, half
    /// lore-per-cost efficiency saturated at
    /// [`PACE_LORE_PER_COST_NORM`].
    pub pace: f64,
    /// The share of copies whose typed effects carry a disruptive
    /// operator ([`DISRUPTIVE_OPS`]).
    pub control_density: f64,
    /// The share of copies whose typed effects carry a discard operator.
    pub discard_share: f64,
    /// The share of copies carrying acceleration
    /// ([`ACCELERATION_OPS`]).
    pub accel_share: f64,
    /// The share of copies that are win-con characters (lore ≥
    /// [`WINCON_CHARACTER_LORE_MIN`]).
    pub wincon_share: f64,
    /// Within the win-con suite, the share of copies the single
    /// most-copied win-con character holds (1.0 when the suite is one
    /// card's copies; 0.0 with no win-con characters).
    pub wincon_concentration: f64,
}

/// Computes the behavioral measures for a deck given as
/// (definition, copies) pairs. The caller resolves definitions; the
/// function is a pure fold, deterministic per decklist.
#[expect(
    clippy::cast_precision_loss,
    reason = "copy counts, costs, and lore are small integers; f64 represents them exactly"
)]
#[must_use]
pub fn deck_measures<'a>(
    cards: impl IntoIterator<Item = (&'a CardDefinition, u32)>,
) -> DeckMeasures {
    let mut total_copies = 0usize;
    let mut cost_sum = 0i64;
    let mut cheap_character_copies = 0usize;
    let mut lore_sum = 0i64;
    let mut character_cost_sum = 0i64;
    let mut control_copies = 0usize;
    let mut discard_copies = 0usize;
    let mut accel_copies = 0usize;
    // Win-con character copies by definition, for the concentration term.
    let mut wincon_copies: Vec<(String, usize)> = Vec::new();

    for (definition, copies) in cards {
        let copies = usize::try_from(copies).unwrap_or(0);
        let copies_i64 = i64::try_from(copies).unwrap_or(i64::MAX);
        total_copies += copies;
        cost_sum += i64::from(definition.cost) * copies_i64;
        let families = definition_families(definition);

        if let CardKind::Character { lore, .. } = &definition.kind {
            if definition.cost <= CHEAP_CHARACTER_COST_MAX {
                cheap_character_copies += copies;
            }
            lore_sum += i64::from(*lore) * copies_i64;
            character_cost_sum += i64::from(definition.cost) * copies_i64;
            if *lore >= WINCON_CHARACTER_LORE_MIN {
                wincon_copies.push((definition.id.as_str().to_owned(), copies));
            }
        }
        let disruptive = DISRUPTIVE_OPS.iter().any(|op| families.effect_ops.contains(*op));
        if disruptive {
            control_copies += copies;
        }
        if families.effect_ops.contains("Discard") {
            discard_copies += copies;
        }
        if ACCELERATION_OPS.iter().any(|op| families.effect_ops.contains(*op)) {
            accel_copies += copies;
        }
    }

    let total = total_copies as f64;
    let cheap_character_density =
        if total_copies == 0 { 0.0 } else { cheap_character_copies as f64 / total };
    let lore_per_cost =
        if character_cost_sum == 0 { 0.0 } else { lore_sum as f64 / character_cost_sum as f64 };
    let efficiency = (lore_per_cost / PACE_LORE_PER_COST_NORM).min(1.0);
    let pace = 0.5 * cheap_character_density + 0.5 * efficiency;
    let wincon_total: usize = wincon_copies.iter().map(|(_, copies)| *copies).sum();
    let wincon_concentration = if wincon_total == 0 {
        0.0
    } else {
        let biggest = wincon_copies.iter().map(|(_, copies)| *copies).max().unwrap_or(0);
        biggest as f64 / wincon_total as f64
    };

    DeckMeasures {
        total_copies,
        mean_cost: if total_copies == 0 { 0.0 } else { cost_sum as f64 / total },
        cheap_character_density,
        lore_per_cost,
        pace,
        control_density: if total_copies == 0 { 0.0 } else { control_copies as f64 / total },
        discard_share: if total_copies == 0 { 0.0 } else { discard_copies as f64 / total },
        accel_share: if total_copies == 0 { 0.0 } else { accel_copies as f64 / total },
        wincon_share: if total_copies == 0 { 0.0 } else { wincon_total as f64 / total },
        wincon_concentration,
    }
}

/// The high-lift share input for [`classify`]: the share of the deck's
/// copies that sit in synergy pairs whose lift is at least
/// [`SYNERGY_HIGH_LIFT`], when synergy priors exist. `None` means the
/// priors are absent and the combo cascade's synergy clause is skipped.
pub type HighLiftShare = Option<f64>;

/// Assigns one structural strategy through the ordered rule cascade (the
/// module docs carry the rules and thresholds). Deterministic per
/// decklist: a pure function of the measures and the optional high-lift
/// share.
#[must_use]
pub fn classify(measures: &DeckMeasures, high_lift_share: HighLiftShare) -> StrategyLabel {
    let synergy_clause = match high_lift_share {
        Some(share) => share >= COMBO_HIGH_LIFT_SHARE,
        None => false,
    };
    if measures.wincon_share >= COMBO_WINCON_SHARE
        && (measures.wincon_concentration >= COMBO_CONCENTRATION || synergy_clause)
    {
        return StrategyLabel::Combo;
    }
    if measures.discard_share >= DISRUPTION_DISCARD_SHARE {
        return StrategyLabel::Disruption;
    }
    if measures.control_density >= CONTROL_CONTROL_DENSITY && measures.pace < CONTROL_PACE_MAX {
        return StrategyLabel::Control;
    }
    if measures.pace >= AGGRO_PACE_MIN && measures.mean_cost <= AGGRO_MEAN_COST_MAX {
        return StrategyLabel::Aggro;
    }
    if measures.accel_share >= RAMP_ACCEL_SHARE && measures.mean_cost >= RAMP_MEAN_COST_MIN {
        return StrategyLabel::Ramp;
    }
    if measures.pace >= PACE_MEDIAN {
        StrategyLabel::Tempo
    } else {
        StrategyLabel::Midrange
    }
}
