# synergy-priors Specification

## Purpose

Card co-occurrence statistics mined one-way from real tournament decks — a rotation-agnostic data bridge that shapes deck-search fitness and cross-checks the computed interaction graph against human play.

## Requirements

### Requirement: Deterministic tournament co-occurrence mining
The system SHALL mine pairwise card co-occurrence counts and lift from a tournament-deck cache over the registry's definitions, deterministically for a given corpus, and write the top pairs by count and by lift to a committed, content-hashed artifact keyed by definition IDs.

#### Scenario: Mining a corpus is replayable
- **WHEN** the miner runs twice over an unchanged cache
- **THEN** the pairs artifact is byte-identical

#### Scenario: Unknown cards are skipped and counted
- **WHEN** a mined deck names cards absent from the registry
- **THEN** those cards contribute no pairs and their skip count appears in the artifact's corpus stats

#### Scenario: Pairs reference real definitions
- **WHEN** the pairs artifact is validated
- **THEN** every pair key resolves to a registered definition ID

### Requirement: Optional synergy shaping with absent-file neutrality
The deck search SHALL accept the pairs artifact as an optional fitness-shaping term, and an absent or hash-mismatched artifact SHALL leave fitness unshaped without error.

#### Scenario: A present artifact shapes fitness
- **WHEN** the pairs artifact exists and the search runs
- **THEN** decks containing high-lift pairs receive the configured fitness bonus

#### Scenario: An absent artifact changes nothing
- **WHEN** the pairs file is absent
- **THEN** the search runs with unshaped fitness and no diagnostic noise

### Requirement: Interaction-graph cross-check report
The system SHALL report, informationally, which mined high-lift pairs the computed interaction graph already predicts, so the graph's coverage against real human decks is measurable.

#### Scenario: The overlap summary is produced
- **WHEN** mining completes with the interaction graph available
- **THEN** the report lists the top pairs marked predicted or unpredicted with counts
