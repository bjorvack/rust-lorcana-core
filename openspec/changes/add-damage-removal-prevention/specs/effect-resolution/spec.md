# Spec Delta

## ADDED Requirements

### Requirement: Damage-removal prevention

The system SHALL refuse proposed damage removal against an object protected by an active damage-removal prevention, on every removal path, without mutating state.

#### Scenario: Protected object keeps its damage
- **WHEN** a heal or removal effect targets a protected object
- **THEN** the removal is refused and the damage counters are unchanged

#### Scenario: Refusal is observable
- **WHEN** a removal is refused by prevention
- **THEN** no damage-removed event is recorded for the refused amount

#### Scenario: Unprotected objects are unaffected
- **WHEN** the same effect targets an unprotected object
- **THEN** the removal resolves normally
