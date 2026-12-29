# Spec Delta

## ADDED Requirements

### Requirement: Card text grammar renderer
The system SHALL render the grammar's covered subset of typed abilities — triggered abilities over the recognized trigger phrases and their composed effects — back to canonical printed text, and SHALL refuse any shape outside the subset with a typed error instead of paraphrasing.

#### Scenario: A covered ability renders to re-parsable text
- **WHEN** a committed triggered ability whose trigger and effect clauses are inside the grammar is rendered
- **THEN** the rendered text re-parses to a typed encoding semantically equal to the committed encoding after the oracle's canonical form

#### Scenario: An uncovered shape refuses
- **WHEN** an ability carries a trigger, condition, clause, or selection the grammar does not cover
- **THEN** rendering fails with a typed error naming the unsupported shape, and the ability is skipped by the round-trip gate rather than paraphrased

### Requirement: Round-trip gate over the committed corpus
The system SHALL verify, for every committed ability the renderer covers across all configured sets, that rendering and re-parsing yields the same typed encoding, with the ability's stored printed text carried through unchanged; the gate SHALL fail on any semantic divergence and SHALL require a minimum covered-ability count so a shrunken grammar cannot pass vacuously.

#### Scenario: Rendered text round-trips
- **WHEN** the harness renders a covered committed ability and re-parses the result
- **THEN** the re-parsed encoding equals the committed encoding in the oracle's canonical form

#### Scenario: The gate cannot rot to vacuous
- **WHEN** the renderer covers fewer than the required minimum of committed abilities
- **THEN** the harness fails, reporting the count

### Requirement: Catalog-wide parse oracle
The system SHALL run the parse oracle against every configured set, not only Sets 1 and 2: whenever the grammar claims a match on a committed ability, the produced encoding SHALL equal the hand encoding in the oracle's canonical form, and any divergence SHALL fail the gate naming the card and both shapes.

#### Scenario: A later-set match is pinned
- **WHEN** the grammar matches a committed Set 3 or Set 4 ability
- **THEN** the produced encoding must equal the hand encoding, and a divergence fails the oracle naming the card
