//! Rating and sequential comparison math: the exact binomial SPRT,
//! win-rate ↔ Elo conversions, and the incremental K-factor ladder.
//!
//! Lorcana has no draws, so the likelihood of a game sequence under a
//! hypothesis is binomial in the win count and the log-likelihood ratio
//! accumulates exactly over the game sequence — no normal approximation.
//! The decision is a pure function of the game-result sequence
//! (design D2): replaying the same sequence reproduces the same LLR
//! trajectory and the same decision.
//!
//! Usage rules (design D3): SPRT answers pass/fail questions ("is A
//! stronger than B, at these error rates?"); Elo is a scale for ordering
//! and tracking agents *under a fixed corpus and opponent set*. Ratings
//! measured on different corpora are not comparable.

use serde::{Deserialize, Serialize};

/// One game outcome from the perspective of the rated agent.
///
/// Lorcana has no draws (CR 1.8): a game ends with exactly one winner,
/// so there is no draw outcome.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    /// The rated agent won the game.
    Win,
    /// The rated agent lost the game.
    Loss,
}

/// The SPRT decision at the configured error rates.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Decision {
    /// The evidence supports H1: the true win rate corresponds to at
    /// least the `elo1` bound.
    H1,
    /// The evidence supports H0: the true win rate is at the `elo0`
    /// bound.
    H0,
    /// The LLR sits between the bounds; more games are needed.
    Undecided,
}

/// The SPRT hypothesis pair and error rates.
///
/// Defaults follow the standard pair: `alpha = beta = 0.05`,
/// `elo0 = 0`, `elo1 = 25`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SprtConfig {
    /// The false-accept rate for H1 (type-I error).
    pub alpha: f64,
    /// The false-reject rate for H1 (type-II error).
    pub beta: f64,
    /// The Elo difference H0 claims (the "no better than" bound).
    pub elo0: f64,
    /// The Elo difference H1 claims (the "at least this much better"
    /// bound).
    pub elo1: f64,
}

impl Default for SprtConfig {
    fn default() -> Self {
        Self { alpha: 0.05, beta: 0.05, elo0: 0.0, elo1: 25.0 }
    }
}

/// The exact binomial SPRT over a win/loss game sequence.
///
/// Each game adds `ln(w1/w0)` for a win and `ln((1-w1)/(1-w0))` for a
/// loss, where `w0`/`w1` are the win probabilities implied by `elo0`/
/// `elo1`. The decision bounds are `ln(beta/(1-alpha))` (H0) and
/// `ln((1-beta)/alpha)` (H1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprt {
    llr_win: f64,
    llr_loss: f64,
    lower: f64,
    upper: f64,
    llr: f64,
}

impl Sprt {
    /// Creates an SPRT with a fresh (zero) LLR.
    ///
    /// # Panics
    ///
    /// Never in practice: the constructor is infallible for finite
    /// configuration values. Non-finite or out-of-domain values
    /// (`alpha`/`beta` outside (0, 1)) produce non-finite bounds and a
    /// permanently [`Decision::Undecided`] SPRT; validation belongs to
    /// the caller's configuration surface.
    #[must_use]
    pub fn new(config: &SprtConfig) -> Self {
        let w0 = elo_diff_to_win_rate(config.elo0);
        let w1 = elo_diff_to_win_rate(config.elo1);
        Self {
            llr_win: (w1 / w0).ln(),
            llr_loss: ((1.0 - w1) / (1.0 - w0)).ln(),
            lower: (config.beta / (1.0 - config.alpha)).ln(),
            upper: ((1.0 - config.beta) / config.alpha).ln(),
            llr: 0.0,
        }
    }

    /// The LLR added by one win (hand-checkable in tests).
    #[must_use]
    pub const fn llr_per_win(&self) -> f64 {
        self.llr_win
    }

    /// The LLR added by one loss (hand-checkable in tests).
    #[must_use]
    pub const fn llr_per_loss(&self) -> f64 {
        self.llr_loss
    }

    /// The decision bounds `(lower, upper)`.
    #[must_use]
    pub const fn bounds(&self) -> (f64, f64) {
        (self.lower, self.upper)
    }

