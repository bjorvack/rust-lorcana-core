# Spec Delta

## ADDED Requirements

### Requirement: Add shift variants
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Duo Shift
- **WHEN** two eligible characters of the named pair and Duo Shift is played onto them
- **THEN** one stack is formed with both underneath and the top card supplies characteristics

#### Scenario: Unknown Shift wording
- **WHEN** a research reminder text matching no known Shift variant and the importer runs
- **THEN** the import fails naming the card
