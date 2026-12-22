# Spec Delta

## ADDED Requirements

### Requirement: Add template assisted encoding
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Applied template equals hand encoding
- **WHEN** a set 1 or 2 card whose wording matches a template and draft --apply runs on a copy
- **THEN** the produced abilities equal the committed ones

#### Scenario: Unmatched wording is untouched
- **WHEN** a card whose wording matches no template and draft --apply runs
- **THEN** its Unencoded placeholder is unchanged
