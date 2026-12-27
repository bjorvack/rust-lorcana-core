# Spec Delta

## ADDED Requirements

### Requirement: Trainable vocabulary completeness gate

The system SHALL provide a machine-checked gate that fails when the generated card vocabulary does not cover every encoded set, and the vocabulary SHALL be regenerated from the configured sets rather than hand-maintained.

#### Scenario: Stale vocabulary fails
- **WHEN** a set gains encoded definitions and `vocab --check` runs
- **THEN** the check fails naming the missing or stale vocabulary

#### Scenario: Only fully encoded definitions train
- **WHEN** a definition still carries an Unencoded placeholder
- **THEN** the trained-agent test and vocabulary exclude it
