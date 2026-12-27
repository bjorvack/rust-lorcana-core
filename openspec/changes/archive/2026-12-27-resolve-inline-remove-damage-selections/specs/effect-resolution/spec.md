# Spec Delta

## ADDED Requirements

### Requirement: Inline RemoveDamage selection routing

The system SHALL route a RemoveDamage effect whose target is a Select through the same choice resolution as other selection-bearing effects, using one shared damage-removal helper for the inline and bound forms.

#### Scenario: Inline and bound forms agree
- **WHEN** the same RemoveDamage effect resolves once inline and once as a bound selection
- **THEN** choice offer, recorded event, and resulting damage state are identical

#### Scenario: Scripted choice is honored
- **WHEN** a scenario scripts the heal target
- **THEN** the named character loses up to the stated damage and no other object does
