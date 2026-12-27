# Spec Delta

## ADDED Requirements

### Requirement: Inkability reads hand modifiers

The system SHALL evaluate hand inkability modifiers in the ink action's legality check and in ink-cost planning.

#### Scenario: Planner offers modified cards
- **WHEN** the payment planner proposes ink candidates
- **THEN** hand cards under an any-ink modifier are offered