    /// The accumulated log-likelihood ratio.
    #[must_use]
    pub const fn llr(&self) -> f64 {
        self.llr
    }

    /// Applies one game outcome, accumulating the exact LLR.
    pub fn observe(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Win => self.llr += self.llr_win,
            Outcome::Loss => self.llr += self.llr_loss,
        }
    }

    /// Replays a whole result sequence from a fresh LLR. The decision is
    /// a pure function of the sequence.
    pub fn replay(&mut self, outcomes: impl IntoIterator<Item = Outcome>) {
        self.llr = 0.0;
        for outcome in outcomes {
            self.observe(outcome);
        }
    }

    /// The current decision: H1 at or above the upper bound, H0 at or
    /// below the lower bound, undecided in between.
    #[must_use]
    pub fn decision(&self) -> Decision {
        if self.llr >= self.upper {
            Decision::H1
        } else if self.llr <= self.lower {
            Decision::H0
        } else {
            Decision::Undecided
        }
    }
}

/// The Elo win-expectancy function: the win rate a player rated `elo`
/// points above the opponent expects (the standard Elo curve).
#[must_use]
pub fn elo_diff_to_win_rate(elo_diff: f64) -> f64 {
    1.0 / (1.0 + 10.0f64.powf(-elo_diff / 400.0))
}

/// The inverse conversion: the Elo difference implied by a series win
/// rate (`-400·log10(1/w − 1)`).
///
/// Returns `None` outside the open interval (0, 1); series Elo clamps
/// measured rates into that interval before converting (see
/// [`series_elo`]).
#[must_use]
pub fn win_rate_to_elo_diff(win_rate: f64) -> Option<f64> {
    // Exact 0.0/1.0 are the only non-finite-conversion points; the
    // boundary check is a domain test, not an approximation tolerance.
    #[expect(
        clippy::float_cmp,
        reason = "the exact endpoints are the conversion's domain boundary, not a tolerance check"
    )]
    if !(0.0..=1.0).contains(&win_rate) || win_rate == 0.0 || win_rate == 1.0 {
        return None;
    }
    Some(-400.0 * (1.0 / win_rate - 1.0).log10())
}

/// The two-sided 97.5% standard-normal quantile used for the Wald
/// interval (hardcoded: inverting the normal CDF for one constant is
/// not worth a dependency).
const Z_975: f64 = 1.959_964;

/// A series-level Elo-difference estimate with a Wald confidence
/// interval.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeriesElo {
    /// The MLE Elo difference implied by the measured win rate.
    pub elo_diff: f64,
    /// The Wald 95% confidence interval on the Elo difference, derived
    /// by converting the win-rate interval.
    pub ci: (f64, f64),
    /// The measured win rate the estimate came from.
    pub win_rate: f64,
    /// How many games the series covered.
    pub games: usize,
}

/// The series-level MLE Elo difference of a win/loss record, with a
/// Wald confidence interval.
///
/// Measured win rates of 0 or 1 are clamped by half a game before the
/// conversion (an all-win series has no finite MLE); the clamp applies
/// to both the estimate and the interval and is part of the documented
/// contract, not a hidden adjustment.
#[must_use]
pub fn series_elo(wins: usize, games: usize) -> Option<SeriesElo> {
    if games == 0 {
        return None;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "win counts convert to a float win rate at the reporting boundary"
    )]
    let games_f = games as f64;
    #[expect(clippy::cast_precision_loss, reason = "win counts convert to a float rate")]
    let rate = wins as f64 / games_f;
    let clamped = rate.clamp(0.5 / games_f, 1.0 - 0.5 / games_f);
    let elo_diff = win_rate_to_elo_diff(clamped)?;
    let standard_error = (clamped * (1.0 - clamped) / games_f).sqrt();
    let low = win_rate_to_elo_diff((clamped - Z_975 * standard_error).clamp(1e-9, 1.0 - 1e-9));
    let high = win_rate_to_elo_diff((clamped + Z_975 * standard_error).clamp(1e-9, 1.0 - 1e-9));
    Some(SeriesElo {
        elo_diff,
        ci: (low.unwrap_or(f64::NEG_INFINITY), high.unwrap_or(f64::INFINITY)),
        win_rate: rate,
        games,
    })
}

