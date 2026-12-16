# Spec Delta

## ADDED Requirements

### Requirement: Imported texts carry normalized notation
The system SHALL normalize the research sources' stat-symbol glyphs in imported card texts to the engine's braced notation conventions, both in written card files and in report echoes, and SHALL compare text drift normalized-to-normalized so a re-import reports real wording changes only.

#### Scenario: Import writes normalized text
- **WHEN** a snapshot card's ability or effect text carries stat glyphs (strength, ink, exert, lore symbols)
- **THEN** the written placeholder and action texts carry the braced notation instead, and a re-import against the same snapshot reports no text drift

### Requirement: Shift target requirement is derived from display text
The system SHALL derive a Shift keyword's target requirement from the snapshot's display text — same-name, classification-restricted, or unrestricted — and SHALL NOT depend on the structured source's reminder text to classify it.

#### Scenario: Same-name reminder maps to a same-name requirement
- **WHEN** a Shift card's display text says the card is played on top of one of the player's characters named X
- **THEN** the import maps a same-name target requirement carrying the Shift cost

#### Scenario: Classification restriction maps to a classification requirement
- **WHEN** a Shift card's display text restricts the target to characters of a classification
- **THEN** the import maps a classification target requirement for that classification

#### Scenario: Empty structured reminder does not fail the import
- **WHEN** the structured source carries no reminder text for a Shift instance whose display text states the target restriction
- **THEN** the import succeeds with the requirement derived from the display text

#### Scenario: Unrecognizable display text fails loudly
- **WHEN** a Shift instance's display text states no recognizable target restriction
- **THEN** the import fails naming the card instead of guessing a requirement
