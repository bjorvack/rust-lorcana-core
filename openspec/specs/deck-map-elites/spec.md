# deck-map-elites Specification

## Purpose

Quality-diversity deck search: a behavioral-descriptor archive (pace, control density, curve) whose elites are legality-validated decks evolved by fixed-budget game fitness — producing a portfolio of strong, diverse AI-built decks rather than one peak.

## Requirements

### Requirement: Legality-preserving mutation taxonomy
The system SHALL provide deck mutations — add, remove, same-band swap, curve shift, ink swap — every emitted deck of which passes `FormatRules` validation against the configured snapshot, using bounded propose-validate-retry.

#### Scenario: Every mutation emits a legal deck
- **WHEN** a corpus of mutations is applied across legal seed decks
- **THEN** every emitted deck passes legality validation

#### Scenario: Repair exhaustion is loud
- **WHEN** the bounded retry cannot legalize a mutation
- **THEN** the mutation is reported as skipped; no illegal deck is emitted

### Requirement: MAP-Elites archive over behavior descriptors
The system SHALL maintain an archive keyed by the behavioral descriptors (pace/aggression proxy, control density, curve position — design D6; ink pair and archetype names recorded as metadata, never as keys) in which each occupied cell holds its highest-fitness genome, distinct cells coexist, and fitness is the win rate of a fixed-budget game set against the configured fitness-opponent suite.

#### Scenario: Cells keep their best and coexist
- **WHEN** a genome scores lower than a cell's elite but lands in a different cell
- **THEN** it occupies its own cell while the other cell's elite is unchanged

#### Scenario: Search is deterministic per seed
- **WHEN** the search runs twice with the same seed, corpus, and budget
- **THEN** the archive contents and elite fitness values are identical

### Requirement: Exported elites are playable
The system SHALL export every archive elite as an arena-playable decklist that passes `TurnMachine::setup`, alongside the archive JSON with descriptors, fitness, and seeds.

#### Scenario: An exported elite plays
- **WHEN** an exported elite decklist is loaded into an arena episode
- **THEN** setup accepts it and the episode runs to a `GameResult`

#### Scenario: The archive round-trips
- **WHEN** an archive is exported and re-read
- **THEN** descriptors, fitness values, and genomes are identical

### Requirement: Descriptor bands cover the reachable range
The archive's descriptor bands SHALL span the range legal decks of the configured catalog can reach, so that no band is structurally unreachable, and the archive export SHALL report spread as occupied cells against reachable cells.

#### Scenario: Every band is reachable
- **WHEN** the reachability probe samples legal decks from the configured catalog
- **THEN** every pace, control and curve band is occupied by at least one sampled deck

#### Scenario: Spread is reported against reachable cells
- **WHEN** an archive is exported
- **THEN** its spread records occupied cells and reachable cells, and occupied never exceeds reachable

#### Scenario: Old-grid archives are rejected
- **WHEN** `--init-archive` is given an archive written under a different band schema
- **THEN** the search fails loudly instead of reinterpreting its keys
