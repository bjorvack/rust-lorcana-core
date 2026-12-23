//! The tunable strategy family: a weighted feature scorer over the
//! enumerated legal actions, its named profiles, and the SPRT-gated
//! weight search (openspec `add-search-and-deck-methodology`, capability
//! `tunable-opponents`).
//!
//! [`HeuristicAgent`] hard-codes a lexicographic priority cascade. A
//! weighted sum cannot express that cascade in general (design D4), so
//! the legacy-equivalent vector's bar is *decision-distribution
//! agreement* on a shared corpus, not exact per-decision equality — the
//! [`StrategyWeights::legacy`] vector is tuned until its chosen-action
//! kind distribution tracks the heuristic's, and the equivalence test
//! pins the measured distance.
//!
//! Mulligan and pending-choice decisions are not weight-scored: they are
//! forced or structured decisions outside strategy weighting, and every
//! profile shares the heuristic's rule there so profiles differ only
//! where the weights apply.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use lorcana_core::schema::CardDefinitionId;
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::{ObjectInstanceId, PlayerId};
use lorcana_core::state::rng::DeterministicRng;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnCommand;

use crate::action::LegalAction;
use crate::agent::{Agent, HeuristicAgent, Knowledge};
use crate::compare::{run_compare, CompareAgents, CompareConfig};
use crate::rating::Decision;
use crate::search::{SeatAgent, SeriesError};

/// The weight vector of a [`TunableAgent`]: per-action-kind base values
/// and per-feature linear coefficients.
///
/// Scores are linear in the features; ties break by enumeration order.
/// `aggression` scales the *risk terms* a challenge subtracts (expected
/// self-damage plus the banished challenger's value): a LOW aggression
/// ignores own losses (all-in), a HIGH aggression avoids trades — the
/// direction follows design D4's `minus aggression × (risk terms)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategyWeights {
    /// Base value of playing a card.
    pub play: f64,
    /// Value per printed cost of the played card.
    pub play_cost: f64,
    /// Base value of questing.
    pub quest: f64,
    /// Value per lore of the questing character.
    pub quest_lore: f64,
    /// Base value of declaring a challenge.
    pub challenge: f64,
    /// Value per point of expected damage dealt to the defender.
    pub challenge_damage: f64,
    /// Value of moving a card into the inkwell (ramping).
    pub ink: f64,
    /// Value per printed cost of the inked card (bigger ramps first).
    pub ink_cost: f64,
    /// Multiplier on a challenge's risk terms (self-damage and banish
    /// loss); see the type-level note for the direction.
    pub aggression: f64,
    /// Base value of ending the turn; the do-nothing baseline.
    pub end_turn: f64,
    /// Base value of activating an ability.
    pub ability: f64,
}

/// How many weights a [`StrategyWeights`] carries; the array form's
/// dimension and the search's dimensionality.
pub const WEIGHT_DIMENSIONS: usize = 11;

impl StrategyWeights {
    /// The documented legacy-heuristic equivalent: tuned until its
    /// chosen-action kind distribution tracks [`HeuristicAgent`]'s on a
    /// shared corpus (the equivalence test pins the distance). Plays the
    /// most expensive character first, then quests, then inks — the
    /// cascade's order as a weighted trade-off.
    #[must_use]
    pub fn legacy() -> Self {
        Self {
            play: 1.0,
            play_cost: 0.15,
            quest: 0.2,
            quest_lore: 0.5,
            challenge: 0.05,
            challenge_damage: 0.1,
            ink: 0.3,
            ink_cost: 0.05,
            aggression: 0.3,
            end_turn: -1.0,
            ability: 0.0,
        }
    }

    /// The all-quest tempo profile: quest whenever any character can,
    /// develop the board only when no quest is legal, and avoid inking.
    #[must_use]
    pub fn all_quest() -> Self {
        Self { quest: 100.0, quest_lore: 10.0, play: 0.5, ink: 0.05, ..Self::legacy() }
    }

