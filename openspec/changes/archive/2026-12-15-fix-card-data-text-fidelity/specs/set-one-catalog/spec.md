# Spec Delta

## ADDED Requirements

### Requirement: Selection ownership matches printed wording
The system SHALL encode each card selection with an owner scope consistent with the printed wording, so that "opposing" cards select only opponents' cards and "your" cards select only the controller's cards.

#### Scenario: Opposing selection excludes the controller's cards
- **WHEN** Anna – Heir to Arendelle's ability resolves with the controller and an opponent each controlling characters in play
- **THEN** only the opponent's characters are legal choices and the controller's characters are not offered

#### Scenario: Wording mismatch is reported
- **WHEN** a card's printed text contains an ownership or quantity trigger word with no matching typed field and no recorded interpretation
- **THEN** the fidelity audit fails and names the card and the unmatched word

#### Scenario: Reviewed exception is accepted
- **WHEN** a flagged card has an `interpretation` entry explaining the divergence
- **THEN** the audit passes for that card and the entry stays visible in the coverage matrix

### Requirement: Every printed ability is encoded
The system SHALL fail validation when a card's printed text names an ability that has no corresponding encoded ability, so that a missing ability can never behave as a silent no-op.

#### Scenario: Missing ability fails
- **WHEN** a card's printed text contains two named abilities and its definition encodes only one
- **THEN** the check fails and names the card and the unencoded ability

#### Scenario: Broom banishment returns the card
- **WHEN** Mickey Mouse – Wayward Sorcerer is in play and one of its controller's Broom characters is banished in a challenge
- **THEN** its controller may return that card to their hand

#### Scenario: Broom discount applies only to Broom characters
- **WHEN** Mickey Mouse – Wayward Sorcerer is in play and its controller plays a card with the Broom classification that is not a character
- **THEN** no cost reduction from ANIMATE BROOM applies
