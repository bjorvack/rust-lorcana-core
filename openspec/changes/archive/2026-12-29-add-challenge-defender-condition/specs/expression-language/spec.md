# Spec Delta

## ADDED Requirements

### Requirement: Challenge-defender-conditioned effects

The system SHALL provide a typed predicate that holds while the evaluated
object participates in the challenge currently in progress in a declared
role and the opposite participant matches a card query (CR 4.6.4-4.6.7,
CR 4.6.8), so a modifier or static can apply only while its subject
challenges — or is challenged by — a defender of a constrained kind.

#### Scenario: A strength modifier applies only while challenging a location
- **WHEN** an effect gives a character +3 strength for this turn with the
  continuous condition "the evaluated object is the challenger in the
  challenge in progress and the defender is a location", and the character
  declares a challenge against a location
- **THEN** the character's strength during that challenge's damage step
  reads the bonus, and the damage dealt includes it

#### Scenario: The bonus does not widen to other defenders or other times
- **WHEN** the same character challenges an exerted character, or acts while
  no challenge is in progress, in the same turn
- **THEN** the strength read carries no bonus, and after the turn ends the
  modifier has expired

#### Scenario: The subject is the modifier carrier, not the effect source
- **WHEN** an effect-created modifier (whose source effect is gone) is
  evaluated while its carrier is the challenger in an in-progress challenge
  against a matching defender
- **THEN** the predicate reads the carrier and holds, without relying on the
  absent source effect

#### Scenario: A read without an evaluated object fails loudly
- **WHEN** the predicate is evaluated in a position whose evaluation scope
  has no target object
- **THEN** evaluation fails with a typed error instead of silently matching
  nothing

#### Scenario: The opposite participant is query-checked
- **WHEN** the declared role's opposite participant does not match the
  predicate's card query (kind, name, state, or characteristic filters,
  play-zone scoped)
- **THEN** the predicate does not hold, and a non-play query zone never
  matches an in-play participant
