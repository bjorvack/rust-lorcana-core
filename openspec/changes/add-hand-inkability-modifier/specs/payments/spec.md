# Spec Delta

## ADDED Requirements

### Requirement: Inkability reads hand modifiers

The system SHALL evaluate hand inkability modifiers in the ink action's legality check. Ink-cost planning has no hand-inkability read: an ink obligation is paid by exerting ready inkwell cards, which are inkable by construction (CR 4.3.2.4), so hand cards — inkable or not — are never payment candidates.

#### Scenario: Ink action reads modified hand cards
- **WHEN** the ink action checks a hand card's inkability
- **THEN** a card under an any-ink modifier counts as inkable while the modifier holds

#### Scenario: Ink obligations are paid from the inkwell
- **WHEN** the payment planner proposes ink candidates for an ink obligation
- **THEN** only ready inkwell cards are offered, even while a hand card counts as inkable
