# set-one-keywords Specification

## Purpose

Implements the nine First Chapter keywords as typed, duration-aware rule modifiers that integrate with challenges, singing, Support, Shift, readying, and target selection.

## Requirements

### Requirement: Keywords are typed instances
The system SHALL represent keywords as typed instances with parameters, source, duration, and application context rather than strings parsed from printed text.

#### Scenario: Parameterized keyword validates
- **WHEN** a keyword instance requires a numeric parameter
- **THEN** an invalid or missing parameter fails validation before runtime use

#### Scenario: Unknown keyword fails
- **WHEN** a definition uses a keyword the runtime does not support
- **THEN** validation reports it as unsupported rather than treating it as display-only

### Requirement: Bodyguard
The system SHALL apply Bodyguard’s challenge-eligibility permission while the character is in play and exerted, and SHALL keep it a general challenge-legality rule rather than a card-specific check.

#### Scenario: Exerted bodyguard may be challenged first
- **WHEN** an opposing player declares a challenge while an exerted Bodyguard character is available
- **THEN** the Bodyguard may be chosen under the Bodyguard rule even though a normal ready character might otherwise be expected

#### Scenario: Bodyguard permission ends when it leaves play
- **WHEN** a Bodyguard character leaves play
- **THEN** it no longer provides Bodyguard challenge eligibility

### Requirement: Challenger
The system SHALL apply Challenger’s configured bonus to the challenged character’s strength during its challenge and SHALL end the bonus after the challenge completes.

#### Scenario: Challenger bonus applies during challenge
- **WHEN** a character with Challenger(n) is in a challenge
- **THEN** its effective strength includes the configured bonus for that challenge’s damage calculation

#### Scenario: Challenger bonus does not persist
- **WHEN** the challenge ends
- **THEN** the Challenger-derived strength bonus is no longer applied outside that challenge

### Requirement: Evasive
The system SHALL restrict challenges against an Evasive character to challenging characters that also have Evasive.

#### Scenario: Evasive blocks a non-Evasive challenger
- **WHEN** a character without Evasive is declared as a challenger against an Evasive character
- **THEN** the challenge is illegal and no damage or trigger from its declaration occurs

#### Scenario: Evasive challenger is legal
- **WHEN** a character with Evasive challenges another character with Evasive
- **THEN** the challenge proceeds through the normal challenge process

### Requirement: Reckless
The system SHALL prevent a Reckless character from questing and SHALL apply its end-turn challenge requirement when a legal challenge is available.

#### Scenario: Reckless cannot quest
- **WHEN** a player attempts to quest with a Reckless character
- **THEN** the quest is rejected

#### Scenario: Reckless challenge requirement is evaluated
- **WHEN** a Reckless character is ready and a legal challenge is available at the applicable checkpoint
- **THEN** the engine enforces the Reckless requirement through a general end-turn or action rule rather than card-specific logic

### Requirement: Rush
The system SHALL allow a character with Rush to challenge on the turn it enters play, subject to other legality requirements.

#### Scenario: Rush challenges on the turn played
- **WHEN** a character with Rush is played and a legal target is available
- **THEN** it may be declared as a challenger during that turn

#### Scenario: Rush does not override all restrictions
- **WHEN** a Rush character is exerted or otherwise unable to challenge
- **THEN** normal challenge legality requirements still apply

### Requirement: Generalized Shift in Set 1
The system SHALL implement Shift as a complete alternate play option with a cost and target requirement, and shifting onto an exerted or drying target SHALL inherit that stack state.

#### Scenario: Same-name ink Shift is legal
- **WHEN** a player plays a character with an ink Shift cost onto a legal same-name character and pays the quoted cost
- **THEN** the played character enters play on top of the target stack as one runtime stack

#### Scenario: Shift onto exerted target is exerted
- **WHEN** a character is shifted onto an exerted character
- **THEN** the resulting top card is exerted

#### Scenario: Invalid Shift target is rejected
- **WHEN** a selected target does not meet the Shift option’s name, type, or state requirements
- **THEN** the play option is illegal and no payment or stack movement occurs

### Requirement: Singer and singing
The system SHALL implement Singer(n) as a modifier to singing an action and singing as an alternate play cost that exerts an eligible character.

#### Scenario: Singer reduces effective singing cost
- **WHEN** an eligible character with Singer(n) sings a song
- **THEN** the song’s effective singing cost uses the Singer value according to the current rules

#### Scenario: Singer exerts as payment
- **WHEN** a character is selected to sing
- **THEN** it is exerted as part of the completed payment plan and remains available to later effects through payment context

#### Scenario: Ineligible singer is rejected
- **WHEN** a character cannot legally sing the selected action
- **THEN** that play option is illegal and no cost is paid

### Requirement: Support
The system SHALL resolve Support once when it resolves, calculate its amount from eligible current strength, apply it to a legal target until its duration ends, and preserve the resolved amount after later source changes.

#### Scenario: Target eligibility uses current strength
- **WHEN** Support resolves and selects a target
- **THEN** eligibility and amount use the target’s and source’s current applicable characteristics at resolution time

#### Scenario: Support amount is resolved once
- **WHEN** the source character’s strength changes after Support resolves
- **THEN** the already-applied amount does not change

#### Scenario: Support duration expires
- **WHEN** the Support-derived strength bonus reaches its defined endpoint
- **THEN** it is removed at the applicable checkpoint and any expiry triggers queue there

### Requirement: Ward
The system SHALL prevent opponents from choosing a Ward character with effects that target it, while allowing effects and challenges that do not rely on that choice permission.

#### Scenario: Opponent cannot choose a Ward target
- **WHEN** an opponent’s effect asks its controller to choose a character and the only otherwise-legal candidate has Ward
- **THEN** that character is not offered or accepted as a target

#### Scenario: Controller may choose own Ward character
- **WHEN** the Ward character’s controller chooses targets for their own effect
- **THEN** Ward does not block the controller’s choice unless another rule does

### Requirement: Keyword stacking and duration
The system SHALL prevent duplicate non-numeric keyword instances from stacking, applying the longer-duration instance, and SHALL remove granted keywords and abilities at their defined endpoints.

#### Scenario: Duplicate keyword does not stack
- **WHEN** two effects grant the same non-numeric keyword to one object
- **THEN** only one instance applies and the longer duration controls its end

#### Scenario: Granted keyword expires
- **WHEN** a granted keyword or ability reaches its duration endpoint
- **THEN** its rule-modifier effect ends at the applicable checkpoint

### Requirement: Keyword interaction coverage
The system SHALL cover every First Chapter keyword with behavior tests and interaction tests involving play, challenges, target selection, singing, Shift, and duration expiry.

#### Scenario: Each keyword has interaction evidence
- **WHEN** the Set 1 keyword implementation is reviewed
- **THEN** every keyword has at least one behavior test and relevant interaction tests with current rule or card references
