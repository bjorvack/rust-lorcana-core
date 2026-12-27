# Spec Delta

## ADDED Requirements

### Requirement: On-play and on-quest template coverage

The system SHALL provide exact-match draft templates for the on-play(self) and on-quest trigger prefixes composed with the clause families they occur with, and SHALL leave anything outside the template vocabulary Unencoded.

#### Scenario: Template hit encodes
- **WHEN** a pending ability matches a trigger prefix plus clause list exactly
- **THEN** the applier writes the typed encoding and marks the card Encoded

#### Scenario: Near-miss stays unencoded
- **WHEN** an ability differs by a qualifier, mode, or binding no template synthesizes
- **THEN** the card remains Unencoded and is reported as a miss

#### Scenario: Sets 1/2 remain the oracle
- **WHEN** the template vocabulary re-derives Sets 1 and 2
- **THEN** the derived encodings equal the committed hand encodings
