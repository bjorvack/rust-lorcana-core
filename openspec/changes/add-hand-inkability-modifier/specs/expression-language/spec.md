# Spec Delta

## ADDED Requirements

### Requirement: Hand inkability modifier

The system SHALL express "cards in your hand count as having any ink type" as a static modifier characteristic scoped to the hand, honored wherever inkability is checked.

#### Scenario: Any card inks while held
- **WHEN** the modifier holds and a player inks a mismatched-ink card from hand
- **THEN** the ink action is legal

#### Scenario: Scope ends with the source
- **WHEN** the source leaves play or the condition expires
- **THEN** mismatched-ink cards in hand are no longer inkable
