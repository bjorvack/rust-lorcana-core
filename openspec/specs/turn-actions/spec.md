# turn-actions Specification

## Purpose

Implements the core deterministic turn processes through which players set up the game, move through turn phases, and take official actions with correct cost, trigger, damage, and checkpoint ordering.

## Requirements

### Requirement: Deterministic setup and turn structure
The system SHALL support deterministic setup commands, mulligans, ordered players, and start-of-turn, main, and end-of-turn phases with official ready, set, draw, and cleanup ordering.

#### Scenario: Start of turn follows official order
- **WHEN** a new turn begins
- **THEN** readying, set processing, and drawing occur in the official start-of-turn order before main-phase commands are accepted

#### Scenario: Mulligan choice is deterministic
- **WHEN** players perform mulligan choices under a seeded game
- **THEN** resulting deck and hand state are reproducible from the seed and recorded choices

#### Scenario: End of turn applies official order
- **WHEN** a turn ends
- **THEN** end-of-turn triggers, effect expiry, expiry triggers, and the final game-state check occur in the official order before the next turn starts

### Requirement: Ink action
The system SHALL ink a card only when it is legal, the once-per-turn limit is available, and the card can move face down to the inkwell, committing the transition as one action.

#### Scenario: Non-inkable card is rejected
- **WHEN** a player attempts to ink a card that is not marked inkable
- **THEN** the command is rejected without changing state

#### Scenario: Second ink in one turn is rejected
- **WHEN** a player has already used the turn’s ink action and attempts to ink again
- **THEN** the action is rejected and no partial transition occurs

### Requirement: Play-card process
The system SHALL play a card by announcing it, choosing one complete play option, calculating the quoted cost, paying through the payment model, and then either putting the card into play or resolving an action’s effects with correct nested and bag ordering.

#### Scenario: Card is paid before effects resolve
- **WHEN** a player plays a card
- **THEN** costs are paid successfully before the card enters play or its action effects resolve

#### Scenario: Action remains in Play zone while resolving
- **WHEN** an action’s effects resolve
- **THEN** the action remains in the Play zone during resolution and does not count itself in the discard for effects checked during that resolution

#### Scenario: Enter-play pipeline has no intermediate state
- **WHEN** a card enters play with applicable enter-play modifiers
- **THEN** those modifiers are applied as the card is being played, before observers can act on an unmodified intermediate in-play state

### Requirement: Announced-card zone re-derivation
The play process SHALL re-derive the announced card’s current zone from its card instance at the play step, so a card that changes zones during its own play process is played from its new zone.

#### Scenario: Card changes zones during its own play
- **WHEN** the announced card changes zones between announcement and the play step
- **THEN** the play completes from the card’s re-derived current zone rather than the originally announced zone

### Requirement: Activated ability process
The system SHALL use an activated ability by announcing it, choosing its cost option, calculating and paying its cost, and resolving its effect with official trigger and bag behavior. Payment bindings the cost declares SHALL be seeded into the resolving effect's context.

#### Scenario: Unpayable ability cannot be activated
- **WHEN** an activated ability's cost cannot be paid
- **THEN** activation is rejected without applying any part of the ability

#### Scenario: Ability trigger waits for the action barrier
- **WHEN** using an ability creates trigger conditions
- **THEN** those triggers are queued and resolved according to effect resolution and bag rules rather than interrupting the costed action

#### Scenario: Named payments bind their paid cards
- **WHEN** the ability's cost declares a payment binding and the payment succeeds
- **THEN** the paid cards are readable by name in the resolving effect's context

### Requirement: Quest process
The system SHALL quest by declaring a legal character, checking limits and costs, exerting it, gaining lore, and then resolving quest-related triggers and bag behavior.

#### Scenario: Lore is gained before quest triggers resolve
- **WHEN** a character quests and its quest triggers are pending
- **THEN** lore is gained before those triggers resolve

#### Scenario: Illegal quest is rejected atomically
- **WHEN** a character cannot legally quest because of exertion, limits, or costs
- **THEN** the action is rejected without exerting the character or changing lore

### Requirement: Challenge process
The system SHALL challenge through declaration, limit and cost checks, challenger exertion, a bag barrier, damage calculation, simultaneous damage, a game-state check, another bag barrier, challenge completion, and after-challenge effects.

#### Scenario: Declaration triggers resolve before damage
- **WHEN** a challenge is declared and a declaration trigger is queued
- **THEN** that trigger resolves before challenge damage is calculated

#### Scenario: Removed participant prevents damage
- **WHEN** a challenge participant is removed before the damage step
- **THEN** damage involving that participant is not dealt

#### Scenario: Damage is simultaneous
- **WHEN** a legal challenge reaches its damage step
- **THEN** challenger and defender damage is applied as simultaneous damage before the subsequent game-state check

#### Scenario: Readying does not remove a challenger
- **WHEN** a challenger becomes ready during a challenge
- **THEN** it remains in the challenge unless another effect removes it

### Requirement: Action-local game-state and bag checkpoints
The system SHALL run game-state checks and bag barriers at the official points inside turn actions rather than only after the whole command completes.

#### Scenario: Challenge has a post-damage check
- **WHEN** challenge damage is applied
- **THEN** a game-state check and bag resolution occur before the challenge ends

#### Scenario: Quest exposes its bag barrier
- **WHEN** quest lore is gained and quest triggers are queued
- **THEN** those triggers are resolved through the bag according to the quest process

### Requirement: Unsupported actions fail clearly
The system SHALL reject actions whose runtime is not implemented, including moving a character to a location and playing a location, with a stable unsupported-action diagnostic rather than a silent no-op.

#### Scenario: Location movement is rejected
- **WHEN** a player attempts to move a character to a location in the first runtime milestone
- **THEN** the command is rejected as unsupported without moving the character

#### Scenario: Unsupported card play is rejected
- **WHEN** a player attempts to play a card kind with no implemented play process
- **THEN** the action is rejected as unsupported rather than entering play without behavior

### Requirement: Illegal actions do not commit
The system SHALL validate the complete action before committing it, and a rejected action SHALL leave game state, event history, payment resources, and pending triggers unchanged.

#### Scenario: Failed challenge declaration rolls back
- **WHEN** a challenge is declared illegally
- **THEN** no challenger is exerted, no event is committed, and no trigger is queued

#### Scenario: Failed play preserves resources
- **WHEN** a play process fails after selections or preliminary changes
- **THEN** all reserved resources and selected objects are restored before the rejection is returned

### Requirement: Play prevention is a declaration-time limiter
The system SHALL check continuous play prevention when a play is declared on every play path — the turn action's hand plays and effect-initiated plays alike — before any cost is planned or paid, superseding permission (CR 1.2.2).

#### Scenario: A hand play of the denied kind is rejected
- **WHEN** a prevented player announces playing a card of the denied kind
- **THEN** the action is rejected with the play-prevented rejection and no payment, zone change, or event is committed

#### Scenario: An effect play of the denied kind is refused
- **WHEN** an effect-initiated play's candidate is of the denied kind
- **THEN** the resolution fails as a play-restriction violation before any candidate pays or moves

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
