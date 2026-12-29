# Spec Delta

## ADDED Requirements

### Requirement: Dependent effects read the payment bindings their cost declared

The system SHALL seed a PayThen clause's dependent effect with the payment
bindings the cost's bound leaves declared, so a dependent clause reads the
resources its own payment recorded; a paid card that left play is read through
its recorded last-known detail (CR 6.7.7).

#### Scenario: The dependent clause reads the bound banish payment
- **WHEN** a PayThen clause pays a bound banish cost and its dependent effect
  reads the binding through a payment reference
- **THEN** the read answers from the banished card's recorded last-known
  characteristics, and the banished card itself is no longer in play

#### Scenario: The activation seam seeds the same bindings
- **WHEN** an activated ability pays a bound banish cost
- **THEN** the ability's effect reads the binding the cost declared, seeded
  from the payment plan exactly as the PayThen path seeds it from the record

#### Scenario: A reference the cost never declared fails loudly
- **WHEN** an effect reads a payment binding no cost leaf declared
- **THEN** validation rejects the definition, and a runtime read fails with a
  typed error instead of resolving to a default
