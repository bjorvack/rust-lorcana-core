# Spec Delta

## ADDED Requirements

### Requirement: Static ability template coverage

The system SHALL provide exact-match draft templates for the recurring static families (other-character stat modifiers, keyword grants, strength/damage conditionals) with typed holes for classification, keyword, and amounts.

#### Scenario: Static template hit encodes
- **WHEN** a pending static matches a family exactly
- **THEN** the applier writes the typed static and marks the card Encoded

#### Scenario: Exclusion rules are preserved
- **WHEN** a template would grant to the source itself where the wording says other
- **THEN** the match is refused
