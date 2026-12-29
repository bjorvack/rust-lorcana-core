# Spec Delta

## ADDED Requirements

### Requirement: Bound banish payments record last-known detail

The system SHALL allow a banish cost to record the cards it banished under a
named payment binding together with the characteristics those cards had just
before the payment moved them out of play (CR 6.7.7), and a dependent effect's
characteristic read on that payment SHALL answer from the recorded detail.

#### Scenario: The paid card's last-known strength drives the comparison
- **WHEN** an effect pays a bound banish cost on a character whose strength
  was modified while it was in play, and the dependent clause compares against
  the paid card's strength
- **THEN** the comparison reads the strength the card had just before it left
  play, including the modification, not the printed value

#### Scenario: A read of an unrecorded characteristic fails loudly
- **WHEN** a dependent effect reads a characteristic the paid card's kind does
  not carry, or a payment name the cost never declared
- **THEN** resolution fails with a typed error instead of a default value

#### Scenario: A bound banish selection must draw from play
- **WHEN** a bound banish cost selects from a zone other than play
- **THEN** validation rejects the definition, because last-known detail exists
  only for cards that were in play

#### Scenario: Unpayable bound banish skips the dependent clause
- **WHEN** the bound banish selection has no candidates, so the cost cannot be
  paid
- **THEN** the dependent clause is skipped, the unpayable cost is recorded as
  a failure, and later independent clauses still resolve (CR 6.1.5.1)
