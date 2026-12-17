# Spec Delta

## ADDED Requirements

### Requirement: Challenge context on proposed damage facts
The system SHALL attach the challenge's participant instances to the facts of every challenge-damage proposal, and SHALL leave the context absent on effect-initiated damage proposals, so challenge-gated conditions distinguish the challenge's damage step from effect damage that merely happens during a challenge.

#### Scenario: Challenge damage proposals carry the participants
- **WHEN** the challenge process proposes each side's damage to the replacements
- **THEN** both proposals carry the challenger and defender object instances

#### Scenario: Effect damage during a challenge carries no context
- **WHEN** an effect deals damage while a challenge is in progress
- **THEN** the effect's proposal carries no challenge context, and a challenge-gated rewrite does not apply to it

### Requirement: Play paths honor the printed entry marker
The system SHALL apply a played character's printed enters-play-exerted marker as an enter-play state in both play paths — the turn machine's hand and Shift plays and the resolver's effect-initiated plays — after Shift inheritance and before the played-card event makes the entry observable, without firing an exert event and without changing drying or the ready step.

#### Scenario: A hand play enters exerted
- **WHEN** a character carrying the marker is played from the hand
- **THEN** the character enters play exerted and drying, and no exert event is recorded for the entry

#### Scenario: A shift entry exerts a ready stack
- **WHEN** a character carrying the marker is played onto a ready stack with Shift
- **THEN** the stack is exerted after the shift completes

#### Scenario: The ready step still readies the character
- **WHEN** the turn advances after a marker character entered play exerted
- **THEN** the ready step readies it like any other exerted character

#### Scenario: An effect play honors the printed marker
- **WHEN** an effect plays a character carrying the marker
- **THEN** the character enters play exerted unless the effect already exerts it

#### Scenario: A plain play without the marker is unaffected
- **WHEN** a character without the marker is played
- **THEN** it enters play ready as before
