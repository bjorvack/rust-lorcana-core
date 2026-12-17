# Spec Delta

## ADDED Requirements

### Requirement: Replacement applicability sees the proposed event
The replacement pipeline SHALL evaluate each stored replacement's applicability condition with the facts of the event node about to occur in scope, derived from the clause itself, and SHALL make those facts available to the chosen rewrite while it executes.

#### Scenario: A damage-redirect replacement applies to a matching proposed damage node
- **WHEN** a clause is about to deal damage to a character of the replacement's controller and a stored replacement's predicate matches that proposed event
- **THEN** the pipeline offers the replacement for application before the node executes

#### Scenario: The rewritten clause reads the proposed amount
- **WHEN** the affected player accepts a replacement whose rewrite removes "that much" damage
- **THEN** the rewrite resolves the proposed amount from its context and removes it from the rewritten target

#### Scenario: Non-damage nodes propose no facts
- **WHEN** the clause about to execute records no damage-shaped event
- **THEN** no proposed-event facts are in scope and proposed-event predicates do not match
