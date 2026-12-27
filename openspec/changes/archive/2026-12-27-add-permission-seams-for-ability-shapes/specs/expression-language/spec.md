# Spec Delta

## ADDED Requirements

### Requirement: Permission seams for choose, damage removal, and challenge damage

The system SHALL model opponents-cannot-choose, damage-removal refusal, and challenge-damage override as typed permission variants granted by statics, shaped by object kind, and enforced at the targeting and damage seams without card-specific branching.

#### Scenario: Choose permission filters targets
- **WHEN** a card with the Choose permission is proposed as a target
- **THEN** the choice step removes it from the offer and the choice lists legal targets only

#### Scenario: RemoveDamage permission blocks removal
- **WHEN** an effect proposes removing damage from a protected object
- **THEN** the removal path skips the object before state mutation

#### Scenario: ChallengeDamage permission overrides
- **WHEN** challenge damage is proposed against a holder of the override permission
- **THEN** the damage computation applies the override before replacement effects

#### Scenario: Character-only shaping is enforced
- **WHEN** a static grants RemoveDamage or ChallengeDamage to a non-character
- **THEN** semantic validation rejects the definition

### Requirement: CanTakeChallengeDamage characteristic

The system SHALL express the challenge-damage override as the `CanTakeChallengeDamage` characteristic mapped to `Permission::ChallengeDamage` through the standard Set + amount 0 modifier path.

#### Scenario: Characteristic grants the permission
- **WHEN** a static applies CanTakeChallengeDamage to a character
- **THEN** the character carries Permission::ChallengeDamage while the condition holds
