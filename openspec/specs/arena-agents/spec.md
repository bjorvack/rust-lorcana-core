# arena-agents Specification

## Purpose

The agent interface and its reference points: a type-enforced decision contract, deterministic random and heuristic agents, a gated heuristic floor over random, and a stable benchmark report.

## Requirements

### Requirement: Agent interface contract
The system SHALL define an agent interface that decides from a redacted view, the agent's own decklist, and the legal-action enumeration, and the arena SHALL fail loudly when an agent returns an action outside that enumeration.

#### Scenario: An out-of-range choice is rejected
- **WHEN** an agent returns an index outside the provided enumeration
- **THEN** the arena aborts the episode with a diagnostic naming the agent, the seed, and the decision point

#### Scenario: Unknown agent names fail loudly
- **WHEN** the arena is asked for an agent identifier that is not registered
- **THEN** construction fails with a diagnostic listing the registered agents

### Requirement: Deterministic reference agents
The system SHALL provide seeded random and scripted heuristic reference agents whose play is fully determined by their seed and the game inputs.

#### Scenario: The same seed produces the same play
- **WHEN** a reference agent runs the same seeded corpus twice
- **THEN** both runs produce identical transcripts

### Requirement: Heuristic floor over random
The scripted heuristic agent SHALL exceed the random agent by at least the configured win-rate margin over the fixed seeded corpus.

#### Scenario: The floor holds
- **WHEN** a fixed 200-game seeded batch pits the heuristic against the random agent
- **THEN** the heuristic's win rate is at least the configured threshold, and the batch's seeds and result table are recorded

### Requirement: Benchmark report
The harness SHALL measure games/sec, enumerations/sec, and per-decision latency percentiles for a given agent pair over the fixed seed corpus and SHALL emit them in a stable report schema.

#### Scenario: A report is produced
- **WHEN** the benchmark harness runs an agent pair over the corpus
- **THEN** it emits a report file containing the measured rates, latency percentiles, host profile, and the seed corpus identifier

### Requirement: Trained policy reference agent

The system SHALL provide the trained play policy as an owned agent named
`trained` that decides deterministically from the model's policy head, and
SHALL fail loudly when the model artifact's vocabulary or feature-schema
bindings do not match the game being played.

#### Scenario: The trained agent decides deterministically

- **WHEN** the trained agent evaluates the same position twice
- **THEN** it returns the same action index both times

#### Scenario: A mismatched artifact is rejected

- **WHEN** the model artifact's recorded vocabulary hash or feature schema
  does not match the game's definitions
- **THEN** construction fails with a diagnostic naming the mismatch
