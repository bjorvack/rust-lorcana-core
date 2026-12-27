# Spec Delta

## ADDED Requirements

### Requirement: Opponent-actor selection vocabulary

The system SHALL express effects whose selecting actor is an opponent while the effect constrains the outcome, and SHALL reject opponent-actor forms whose outcome is not deterministically constrained.

#### Scenario: Opponent exerts their own character
- **WHEN** Triton's-Decree-shaped effect resolves
- **THEN** each opponent selects one of their own characters and it exerts

#### Scenario: Controller picks from revealed hand
- **WHEN** a reveal-and-discard effect resolves
- **THEN** the controller selects the discarded card from the revealed hand and only that card is discarded
