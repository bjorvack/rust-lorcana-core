# Spec Delta

## ADDED Requirements

### Requirement: Permission grants relax challenge targeting
The system SHALL check a challenger's active permission grants at challenge declaration, waiving the exerted-defender requirement while a challenge-ready-characters grant is active, and SHALL count ready Bodyguards as satisfying the Bodyguard limiter under the same waiver.

#### Scenario: Challenging a ready character under the grant
- **WHEN** the active player declares a challenge against a ready opposing character and the challenger carries the grant
- **THEN** the challenge resolves through the normal challenge steps

#### Scenario: Without the grant the rejection stands
- **WHEN** no active grant covers the challenger
- **THEN** declaring a challenge against a ready character is rejected as an illegal target

### Requirement: Statically granted abilities are activatable
The system SHALL resolve activation of statically granted activated abilities from the granting card's definition when the object matches the granting static's target and condition, and reject direct activation of grant-payload abilities elsewhere.

#### Scenario: Activating the granted ability on a bearer
- **WHEN** the player activates the granted ability's identifier on a matching bearer
- **THEN** the granted cost is planned and paid and the granted effect resolves with the bearer as its source

#### Scenario: Activating a payload on a non-bearer
- **WHEN** the grant-payload ability's identifier is activated on the granting card itself, which does not match the grant's target
- **THEN** the action is rejected as an unknown ability

### Requirement: Challenge damage proposes to replacements
The system SHALL propose each side's challenge damage event to the typed replacements before placing damage, draining one rewrite per pass as ordinary machine effect work whose context carries the replacement's source, its controller, and the proposed event facts (kind, victims, pre-Resist dealt amount).

#### Scenario: Challenge damage is rewritten by a selfless-protector replacement
- **WHEN** a character whose controller owns an active "would be dealt damage → put that many counters on this character instead" replacement is challenged
- **THEN** the challenge damage is not placed on the victim, the rewrite puts that many damage counters on the replacement source, and the counterattacker still takes its damage normally

#### Scenario: Damage without a matching replacement is placed directly
- **WHEN** no replacement matches the proposed challenge-damage event
- **THEN** the damage pass places the Resist-reduced amount on the victim directly and records the challenge mark

### Requirement: Per-replacement applicability scope
The system SHALL evaluate each replacement's applicability with its own source and controller scope, so victim predicates such as "yours" resolve against the replacement's controller rather than the proposing effect's controller.

#### Scenario: Opponent-sourced damage matches a you-scoped replacement
- **WHEN** an effect controlled by player one proposes damage to a character owned by player two, and player two's replacement filters victims with "yours"
- **THEN** the replacement applies

#### Scenario: The proposing controller does not satisfy a replacement's scope
- **WHEN** a replacement's victim query resolves to a character controlled by another player than the replacement's controller
- **THEN** the replacement does not apply

### Requirement: Multiple applicable rewrites apply in a fixed order
The system SHALL apply at most one replacement per challenge-damage pass, choosing the first applicable in a fixed order (the victim's own replacement before others, then by ability/source identifier), and SHALL document that affected-player choice among rewrites (CR 6.5.3) is not implemented.

#### Scenario: Two replacements match one challenge-damage event
- **WHEN** replacements on both the victim and another card match the same proposed damage event
- **THEN** the victim's own replacement applies in this pass and the other remains pending for a later pass