    /// The ink-rush profile: ink every inkable card immediately
    /// (ramping the biggest first), develop the board, and delay
    /// questing until nothing else is available.
    #[must_use]
    pub fn ink_rush() -> Self {
        Self {
            ink: 100.0,
            ink_cost: 10.0,
            play: 2.0,
            quest: -1.0,
            end_turn: -2.0,
            ..Self::legacy()
        }
    }

    /// The all-in aggression profile: challenge whenever legal and
    /// ignore the challenger's own losses.
    #[must_use]
    pub fn aggro() -> Self {
        Self { challenge: 50.0, challenge_damage: 5.0, aggression: 0.0, ..Self::legacy() }
    }

    /// The do-nothing vector: every action scores zero, so the first
    /// enumerated action (ending the turn) always wins.
    #[must_use]
    pub fn passive() -> Self {
        Self::from_array([0.0; WEIGHT_DIMENSIONS])
    }

    /// The weights as a flat array in the documented dimension order
    /// (field declaration order); the weight search's coordinate space.
    #[must_use]
    pub fn as_array(&self) -> [f64; WEIGHT_DIMENSIONS] {
        [
            self.play,
            self.play_cost,
            self.quest,
            self.quest_lore,
            self.challenge,
            self.challenge_damage,
            self.ink,
            self.ink_cost,
            self.aggression,
            self.end_turn,
            self.ability,
        ]
    }

    /// Builds weights from a flat array in [`Self::as_array`]'s order.
    #[must_use]
    pub fn from_array(values: [f64; WEIGHT_DIMENSIONS]) -> Self {
        Self {
            play: values[0],
            play_cost: values[1],
            quest: values[2],
            quest_lore: values[3],
            challenge: values[4],
            challenge_damage: values[5],
            ink: values[6],
            ink_cost: values[7],
            aggression: values[8],
            end_turn: values[9],
            ability: values[10],
        }
    }
}

impl Default for StrategyWeights {
    fn default() -> Self {
        Self::legacy()
    }
}

/// A named, documented weight vector: the fixture format under
/// `fixtures/strategies/` and the export shape of the weight search.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategyProfile {
    /// The profile's stable name (the fixture file stem).
    pub name: String,
    /// One-line behavioral description for humans reading the family.
    pub description: String,
    /// The weight vector.
    pub weights: StrategyWeights,
}

impl StrategyProfile {
    /// Serializes the profile as pretty JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Parses a profile from JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error message when the JSON does not deserialize.
    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| format!("invalid strategy profile: {error}"))
    }

    /// Loads every `*.json` profile in `dir`, sorted by name. A missing
    /// directory yields an empty family: profiles are optional inputs.
    ///
    /// # Errors
    ///
    /// Returns an error message when a file cannot be read or parsed.
    pub fn load_dir(dir: &std::path::Path) -> Result<Vec<Self>, String> {
        let mut profiles = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Ok(profiles);
        };
        let mut paths: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
            .collect();
        paths.sort();
        for path in paths {
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            profiles.push(Self::from_json(&text)?);
        }
        Ok(profiles)
    }
}

/// The weighted-feature strategy agent (design D4).
///
/// Each enumerated legal action scores as a weighted feature sum; the
/// highest score wins and ties break by enumeration order. Mulligan and
/// pending-choice decisions reuse the heuristic's fixed rule (see the
/// module note).
#[derive(Debug)]
pub struct TunableAgent {
    name: String,
    weights: StrategyWeights,
}

/// Converts a card's printed cost or lore into a score factor. Card
/// costs and lore are small integers, so the conversion is exact.
#[expect(
    clippy::cast_precision_loss,
    reason = "card costs and lore are small integers; f64 represents them exactly"
)]
fn score_factor(value: i64) -> f64 {
    value as f64
}

impl TunableAgent {
    /// Creates a tunable agent from a weight vector, named after the
    /// profile when there is one.
    #[must_use]
    pub fn new(weights: StrategyWeights) -> Self {
        Self { name: "tunable".to_owned(), weights }
    }

