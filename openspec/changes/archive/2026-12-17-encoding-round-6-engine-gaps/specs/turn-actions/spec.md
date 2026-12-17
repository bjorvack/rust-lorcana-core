# Spec Delta

## ADDED Requirements

### Requirement: Play prevention is a declaration-time limiter
The system SHALL check continuous play prevention when a play is declared on every play path — the turn action's hand plays and effect-initiated plays alike — before any cost is planned or paid, superseding permission (CR 1.2.2).

#### Scenario: A hand play of the denied kind is rejected
- **WHEN** a prevented player announces playing a card of the denied kind
- **THEN** the action is rejected with the play-prevented rejection and no payment, zone change, or event is committed

#### Scenario: An effect play of the denied kind is refused
- **WHEN** an effect-initiated play's candidate is of the denied kind
- **THEN** the resolution fails as a play-restriction violation before any candidate pays or moves

## MODIFIED Requirements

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
