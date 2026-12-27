# Spec Delta

## ADDED Requirements

### Requirement: Pending-ability triage report
The system SHALL classify every Unencoded ability in the configured sets into exactly one class — a template hit, a grammar extension naming its tracked template family, a primitive need naming its owning change, or an interpretation need — in a deterministic report with a machine-readable mode.

#### Scenario: Every pending ability is classified
- **WHEN** the triage runs over the configured sets
- **THEN** each Unencoded ability and action effect appears in exactly one class with its card named, in a total order

#### Scenario: The report is deterministic
- **WHEN** the triage runs twice on unchanged data
- **THEN** the text and JSON outputs are identical

#### Scenario: Primitive claims are checkable
- **WHEN** an ability is classified as needing a primitive
- **THEN** the report names the owning OpenSpec change, and the change exists

#### Scenario: Unowned families are visible
- **WHEN** a classified family has no queued owning change
- **THEN** the report marks it unowned so the gap becomes a new change rather than a silent default