    /// Creates a tunable agent with an explicit name (recorded in
    /// telemetry and reports).
    #[must_use]
    pub fn named(name: impl Into<String>, weights: StrategyWeights) -> Self {
        Self { name: name.into(), weights }
    }

    /// The agent's weight vector.
    #[must_use]
    pub const fn weights(&self) -> &StrategyWeights {
        &self.weights
    }

    /// The pending-choice rule: decline optionals, otherwise answer
    /// with the first enumerated choice (shared helper).
    fn choice_index(legal: &[LegalAction]) -> usize {
        crate::agent::decline_or_first_choice(legal)
    }

    /// Scores one command action. Choice and mulligan actions never
    /// reach this function.
    fn score_command(&self, view: &GameView, knowledge: &Knowledge, command: &TurnCommand) -> f64 {
        let weights = &self.weights;
        match command {
            TurnCommand::EndTurn { .. } => weights.end_turn,
            TurnCommand::Ink { card } => {
                weights.ink + weights.ink_cost * score_factor(knowledge.cost_of(view, *card))
            }
            TurnCommand::PlayCard { card, .. } => {
                weights.play + weights.play_cost * score_factor(knowledge.cost_of(view, *card))
            }
            TurnCommand::Quest { object } => {
                weights.quest + weights.quest_lore * score_factor(knowledge.lore_of(view, *object))
            }
            TurnCommand::Challenge { challenger, defender } => {
                self.score_challenge(view, knowledge, *challenger, *defender)
            }
            // ActivateAbility and MoveCharacterToLocation are the two
            // remaining commands; the enumeration produces neither yet
            // (location moves are not AI-enumerated), so both score as a
            // plain ability for exhaustiveness.
            TurnCommand::ActivateAbility { .. } | TurnCommand::MoveCharacterToLocation { .. } => {
                weights.ability
            }
            // Mulligan is a setup-stage command handled before scoring.
            TurnCommand::Mulligan { .. } => f64::NEG_INFINITY,
        }
    }

    /// A challenge's expected damage trade: value dealt to the defender
    /// minus `aggression` times the risk terms (expected self-damage,
    /// plus the banished challenger's lore-plus-cost value when the
    /// trade would banish it).
    fn score_challenge(
        &self,
        view: &GameView,
        knowledge: &Knowledge,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
    ) -> f64 {
        let weights = &self.weights;
        let Some(challenger_view) = view.objects.get(&challenger) else {
            return weights.challenge;
        };
        let Some(defender_view) = view.objects.get(&defender) else {
            return weights.challenge;
        };
        let challenger_willpower = challenger_view
            .effective_willpower
            .saturating_sub(i32::try_from(challenger_view.damage).unwrap_or(i32::MAX))
            .max(0);
        let defender_willpower = defender_view
            .effective_willpower
            .saturating_sub(i32::try_from(defender_view.damage).unwrap_or(i32::MAX))
            .max(0);
        let dealt = challenger_view.effective_strength.min(defender_willpower).max(0);
        let self_damage = defender_view.effective_strength.max(0);
        let banished = self_damage >= challenger_willpower && self_damage > 0;
        let banish_loss = if banished {
            score_factor(knowledge.lore_of(view, challenger))
                + score_factor(knowledge.cost_of_object(view, challenger))
        } else {
            0.0
        };
        let risk = f64::from(self_damage) + banish_loss;
        weights.challenge + weights.challenge_damage * f64::from(dealt) - weights.aggression * risk
    }
}

