# Spec Delta

## ADDED Requirements

### Requirement: Add dual ink and dual named cards
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Multi-ink card legality
- **WHEN** A card with inks Amber and Ruby and the deck selects Amber and Steel
- **THEN** legality reports the card as outside the deck inks

#### Scenario: Dual-named match
- **WHEN** a character printed as "Sulley & Boo" and a "named Boo" filter is evaluated
- **THEN** the character matches and still counts as one character
