# arena-rating Specification

## Purpose

Every comparison in the program is statistically grounded: exact binomial SPRT for pass/fail questions with controlled error bounds, and an Elo scale for ordering — replayable, deterministic per result sequence, never eyeballed.

## Requirements

### Requirement: Exact sequential comparison
The system SHALL provide a sequential comparison that accumulates the exact binomial log-likelihood ratio between two Elo hypotheses over a win/loss game sequence, deciding H1, H0, or undecided per the configured alpha/beta bounds, and the decision SHALL be a pure function of the game-result sequence.

#### Scenario: A stronger agent reaches the H1 decision
- **WHEN** the sequential compare runs an agent known to be stronger against a weaker one on a fresh seed stream
- **THEN** the SPRT decides H1 within the budget and the report names the games played

#### Scenario: Equal-strength agents do not false-accept
- **WHEN** mirrored-seed agents of identical strength are compared at the configured error rates
- **THEN** the SPRT does not decide H1 within the same budget

#### Scenario: The decision is replayable
- **WHEN** the same game-result sequence is evaluated twice
- **THEN** the LLR trajectory and decision are identical

### Requirement: Elo scale with conversion and limits
The system SHALL provide win-rate ↔ Elo-difference conversion with a confidence interval at series level, and an incremental K-factor update for running ladders.

#### Scenario: Known win rates convert
- **WHEN** a series win rate of 75% is converted
- **THEN** the Elo difference and its confidence interval are reported and round-trip through the inverse conversion

#### Scenario: The ladder updates incrementally
- **WHEN** a sequence of results is applied to a running ladder
- **THEN** each result updates both agents' ratings by the K-factor rule
