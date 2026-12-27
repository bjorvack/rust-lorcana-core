# Spec Delta

## ADDED Requirements

### Requirement: Pending-ability triage report

The system SHALL classify every Unencoded ability in the configured sets as a template hit, a primitive need naming its owning change, or an interpretation need, in a deterministic report.

#### Scenario: Every pending ability is classified
- **WHEN** the report runs over Sets 1-4
- **THEN** each Unencoded ability appears in exactly one class with its card named

#### Scenario: The report is deterministic
- **WHEN** the report runs twice on unchanged data
- **THEN** the outputs are identical

#### Scenario: Primitive claims are checkable
- **WHEN** an ability is classified as needing a primitive
- **THEN** the report names the owning OpenSpec change