impl Agent for TunableAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn decide(
        &mut self,
        view: &GameView,
        _own_deck: &[CardDefinitionId],
        knowledge: &Knowledge,
        legal: &[LegalAction],
    ) -> usize {
        if matches!(legal.first(), Some(LegalAction::Mulligan { .. })) {
            return HeuristicAgent::mulligan_choice(view, knowledge, legal);
        }
        if legal.iter().any(|action| matches!(action, LegalAction::Choice(_))) {
            return Self::choice_index(legal);
        }

        let mut best: Option<(usize, f64)> = None;
        for (index, action) in legal.iter().enumerate() {
            let score = match action {
                LegalAction::Command(command) => self.score_command(view, knowledge, command),
                // Choice and mulligan actions were handled above; a
                // straggler here scores as nothing.
                LegalAction::Mulligan { .. } | LegalAction::Choice(_) => f64::NEG_INFINITY,
            };
            match best {
                // Strictly greater keeps the earliest enumerated action
                // on ties (the documented tie-break).
                Some((_, top)) if score <= top => {}
                _ => best = Some((index, score)),
            }
        }
        best.map_or(0, |(index, _)| index)
    }
}

/// The fixed corpus context a weight search runs over.
pub struct SearchCorpus<'a> {
    /// The two seats.
    pub players: &'a [Player],
    /// The card definitions the games load.
    pub definitions: Vec<lorcana_core::schema::CardDefinition>,
    /// Both decklists (the mirror match's deck).
    pub decks: &'a BTreeMap<PlayerId, Vec<CardDefinitionId>>,
}

/// The weight-search configuration (design D4): coordinate passes over
/// the value ladder, then random vectors, each gated by an SPRT
/// comparison against the current baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct WeightSearchConfig {
    /// The seed driving the random candidates. The search is
    /// deterministic per seed and corpus.
    pub seed: u64,
    /// The candidate values the coordinate pass sweeps (one dimension
    /// at a time, in field order) and the random pass draws from. An
    /// empty ladder disables both passes.
    pub value_ladder: Vec<f64>,
    /// How many coordinate sweeps to run over the dimensions; 0
    /// disables the coordinate pass (the random pass still draws from
    /// the ladder).
    pub coordinate_passes: usize,
    /// How many random candidate vectors to try after the coordinate
    /// pass; each dimension draws a ladder value.
    pub random_candidates: usize,
    /// Weights clamp into this inclusive range everywhere.
    pub bounds: (f64, f64),
    /// The comparison configuration gating every promotion (seeds,
    /// SPRT pair, and budget). For deterministic promotions keep the
    /// corpus large enough for the SPRT to decide.
    pub compare: CompareConfig,
}

impl Default for WeightSearchConfig {
    fn default() -> Self {
        Self {
            seed: 0,
            value_ladder: vec![0.0, 0.25, 0.5, 1.0, 2.0, 4.0],
            coordinate_passes: 1,
            random_candidates: 8,
            bounds: (0.0, 16.0),
            compare: CompareConfig::default(),
        }
    }
}

/// One evaluated candidate's record.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CandidateRecord {
    /// The candidate's weights in [`StrategyWeights::as_array`] order.
    pub weights: [f64; WEIGHT_DIMENSIONS],
    /// The candidate's measured win rate over the gating corpus.
    pub win_rate: f64,
    /// The gating comparison's decision (H1 = promoted).
    pub decision: Decision,
}

/// The weight-search outcome.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WeightSearchReport {
    /// The baseline the search started from.
    pub initial: StrategyWeights,
    /// The weights the search ended with (the last promotion, or the
    /// initial vector when nothing promoted).
    pub final_weights: StrategyWeights,
    /// The initial baseline's measured win rate against the corpus
    /// opponent.
    pub initial_win_rate: f64,
    /// The final vector's measured win rate against the corpus opponent.
    pub final_win_rate: f64,
    /// Every gated candidate in evaluation order.
    pub visited: Vec<CandidateRecord>,
}

