# Spec Delta

## ADDED Requirements

### Requirement: Trained policy reference agent

The system SHALL provide the trained play policy as an owned agent named
`trained` that decides deterministically from the model's policy head, and
SHALL fail loudly when the model artifact's vocabulary or feature-schema
bindings do not match the game being played.

#### Scenario: The trained agent decides deterministically

- **WHEN** the trained agent evaluates the same position twice
- **THEN** it returns the same action index both times

#### Scenario: A mismatched artifact is rejected

- **WHEN** the model artifact's recorded vocabulary hash or feature schema
  does not match the game's definitions
- **THEN** construction fails with a diagnostic naming the mismatch
