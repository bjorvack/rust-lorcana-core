# Spec Delta

## ADDED Requirements

### Requirement: Location ability template coverage

The system SHALL provide exact-match draft templates for the recurring location abilities (arrival triggers, while-here quest triggers, move-cost reductions, while-here statics) expressed through the location primitives.

#### Scenario: Location template hit encodes
- **WHEN** a pending location ability matches a location family exactly
- **THEN** the applier writes the typed encoding against the location primitives

#### Scenario: Prerequisites gate application
- **WHEN** the location primitives have not landed
- **THEN** the applier refuses the location templates
