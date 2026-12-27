# Spec Delta

## ADDED Requirements

### Requirement: Permission-aware targeting and damage paths

The system SHALL apply Choose permissions during card selection, and RemoveDamage/ChallengeDamage permissions before damage removal and challenge-damage computation respectively.

#### Scenario: Blocked target is never offered
- **WHEN** a permission blocks every candidate of a selection
- **THEN** the selection fails loudly instead of offering an empty or blocked set
