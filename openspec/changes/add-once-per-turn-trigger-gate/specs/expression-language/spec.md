# Spec Delta

## ADDED Requirements

### Requirement: Once-per-turn trigger gating

The system SHALL let a triggered ability declare once-per-turn resolution, reusing per-turn bookkeeping so only its first qualifying occurrence each turn resolves.

#### Scenario: First occurrence resolves
- **WHEN** the trigger qualifies twice in one turn
- **THEN** only the first queues and resolves

#### Scenario: The gate resets each turn
- **WHEN** the trigger qualifies in the next turn
- **THEN** it resolves again
