# Spec Delta

## ADDED Requirements

### Requirement: Written sets include their set manifest

The system SHALL write the set manifest (`cards/sets/set-N.ron`) when
`import-set --write` creates a set's catalog, derived from the pinned
snapshot's set metadata, with the set code left unset unless a verified
code is authored.

#### Scenario: A written set loads
- **WHEN** `import-set --set N --write` completes
- **THEN** the catalog loads with no `MissingPrinting` or
  `UnknownSetReference` diagnostics for that set

#### Scenario: Existing manifests are never rewritten
- **WHEN** the set's manifest already exists
- **THEN** the import reports it and leaves the file untouched

#### Scenario: The dry run names the gap
- **WHEN** a dry run finds no manifest for the set
- **THEN** the report names the missing manifest as a finding
