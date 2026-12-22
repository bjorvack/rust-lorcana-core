# Spec Delta

## ADDED Requirements

### Requirement: Add boost and card stacks
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Boost payment
- **WHEN** a card with Boost 2 and no boost used this turn and the controller pays 2 ink to Boost
- **THEN** the top deck card is put facedown under it and play triggers do not fire

#### Scenario: Boost once per turn
- **WHEN** a card already Boosted this turn and a second Boost is declared
- **THEN** it is rejected
