# Spec Delta

## ADDED Requirements

### Requirement: Add importer vocabulary for later sets
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Dry-run report
- **WHEN** pinned snapshots for every released set and import-set runs without --write
- **THEN** it writes nothing and lists every unknown vocabulary item with the card named

#### Scenario: Unsupported kind blocks write
- **WHEN** a snapshot containing a Location before locations are supported and import-set --write runs
- **THEN** it fails naming the card instead of writing a placeholder