/// A running Elo rating on the incremental K-factor ladder.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EloRating {
    rating: f64,
}

impl EloRating {
    /// Creates a rating at the starting value (conventionally 1500).
    #[must_use]
    pub const fn new(start: f64) -> Self {
        Self { rating: start }
    }

    /// The current rating value.
    #[must_use]
    pub const fn rating(&self) -> f64 {
        self.rating
    }

    /// Applies one result against `opponent` by the K-factor rule:
    /// `new = old + k·(score − expected)`, with the score 1 for a win
    /// and 0 for a loss.
    pub fn update(&mut self, opponent: f64, outcome: Outcome, k: f64) {
        let expected = elo_diff_to_win_rate(self.rating - opponent);
        let score = match outcome {
            Outcome::Win => 1.0,
            Outcome::Loss => 0.0,
        };
        self.rating += k * (score - expected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hand-computed SPRT constants for the default pair
    /// (alpha = beta = 0.05, elo0 = 0, elo1 = 25): w1 = 1/(1+10^(-1/16))
    /// ≈ 0.53592, bounds = ln(19) ≈ 2.94444.
    #[test]
    fn default_sprt_constants_match_hand_computation() {
        let sprt = Sprt::new(&SprtConfig::default());
        assert!((sprt.llr_per_win() - 0.069_369_2).abs() < 1e-6, "win LLR {}", sprt.llr_per_win());
        assert!(
            (sprt.llr_per_loss() - (-0.074_542_4)).abs() < 1e-6,
            "loss LLR {}",
            sprt.llr_per_loss()
        );
        let (lower, upper) = sprt.bounds();
        assert!((lower - (-2.944_439)).abs() < 1e-5);
        assert!((upper - 2.944_439).abs() < 1e-5);
    }

    /// A known sequence accumulates exactly: 10 wins and 5 losses under
    /// the default pair stay undecided; 45 wins and 2 losses cross the
    /// upper bound (45·0.0693692 − 2·0.0745424 ≈ 2.9725 ≥ 2.9444).
    #[test]
    fn llr_accumulates_hand_computed_values() {
        let sequence: Vec<Outcome> = std::iter::repeat_n(Outcome::Win, 10)
            .chain(std::iter::repeat_n(Outcome::Loss, 5))
            .collect();
        let mut sprt = Sprt::new(&SprtConfig::default());
        sprt.replay(sequence.iter().copied());
        let expected = 10.0 * 0.069_369_2 - 5.0 * 0.074_542_4;
        assert!((sprt.llr() - expected).abs() < 1e-5, "llr {}", sprt.llr());
        assert_eq!(sprt.decision(), Decision::Undecided);

        let mut decided: Vec<Outcome> = std::iter::repeat_n(Outcome::Win, 45).collect();
        decided.extend(std::iter::repeat_n(Outcome::Loss, 2));
        let mut sprt = Sprt::new(&SprtConfig::default());
        sprt.replay(decided);
        assert_eq!(sprt.decision(), Decision::H1);
    }

    /// The mirror sequence decides H0 at the lower bound.
    #[test]
    fn a_losing_sequence_decides_h0() {
        let mut sprt = Sprt::new(&SprtConfig::default());
        sprt.replay(std::iter::repeat_n(Outcome::Loss, 45));
        assert_eq!(sprt.decision(), Decision::H0);
    }

    /// The decision is a pure function of the sequence: replaying in a
    /// different partition gives the same LLR and decision.
    #[test]
    fn the_decision_is_replayable() {
        let mut first = Sprt::new(&SprtConfig::default());
        for outcome in [Outcome::Win, Outcome::Win, Outcome::Loss, Outcome::Win] {
            first.observe(outcome);
        }
        let mut second = Sprt::new(&SprtConfig::default());
        second.replay([Outcome::Win, Outcome::Win, Outcome::Loss, Outcome::Win]);
        // Replayability is bit-identical determinism, not a tolerance.
        assert_eq!(first.llr().to_bits(), second.llr().to_bits());
        assert_eq!(first.decision(), second.decision());
    }

    /// Non-default bounds move the decision boundary consistently: a
    /// wider hypothesis gap needs fewer wins to decide H1.
    #[test]
    fn a_wider_hypothesis_gap_decides_faster() {
        let narrow = Sprt::new(&SprtConfig { elo1: 25.0, ..SprtConfig::default() });
        let wide = Sprt::new(&SprtConfig { elo1: 200.0, ..SprtConfig::default() });
        assert!(wide.llr_per_win() > narrow.llr_per_win());
    }

    /// Known win rates convert and round-trip through the inverse.
    #[test]
    fn elo_conversions_round_trip_known_pairs() {
        for (rate, elo) in [(0.5, 0.0), (0.75, 190.848_5), (0.64, 99.951_0)] {
            let converted = win_rate_to_elo_diff(rate).expect("rate in (0,1)");
            assert!((converted - elo).abs() < 1e-3, "{rate} → {converted}");
            assert!((elo_diff_to_win_rate(elo) - rate).abs() < 1e-6, "{elo} → round trip");
        }
        assert_eq!(win_rate_to_elo_diff(0.0), None);
        assert_eq!(win_rate_to_elo_diff(1.0), None);
    }

    /// The series estimate converts 75% over 100 games to the known Elo
    /// difference with an interval that brackets it and round-trips.
    #[test]
    fn series_elo_reports_estimate_with_interval() {
        let estimate = series_elo(75, 100).expect("nonempty series");
        assert!((estimate.elo_diff - 190.848_5).abs() < 1e-3);
        assert!(estimate.ci.0 < estimate.elo_diff && estimate.elo_diff < estimate.ci.1);
        let low_rate = elo_diff_to_win_rate(estimate.ci.0);
        assert!(low_rate < 0.75, "interval lower bound {low_rate} must sit below the rate");
    }

    /// All-win series clamp instead of returning an infinite estimate.
    #[test]
    fn perfect_series_clamps_to_a_finite_estimate() {
        let estimate = series_elo(8, 8).expect("nonempty series");
        assert!(estimate.elo_diff.is_finite());
        // 8/8 wins is exactly 1.0; compare bits to keep the check exact.
        assert_eq!(estimate.win_rate.to_bits(), 1.0_f64.to_bits());
    }

    /// An empty series has no estimate.
    #[test]
    fn an_empty_series_has_no_estimate() {
        assert_eq!(series_elo(0, 0), None);
    }

    /// The K-factor rule on known pairs: equal ratings gain k/2 for a
    /// win; a 100-point underdog gains k·(1 − 0.36).
    #[test]
    fn k_factor_update_matches_known_values() {
        let mut even = EloRating::new(1500.0);
        even.update(1500.0, Outcome::Win, 20.0);
        assert!((even.rating() - 1510.0).abs() < 1e-9);

        let mut underdog = EloRating::new(1500.0);
        underdog.update(1600.0, Outcome::Win, 20.0);
        let expected = 1.0 / (1.0 + 10.0f64.powf(100.0 / 400.0));
        assert!((underdog.rating() - (1500.0 + 20.0 * (1.0 - expected))).abs() < 1e-9);

        let mut loss = EloRating::new(1500.0);
        loss.update(1500.0, Outcome::Loss, 20.0);
        assert!((loss.rating() - 1490.0).abs() < 1e-9);
    }

    /// A ladder of alternating results against an equal opponent stays
    /// bounded near the start rating: expected score tracks the rating,
    /// so the updates self-correct instead of running away.
    #[test]
    fn a_symmetric_ladder_stays_bounded() {
        let mut ladder = EloRating::new(1500.0);
        for step in 0..200 {
            let outcome = if step % 2 == 0 { Outcome::Win } else { Outcome::Loss };
            ladder.update(1500.0, outcome, 20.0);
            assert!(
                (ladder.rating() - 1500.0).abs() <= 20.0,
                "rating {} drifted past one K-factor",
                ladder.rating()
            );
        }
    }
}