impl WeightSearchReport {
    /// The report as JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// Runs the weight search: coordinate passes over the value ladder,
/// then random candidates, each gated by an SPRT comparison against the
/// current baseline vector. A candidate is promoted only on an H1
/// decision at the configured error rates — measured win rate alone
/// never promotes (design D4).
///
/// # Errors
///
/// Returns [`SeriesError`] when a gating comparison's games fail.
pub fn weight_search(
    baseline: StrategyWeights,
    opponent: &dyn Fn(u64, usize) -> SeatAgent,
    corpus: &SearchCorpus<'_>,
    config: &WeightSearchConfig,
) -> Result<WeightSearchReport, SeriesError> {
    let clamp = |value: f64| value.clamp(config.bounds.0, config.bounds.1);
    let mut current = baseline.clone();
    let mut visited: Vec<CandidateRecord> = Vec::new();
    let initial_win_rate = measure_against_opponent(&current, opponent, corpus, &config.compare)?;

    // Coordinate sweeps: one dimension at a time, in field order, over
    // the value ladder.
    for _ in 0..config.coordinate_passes {
        for dimension in 0..WEIGHT_DIMENSIONS {
            for &value in &config.value_ladder {
                let mut values = current.as_array();
                let candidate_value = clamp(value);
                if (values[dimension] - candidate_value).abs() < f64::EPSILON {
                    continue;
                }
                values[dimension] = candidate_value;
                let candidate = StrategyWeights::from_array(values);
                let record = gate_candidate(&candidate, &current, corpus, &config.compare)?;
                let promoted = record.decision == Decision::H1;
                visited.push(record);
                if promoted {
                    current = candidate;
                }
            }
        }
    }

    // Random candidates: every dimension draws a ladder value.
    let mut rng = DeterministicRng::new(config.seed);
    for _ in 0..config.random_candidates {
        let values: [f64; WEIGHT_DIMENSIONS] = std::array::from_fn(|_| {
            let draw = rng.next_usize(config.value_ladder.len()).unwrap_or(0);
            clamp(config.value_ladder[draw])
        });
        let candidate = StrategyWeights::from_array(values);
        let record = gate_candidate(&candidate, &current, corpus, &config.compare)?;
        let promoted = record.decision == Decision::H1;
        visited.push(record);
        if promoted {
            current = candidate;
        }
    }

    let final_win_rate = measure_against_opponent(&current, opponent, corpus, &config.compare)?;
    Ok(WeightSearchReport {
        initial: baseline,
        final_weights: current,
        initial_win_rate,
        final_win_rate,
        visited,
    })
}

/// Plays the baseline agent against the corpus opponent and returns its
/// win rate.
fn measure_against_opponent(
    weights: &StrategyWeights,
    opponent: &dyn Fn(u64, usize) -> SeatAgent,
    corpus: &SearchCorpus<'_>,
    compare: &CompareConfig,
) -> Result<f64, SeriesError> {
    let vector = weights.clone();
    let make_a = move |_seed: u64, _seat: usize| {
        SeatAgent::View(Box::new(TunableAgent::named("tunable-candidate", vector.clone())))
    };
    let agents = CompareAgents { a: &make_a, b: opponent };
    let report =
        run_compare(corpus.players, corpus.definitions.clone(), corpus.decks, &agents, compare)?;
    Ok(report.win_rate_a())
}

/// Gates one candidate against the current baseline: candidate as A,
/// baseline as B; promotion requires an SPRT H1 decision.
fn gate_candidate(
    candidate: &StrategyWeights,
    baseline: &StrategyWeights,
    corpus: &SearchCorpus<'_>,
    compare: &CompareConfig,
) -> Result<CandidateRecord, SeriesError> {
    let candidate_weights = candidate.clone();
    let baseline_weights = baseline.clone();
    let make_a = move |_seed: u64, _seat: usize| {
        SeatAgent::View(Box::new(TunableAgent::named("candidate", candidate_weights.clone())))
    };
    let make_b = move |_seed: u64, _seat: usize| {
        SeatAgent::View(Box::new(TunableAgent::named("baseline", baseline_weights.clone())))
    };
    let agents = CompareAgents { a: &make_a, b: &make_b };
    let report =
        run_compare(corpus.players, corpus.definitions.clone(), corpus.decks, &agents, compare)?;
    Ok(CandidateRecord {
        weights: candidate.as_array(),
        win_rate: report.win_rate_a(),
        decision: report.decision,
    })
}
