# set-one-catalog Specification

## Purpose

Provides the complete First Chapter card catalog as validated data, with printing linkage, official-text fidelity, behavior coverage, and deterministic hardening sufficient to declare Set 1 complete.

## Requirements

### Requirement: Complete Set 1 inventory
The system SHALL contain configured definitions for all 204 First Chapter base gameplay cards, including 149 characters, 35 actions with 12 songs, and 20 items.

#### Scenario: Inventory count matches the documented set
- **WHEN** the Set 1 catalog is loaded
- **THEN** it contains the documented count of base gameplay definitions with no missing gameplay card

#### Scenario: Card kinds are represented
- **WHEN** the catalog inventory is inspected
- **THEN** it contains the documented characters, actions, songs, and items without inventing additional gameplay cards

### Requirement: Enchanted printings reuse gameplay definitions
The system SHALL represent the twelve Enchanted alternate-art printings as printings of existing gameplay definitions and SHALL not add separate gameplay mechanics for them.

#### Scenario: Alternate art is linked
- **WHEN** an Enchanted printing is added to the catalog
- **THEN** it references the corresponding gameplay definition and contributes no additional gameplay behavior

### Requirement: Official text and interpretations
The system SHALL use current official English card text as the authoring reference and SHALL record an explicit interpretation when Set 1 wording and later reprint wording differ before encoding behavior.

#### Scenario: Current text governs
- **WHEN** a card is authored or reviewed
- **THEN** its typed semantics follow current official English card text and current errata rather than an older set-note interpretation

#### Scenario: Divergent wording is documented
- **WHEN** Set 1 wording and later reprint wording differ
- **THEN** the authoritative interpretation is recorded before the card is encoded

### Requirement: Shared primitives only
The system SHALL express every Set 1 card through shared card-definition primitives and SHALL fail or propose a general primitive rather than adding runtime behavior keyed to a card ID.

#### Scenario: Existing pattern needs no Rust change
- **WHEN** a new card uses a behavior family already implemented by shared primitives
- **THEN** encoding the card requires no Rust change and no card-ID branch

#### Scenario: Unexpressible behavior blocks encoding
- **WHEN** a card cannot be expressed by existing primitives
- **THEN** the work stops until a general primitive is designed and tested rather than adding card-specific runtime logic

### Requirement: Non-vanilla behavior coverage
The system SHALL provide at least one behavior test for every non-vanilla Set 1 card, asserting final state, event trace, chosen values, duration expiry, trigger order, payment context, or player decisions as applicable.

#### Scenario: Complex card asserts trace
- **WHEN** a non-vanilla card with choices, triggers, durations, or payments is tested
- **THEN** the test asserts its expected final state and the relevant event or decision trace

#### Scenario: No untested non-vanilla card remains
- **WHEN** the Set 1 coverage matrix is reviewed
- **THEN** every non-vanilla card maps to at least one behavior test

### Requirement: Vanilla and validation coverage
The system SHALL cover vanilla cards through validation and basic playability coverage and SHALL ensure every configured card file validates without bespoke per-card tests where behavior is identical.

#### Scenario: Vanilla card is playable
- **WHEN** a representative vanilla character, action, and item are played in tests
- **THEN** legal play succeeds and illegal play is rejected

#### Scenario: Full catalog validates
- **WHEN** all Set 1 card files are loaded
- **THEN** no structural or semantic validation error remains

### Requirement: Keyword interaction coverage
The system SHALL provide interaction tests for every First Chapter keyword using official cards or representative synthetic fixtures.

#### Scenario: Every keyword is exercised
- **WHEN** keyword coverage is reviewed
- **THEN** each of the nine Set 1 keywords has interaction evidence involving its relevant play, challenge, target, duration, or payment behavior

### Requirement: Coverage matrix
The system SHALL maintain a single card-coverage matrix mapping every base gameplay card to a typed status, typed behavior families, rule or card reference, and test coverage whose references resolve to existing tests, and SHALL report any untested non-vanilla ability.

#### Scenario: Matrix identifies gaps
- **WHEN** a card has no mapped test
- **THEN** the matrix reports it as a gap rather than silently claiming Set 1 completion

#### Scenario: Matrix ties behavior to references
- **WHEN** a non-vanilla ability is reviewed
- **THEN** the matrix links its behavior family, official reference, and test location

