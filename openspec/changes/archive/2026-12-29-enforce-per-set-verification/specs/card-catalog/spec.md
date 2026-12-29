# Spec Delta

## ADDED Requirements

### Requirement: Per-set coverage matrix membership

Every configured set SHALL have exactly one coverage entry per gameplay definition printed in that set, with no missing, stale, or duplicate definition IDs.

#### Scenario: Matrix membership diverges

- **WHEN** a configured set's coverage matrix omits a printed definition, names a definition not printed in that set, or repeats a definition ID
- **THEN** catalog validation fails and names the set and offending definition ID

#### Scenario: Every configured set is checked

- **WHEN** the ordinary catalog quality gate runs with multiple configured sets
- **THEN** membership validation covers every set rather than only the first completed set

### Requirement: Coverage evidence references resolve

Every behavior-test reference in every configured set's coverage matrix SHALL resolve to an existing Rust test or declarative scenario.

#### Scenario: Evidence reference is dangling

- **WHEN** a coverage entry names a test or scenario that does not exist
- **THEN** the quality gate fails and names the card and missing evidence reference

#### Scenario: Evidence source is renamed

- **WHEN** a referenced behavior test is renamed without updating its coverage entries
- **THEN** the quality gate rejects the stale reference instead of preserving `Verified` by inertia

### Requirement: Declared status matches fresh evidence

Every coverage entry's declared `Pending`, `Encoded`, or `Verified` status SHALL equal the status derived from its current card definition and referenced behavior evidence.

#### Scenario: Placeholder contradicts Verified

- **WHEN** a definition contains an `Unencoded` placeholder but its entry declares `Verified`
- **THEN** the quality gate derives `Pending` and rejects the mismatch

#### Scenario: Missing behavior evidence contradicts Verified

- **WHEN** a fully encoded definition has no referenced evidence that exercises it but its entry declares `Verified`
- **THEN** the quality gate derives `Encoded` and rejects the mismatch

#### Scenario: Evidence catches up to the matrix

- **WHEN** an entry declares `Encoded` although its current referenced evidence already exercises the fully encoded card
- **THEN** the quality gate reports the stale declared status so the matrix can be reconciled

### Requirement: Comments are not behavior evidence

A quoted card definition ID appearing only in a Rust comment SHALL NOT count as evidence that a behavior test exercises that card.

#### Scenario: Comment-only card mention

- **WHEN** a referenced test mentions the card ID only in a line or block comment and never in executable test code
- **THEN** the entry is evidence-derived as `Encoded`, not `Verified`

### Requirement: Completed-set regression gate

A set designated complete SHALL have an unskipped quality-gate assertion that every one of its coverage entries is evidence-derived as `Verified`; in-progress sets SHALL report gaps without failing solely for being incomplete.

#### Scenario: Completed set regresses

- **WHEN** any card in a completed set becomes `Pending` or `Encoded` under fresh evidence
- **THEN** the ordinary quality gate fails with the set and outstanding cards named

#### Scenario: In-progress set continues encoding

- **WHEN** an in-progress set still has `Pending` or `Encoded` cards
- **THEN** its matrix is still validated but the completed-set assertion does not reject it merely for being unfinished

#### Scenario: Existing completed sets are protected

- **WHEN** this change lands with Sets 1 and 2 fully verified
- **THEN** both sets have active completion regression gates before Set 3 is designated complete

### Requirement: Scenario evidence in the coverage matrix

The system SHALL accept a declarative scenario referenced as `scenario::<card-id>` as a coverage entry's behavior evidence and SHALL execute that scenario as the referenced behavior test.

#### Scenario: Scenario evidence verifies

- **WHEN** a fully encoded coverage entry cites an existing `scenario::<card-id>` whose scenario exercises that card
- **THEN** the entry derives `Verified` and the completed-set gap report omits it

#### Scenario: Only the card under test is credited

- **WHEN** a card appears only in another card's scenario setup
- **THEN** that card gains no evidence from the scenario

#### Scenario: Duplicate or empty scenarios fail

- **WHEN** two scenarios verify one card, or a scenario asserts nothing
- **THEN** evidence synthesis fails loudly before any status is generated

### Requirement: Kind-specific statistics for supported card kinds

The system SHALL enforce exactly the statistics required by each supported card kind and SHALL reject unsupported kinds rather than interpreting them as another kind or a no-op.

#### Scenario: Character statistics are required

- **WHEN** a character definition lacks strength, willpower, or lore
- **THEN** validation fails and identifies the missing characteristic

#### Scenario: Action does not take character statistics

- **WHEN** an action definition includes character strength, willpower, or lore fields
- **THEN** validation fails with a kind/statistic mismatch diagnostic

#### Scenario: Location statistics use the implemented location kind

- **WHEN** a location definition carries its required move cost, willpower, and lore
- **THEN** validation applies the location kind's rules instead of rejecting locations as a future or unsupported kind

## REMOVED Requirements

### Requirement: Kind-specific required statistics

**Reason**: This requirement still contains the pre-location scenario that rejects every location as a future kind, contradicting the implemented location support and the separate location-gameplay requirement.

**Migration**: Use `Kind-specific statistics for supported card kinds`. Existing character/action validation and the runtime location implementation need no data migration.
