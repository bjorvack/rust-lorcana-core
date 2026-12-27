# Spec Delta

## ADDED Requirements

### Requirement: Move-to-location effects

The system SHALL express moving characters to a location as a typed effect with an optional free-move flag, and SHALL route it through the normal move flow so arrival triggers and move-cost rules apply.

#### Scenario: Paid move pays the cost
- **WHEN** an effect moves a character without free-move
- **THEN** the move cost is paid through the payment flow before the character arrives

#### Scenario: Free move still fires arrival
- **WHEN** an effect moves a character with free-move
- **THEN** no move cost is charged and location arrival triggers still resolve

#### Scenario: Invalid targets fail loudly
- **WHEN** an effect names a non-location destination or moves a non-character
- **THEN** validation rejects the definition
