# deck-legality Specification

## Purpose

Deck construction is one engine-owned policy: format-parameterized rules with hashed legality snapshots, typed diagnostics, and card-defined rule modifiers applied per CR 1.10.1.3. Every consumer — deck search, eval anchors, the wasm client — defers to it; none re-implements legality.

## Requirements

### Requirement: Format-parameterized deck legality
The system SHALL validate a deck against a named legality snapshot that assigns every definition a status of `legal`, `not_legal`, or `banned`; a deck containing any card not `legal` in the selected format SHALL be rejected.

#### Scenario: A Set-1 deck is legal in infinity
- **WHEN** a valid 60-card Set-1 deck is validated under the `infinity` snapshot
- **THEN** validation passes

#### Scenario: The same deck is illegal in core
- **WHEN** the same deck is validated under the `core` snapshot, under which Set-1 cards are `not_legal`
- **THEN** validation fails with the `not-legal-in-format` diagnostic naming the offending definitions

#### Scenario: A banned card is distinct from a rotated card
- **WHEN** a deck contains a card whose snapshot status is `banned`
- **THEN** validation fails with the `banned-in-format` diagnostic, not the rotation diagnostic

### Requirement: Copy limit per full printed name
The system SHALL reject a deck containing more than the configured maximum number of copies counted by full printed name plus version across all definitions sharing that full name.

#### Scenario: Five copies of one card are rejected
- **WHEN** a deck lists 5 copies of a single definition and the configured limit is 4
- **THEN** validation fails with the `copy-limit` diagnostic

#### Scenario: Errata siblings share the limit
- **WHEN** a deck lists 2 copies of a definition and 3 copies of its revision-suffixed errata sibling, which share one full name, and the limit is 4
- **THEN** validation fails with the `copy-limit` diagnostic

### Requirement: Ink constraint
The system SHALL require every card's inks to be members of the deck's selected ink set, and the selected ink set to contain at most the configured maximum distinct inks.

#### Scenario: A foreign-ink card is rejected
- **WHEN** a deck with selected inks Amber and Ruby contains an Amethyst card
- **THEN** validation fails with the `ink-color` diagnostic naming the card

#### Scenario: Too many selected inks are rejected
- **WHEN** a deck selects three distinct inks and the configured maximum is two
- **THEN** validation fails with the `ink-color` diagnostic

### Requirement: Deck size
The system SHALL reject a deck whose card count is below the configured minimum and above the configured maximum when one is configured.

#### Scenario: A deck below the minimum is rejected
- **WHEN** a 59-card deck is validated with a minimum of 60
- **THEN** validation fails with the `deck-size` diagnostic

### Requirement: Card-defined copy-limit overrides
The system SHALL honor a definition's copy-limit override when at least one copy of that definition is present in the deck, raising or removing the copy limit for the override's full-name target only.

#### Scenario: An override permits more copies
- **WHEN** a deck contains an item whose definition carries `CopyLimitOverride` for itself with no bound, and the deck lists 12 copies of that item
- **THEN** validation passes for that card notwithstanding the standard copy limit

#### Scenario: The override requires presence
- **WHEN** the same deck is validated with the override-bearing card removed
- **THEN** the remaining copies are rejected by the standard `copy-limit` diagnostic

### Requirement: Classification-filtered ink exemptions
The system SHALL honor a definition's ink exemption when that definition is present in the deck, permitting cards matching the exemption's classification filter to ignore the ink-color check.

#### Scenario: Exempt classifications enter foreign inks
- **WHEN** a deck contains a character whose definition grants an ink exemption filtered to a classification, and the deck lists cards of that classification in inks outside the selected set
- **THEN** those cards pass validation while non-matching foreign-ink cards still fail

#### Scenario: Exemption chains are bounded
- **WHEN** applying present-card modifications stabilizes within the iteration bound
- **THEN** validation reports the final result; when modifications keep enabling new modifications beyond the bound, validation fails with the `rule-modifier-cycle` diagnostic

### Requirement: Snapshot integrity
The system SHALL verify a legality snapshot's content hash before use and SHALL fail loudly on mismatch.

#### Scenario: A tampered snapshot is rejected
- **WHEN** a snapshot file's content does not match its recorded hash
- **THEN** the load fails with an integrity error naming the snapshot; no validation result is produced

### Requirement: Per-definition copy limits
The system SHALL let a definition declare a copy limit for deck construction that overrides the default 4-copy limit, and deck legality SHALL enforce the declared limit.

#### Scenario: Declared limit is honored
- **WHEN** a deck contains 5+ copies of a definition declaring up to 99
- **THEN** the deck is legal up to the declared limit

#### Scenario: Default is unchanged
- **WHEN** a definition declares no limit
- **THEN** the 4-copy rule applies
