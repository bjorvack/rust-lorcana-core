# arena-telemetry Specification

## Purpose

Recorded games are the training repo's data contract: versioned shards carrying provenance headers, one record per decision point, and a footer whose decision log replays to the recorded result.

## Requirements

### Requirement: Versioned shard format
The system SHALL record completed games as schema-versioned shards — a header, one record per decision point, and a footer — serialized as bincode with zstd compression.

#### Scenario: A shard round-trips
- **WHEN** a shard is written and read back
- **THEN** every header field, decision record, and footer field is byte-identical to what was written

#### Scenario: An unknown schema version fails loudly
- **WHEN** a reader encounters a shard whose schema version it does not understand
- **THEN** reading fails with an error naming the encountered version; no partial records are surfaced

### Requirement: Header integrity fields
Each game's header SHALL carry the schema version, engine version, format name, legality-snapshot hash, game seed, both decklists, and agent identifiers, including a weights-hash field reserved for future model agents.

#### Scenario: A shard identifies its game exactly
- **WHEN** a shard's header is inspected
- **THEN** the seed, both decklists, format name, legality-snapshot hash, engine version, and agent identifiers are all present

### Requirement: Complete decision records
The system SHALL emit exactly one record per decision point containing the acting player, the redacted view, an action mask aligned with that point's legal-action enumeration, and the chosen action's index.

#### Scenario: Every decision point is recorded
- **WHEN** an episode with N decision points is recorded
- **THEN** the shard contains exactly N decision records in order

#### Scenario: The mask matches the enumeration
- **WHEN** a decision record's mask is compared against the enumeration captured at that point
- **THEN** the mask's length and order equal the enumeration's, and the chosen index is within bounds

### Requirement: Replay parity
The system SHALL reproduce the original outcome by replaying a shard's decision log against the header's seed and decklists.

#### Scenario: A recorded game replays to its result
- **WHEN** a shard's header and decision log are replayed in a fresh arena
- **THEN** the resulting `GameResult` and event log equal the shard's footer
