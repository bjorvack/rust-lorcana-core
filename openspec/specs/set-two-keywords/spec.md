# set-two-keywords Specification

## Purpose

Defines the keyword behavior Set 2 (Rise of the Floodborn) adds to the engine: Resist's incoming-damage reduction and Shift's classification and unrestricted target requirements, and requires behavior-test coverage for every Set 2 keyword.

## Requirements

### Requirement: Resist reduces dealt damage
The system SHALL reduce damage that would be dealt to a character by the total value of that character's effective Resist instances, applying the reduction before damage counters are placed, and the dealt amount SHALL never go below zero.

#### Scenario: Challenge damage is reduced
- **WHEN** a character with Resist +2 is dealt 3 damage in a challenge
- **THEN** 1 damage is placed on the character and banishment checks see 1 damage

#### Scenario: Reduction to zero means no damage
- **WHEN** a character with Resist +2 would be dealt 1 damage
- **THEN** the character takes no damage

#### Scenario: Effect-dealt damage is reduced
- **WHEN** an effect deals 2 damage to a character with Resist +1
- **THEN** 1 damage is placed on the character

#### Scenario: Each damage application is reduced separately
- **WHEN** a character with Resist +1 would be dealt 2 damage and then 2 damage again before any check
- **THEN** each application places 1 damage, for 2 total

### Requirement: Resist does not affect damage put or moved
The system SHALL apply Resist only to damage dealt to the character, and SHALL NOT reduce damage put on the character by an effect or damage moved onto the character by an effect.

#### Scenario: Put damage bypasses Resist
- **WHEN** an effect puts 2 damage on a character with Resist +1
- **THEN** 2 damage is placed on the character

#### Scenario: Moved damage bypasses Resist
- **WHEN** an effect moves 2 damage from another character onto a character with Resist +1
- **THEN** 2 damage is placed on that character

### Requirement: Resist instances stack
The system SHALL apply every effective Resist instance on a character, so overlapping instances add their reductions.

#### Scenario: Intrinsic and granted instances stack
- **WHEN** a character with Resist +2 is granted Resist +1
- **THEN** damage dealt to that character is reduced by 3

### Requirement: Resist can be granted and expires
The system SHALL support effects that grant Resist to a chosen character for a declared duration, and the grant SHALL stop reducing damage when its duration ends or its source stops being active, as with other granted keywords.

#### Scenario: Granted Resist applies to the target, not the source
- **WHEN** an effect grants Resist +1 to a chosen character until the start of the controller's next turn
- **THEN** damage dealt to the chosen character is reduced by 1 during the duration

#### Scenario: Granted Resist expires with its duration
- **WHEN** the start-of-turn step that ends the grant's duration completes
- **THEN** damage dealt to the formerly granted character is no longer reduced

### Requirement: Resist validates as a character keyword
The system SHALL accept a Resist instance only on a character with a positive value, SHALL accept effects granting Resist only to characters, and SHALL reject any other shape with a diagnostic instead of silently dropping it.

#### Scenario: Non-character keyword is rejected
- **WHEN** an item or action card declares an intrinsic Resist keyword
- **THEN** validation fails with a diagnostic naming the file and the character-only rule

#### Scenario: Non-positive value is rejected
- **WHEN** a Resist instance declares a zero or negative value
- **THEN** validation fails with a diagnostic naming the file and the value

#### Scenario: Grant to a non-character target is rejected
- **WHEN** an effect grants Resist to a target that can be an item
- **THEN** validation fails with a diagnostic naming the file

### Requirement: Shift target requirements beyond same-name
The system SHALL allow a Shift play option to declare a classification-restricted or unrestricted target requirement, and SHALL accept a shift target exactly when it satisfies the declared requirement.

#### Scenario: Classification-restricted shift
- **WHEN** a card with a classification-restricted Shift targets one of its controller's characters of that classification
- **THEN** the shift is legal, and a target without the classification is rejected

#### Scenario: Unrestricted shift
- **WHEN** a card with an unrestricted Shift targets any of its controller's characters in play
- **THEN** the shift is legal

### Requirement: Set 2 keyword coverage
The system SHALL cover every keyword used by Set 2 cards, including Resist and every Shift target-requirement shape, with behavior tests exercising play, challenges, damage, and target selection.

#### Scenario: Every Set 2 keyword has behavior tests
- **WHEN** the Set 2 keyword inventory is checked against the behavior test suite
- **THEN** every keyword instance shape used by a Set 2 card is exercised by at least one referenced test
