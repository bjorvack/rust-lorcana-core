# Spec Delta

## ADDED Requirements

### Requirement: Song and action template coverage

The system SHALL provide exact-match draft templates for the song sing static and for the recurring action effect lines (damage, heal, bounce, deck-view destinations, draw riders, reveal-and-discard).

#### Scenario: Song static encodes
- **WHEN** a pending song carries the standard sing static
- **THEN** the applier writes the payment-reduction encoding

#### Scenario: Multi-clause actions decompose
- **WHEN** an action line is trigger-free and its clauses each match a clause template
- **THEN** the composed encoding is written
