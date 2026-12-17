# arena-episodes Specification

## Purpose

Seeded, deterministic episode execution over the turn and resolution machines. Agents see only redacted views, their own decklist, and the enumerated legal actions; enumeration and engine acceptance agree by construction.

## Requirements

### Requirement: Seeded deterministic episodes
The system SHALL run an episode to a `GameResult` by driving the turn and resolution machines with per-game seeds and agent decisions, and SHALL reproduce an identical transcript and result from the same seed and the same decision log.

#### Scenario: A replayed game is identical
- **WHEN** an episode is replayed from its recorded seed and decision log
- **THEN** every state transition, event, and the final `GameResult` are identical to the original episode

#### Scenario: A stuck game fails loudly
- **WHEN** an episode exceeds the configured step budget without reaching a `GameResult`
- **THEN** the arena aborts with a diagnostic naming the seed and the step count; it never hangs silently

### Requirement: Redacted agent boundary
The system SHALL pass agents only the redacted `GameView` for their seat, their own decklist, and the enumerated legal actions; agents SHALL receive no `GameState` access.

#### Scenario: Hidden cards never reach the agent
- **WHEN** an episode is driven by a recording agent and the opponent's hand or face-down deck contains definitions
- **THEN** no recorded view from the opponent-hidden moments contains those definitions

### Requirement: Legal-action enumeration spans all decision points
The system SHALL enumerate, at every decision point, the player's legal turn commands, the pending resolution choices and optional answers, and the mulligan decision, such that every enumerated action is accepted by the engine at that point.

#### Scenario: Every enumerated action is accepted
- **WHEN** each action of an enumeration is submitted at its decision point in an otherwise identical game copy
- **THEN** the engine accepts every one of them

#### Scenario: Random games run on enumeration alone
- **WHEN** a large seeded corpus of games is driven using only enumerated actions
- **THEN** every game completes to a `GameResult`, and any engine-accepted action that was absent from its decision point's enumeration fails the property

### Requirement: Parallel batch equivalence
The system SHALL produce transcripts identical to sequential execution when episodes run in a parallel batch with the same per-game seeds.

#### Scenario: Batch and sequential agree
- **WHEN** the same seed corpus is run sequentially and in a parallel batch
- **THEN** the transcripts and results are identical per seed
