# tunable-opponents Specification

## Purpose

The evaluation opponents are a parameterized strategy family — weighted feature scoring over the legal-action enumeration with SPRT-gated weight search — so the policy is stressed across playstyles instead of one fixed script.

## Requirements

### Requirement: Weight-parameterized strategy agent
The system SHALL provide a strategy agent whose decisions are a deterministic weighted feature scoring of the enumerated legal actions under a `StrategyWeights` value, such that identical weights and identical decision sequences produce identical play, and distinct extreme weight vectors produce distinct, legal play.

#### Scenario: Extreme profiles play differently
- **WHEN** an all-quest profile and an ink-rush profile each pilot the same deck against the same seed stream
- **THEN** both play legally and their decision distributions differ measurably

#### Scenario: The fixed heuristic is a named vector
- **WHEN** the weight vector documented as the legacy-heuristic equivalent is used
- **THEN** the agent's decisions match the existing `HeuristicAgent` on a shared corpus

### Requirement: SPRT-gated weight search
The system SHALL provide a weight search over `StrategyWeights` on a fixed corpus whose promoted vectors are significant under the SPRT comparison against the baseline vector, not merely ahead on measured win rate.

#### Scenario: A promoted vector is significant
- **WHEN** the weight search promotes a candidate vector over the baseline
- **THEN** the promotion is backed by an SPRT H1 decision at the configured error rates

#### Scenario: Search is deterministic per seed
- **WHEN** the weight search runs twice with the same seed and corpus
- **THEN** the same vectors are visited in the same order with the same results