#### Scenario: Unknown status or family is rejected
- **WHEN** a matrix entry uses a status or family outside the typed sets
- **THEN** loading the matrix fails with a diagnostic naming the entry

#### Scenario: Dangling test reference is rejected
- **WHEN** a matrix entry names a test that does not exist
- **THEN** the completeness check fails and names the card and the missing test

### Requirement: Single status source and enforced completion gate
The system SHALL derive status worklists from the coverage matrix and card data on demand rather than committing copies, and SHALL fail the quality gate while any Set 1 card is Pending or untested.

#### Scenario: Worklist is computed
- **WHEN** a triage or gap report is requested
- **THEN** it is computed from the matrix and card files and no committed report can disagree with the matrix

#### Scenario: Incomplete set fails the gate
- **WHEN** any Set 1 card is not Verified or has no tests
- **THEN** the completeness check fails the quality gate instead of being skipped

### Requirement: Status cannot contradict unencoded abilities
The system SHALL treat any card containing an unencoded-ability placeholder as Pending and SHALL reject a coverage entry that claims a higher status for it.

#### Scenario: Over-claimed status is rejected
- **WHEN** a coverage entry marks a card Verified while its definition contains an `Unencoded` placeholder
- **THEN** the completeness check fails and names the card and the unencoded ability

### Requirement: Determinism and invariant hardening
The system SHALL pass deterministic replay, rollback, public/private visibility, and game-state invariant tests across representative full Set 1 scenarios before catalog completion is claimed.

#### Scenario: Seeded scenario is replayable
- **WHEN** a representative multi-action Set 1 scenario is replayed with the same seed and choices
- **THEN** final state and event log match the original run

#### Scenario: Invariants survive full scenarios
- **WHEN** representative games exercise play, quest, challenge, triggers, durations, and bag resolution
- **THEN** zone uniqueness, object lifetime, stack, modifier-duration, and visibility invariants hold

### Requirement: Set 1 completion gate
The system SHALL treat Set 1 as complete only when every base gameplay card is configured, every non-vanilla ability has behavior coverage, every keyword has interaction coverage, the supported-rules matrix has no unexplained gaps, validation and replay tests pass, and the full quality gate passes.

#### Scenario: Incomplete catalog cannot be declared complete
- **WHEN** any required coverage, configured card, or quality gate is missing
- **THEN** Set 1 is reported incomplete with the specific gap identified

#### Scenario: Complete catalog passes all gates
- **WHEN** all Set 1 completion criteria are satisfied
- **THEN** catalog validation, behavior tests, replay tests, and `./scripts/check.sh` pass without known unexplained gaps

### Requirement: Selection ownership matches printed wording
The system SHALL encode each card selection with an owner scope consistent with the printed wording, so that "opposing" cards select only opponents' cards and "your" cards select only the controller's cards.

#### Scenario: Opposing selection excludes the controller's cards
- **WHEN** Anna – Heir to Arendelle's ability resolves with the controller and an opponent each controlling characters in play
- **THEN** only the opponent's characters are legal choices and the controller's characters are not offered

#### Scenario: Wording mismatch is reported
- **WHEN** a card's printed text contains an ownership or quantity trigger word with no matching typed field and no recorded interpretation
- **THEN** the fidelity audit fails and names the card and the unmatched word

#### Scenario: Reviewed exception is accepted
- **WHEN** a flagged card has an `interpretation` entry explaining the divergence
- **THEN** the audit passes for that card and the entry stays visible in the coverage matrix

### Requirement: Every printed ability is encoded
The system SHALL fail validation when a card's printed text names an ability that has no corresponding encoded ability, so that a missing ability can never behave as a silent no-op.

#### Scenario: Missing ability fails
- **WHEN** a card's printed text contains two named abilities and its definition encodes only one
- **THEN** the check fails and names the card and the unencoded ability

#### Scenario: Broom banishment returns the card
- **WHEN** Mickey Mouse – Wayward Sorcerer is in play and one of its controller's Broom characters is banished in a challenge
- **THEN** its controller may return that card to their hand

#### Scenario: Broom discount applies only to Broom characters
- **WHEN** Mickey Mouse – Wayward Sorcerer is in play and its controller plays a card with the Broom classification that is not a character
- **THEN** no cost reduction from ANIMATE BROOM applies
