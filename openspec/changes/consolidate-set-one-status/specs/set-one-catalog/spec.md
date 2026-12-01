# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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
