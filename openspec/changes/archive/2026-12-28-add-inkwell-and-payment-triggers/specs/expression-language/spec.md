# Spec Delta

## ADDED Requirements

### Requirement: Inkwell event trigger

The system SHALL express "whenever a card is put into your inkwell" as a
trigger watching the recorded ink event, scoped to whose inkwell accepts
the card.

#### Scenario: Each ink triggers
- **WHEN** the source's controller puts any card into their inkwell
- **THEN** the trigger queues once per card inked

#### Scenario: Another player's inkwell does not trigger
- **WHEN** an opponent inks a card
- **THEN** a trigger scoped to your inkwell does not queue

### Requirement: Payment observation trigger

The system SHALL express "whenever you pay N {I} or less to play a card"
as a trigger watching the recorded payment event, matching the paid
resource kind and an amount bound.

#### Scenario: A cheap play triggers
- **WHEN** a player pays an amount within the bound to play a card
- **THEN** the trigger queues with the played card as provenance

#### Scenario: A costlier play does not trigger
- **WHEN** the paid amount exceeds the bound
- **THEN** the trigger does not queue
