# Spec Delta

## ADDED Requirements

### Requirement: Remaining trigger event template coverage

The system SHALL provide exact-match draft templates for triggered
abilities whose events the runtime already supports — challenges,
banishments, play and quest variants, singer, state changes, draws,
discards, departures, and damage removal — composed with the existing
clause vocabulary, and SHALL route them in the triage. Wordings outside
the template vocabulary SHALL stay Unencoded.

#### Scenario: Engine-proven event encodes
- **WHEN** a pending ability names one of these events with clauses the
  vocabulary covers
- **THEN** the applier writes the typed encoding

#### Scenario: Uncovered wording refuses
- **WHEN** an ability differs by a qualifier or binding no template
  synthesizes
- **THEN** the card remains Unencoded and is reported as a miss

#### Scenario: Triage routes the events
- **WHEN** the triage classifies a placeholder naming one of these
  events
- **THEN** it reports this family as the owner instead of the unowned
  bucket

#### Scenario: Sets 1/2 remain the oracle
- **WHEN** the template vocabulary re-derives Sets 1 and 2
- **THEN** the derived encodings equal the committed hand encodings
