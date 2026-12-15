# card-import Specification

## Purpose

Imports new-set card data into the catalog from pinned research snapshots reproducibly and non-destructively: typed, unambiguous fields only, with unencoded abilities as visible placeholders and every difference against committed data reported instead of applied.

## Requirements

### Requirement: Reproducible import from pinned snapshots
The system SHALL import set data only from a locally pinned research snapshot whose recorded hash matches, and SHALL produce identical output for identical input.

#### Scenario: Same snapshot, same output
- **WHEN** the same pinned snapshot is imported twice into empty directories
- **THEN** the written files are byte-identical

#### Scenario: Tampered snapshot is rejected
- **WHEN** a snapshot's content does not match its recorded SHA-256
- **THEN** the import fails before writing anything and names the snapshot file

### Requirement: Typed-only card data
The system SHALL import only identity, names, inks, cost, inkable, kind statistics, classifications, song flag, keywords with values, printings, and named placeholders for unencoded abilities and effects, and SHALL never write encoded abilities, effects or play options.

#### Scenario: Unencoded abilities become named placeholders
- **WHEN** a snapshot card has non-keyword abilities or action effects
- **THEN** the imported definition holds one `Unencoded` placeholder per ability or effect, carrying the source name, kind and text, and its matrix entry is Pending

#### Scenario: Unknown keyword fails loudly
- **WHEN** a snapshot card lists a keyword the schema does not know
- **THEN** the import fails and names the card and keyword instead of dropping it

### Requirement: Non-destructive re-import
The system SHALL leave existing card files and coverage entries unchanged when re-importing, and SHALL report any difference between the snapshot and committed data.

#### Scenario: Hand-authored data survives
- **WHEN** an import runs over a catalog whose cards have authored abilities and matrix test references
- **THEN** those files and entries are unchanged after the import

#### Scenario: Statistic drift is reported
- **WHEN** a snapshot card's cost or statistics differ from the committed definition
- **THEN** the import reports the card and field and does not modify the file

### Requirement: Drafts never modify card files
The system SHALL emit ability drafts only as command output and SHALL provide no command that writes drafts into card files.

#### Scenario: Draft output only
- **WHEN** a draft is requested for a card
- **THEN** suggested clauses are printed and no file under `cards/` changes

### Requirement: Missing abilities are flagged against the source
The system SHALL compare each card's source abilities with its encoded abilities and placeholders on every import run and SHALL report every source ability that has neither, failing in check mode.

#### Scenario: Silently missing ability is flagged
- **WHEN** a source card lists the abilities ANIMATE BROOM and CEASELESS WORKER and the committed definition encodes only ANIMATE BROOM, with no placeholder
- **THEN** the import reports `missing-ability` for CEASELESS WORKER on that card

#### Scenario: Check mode fails on missing abilities
- **WHEN** `import-set --check` runs and any card has a `missing-ability` finding
- **THEN** the command exits non-zero after listing every finding, and writes no files

#### Scenario: Unmatched encoded ability is reported
- **WHEN** a definition encodes an ability whose name matches no source ability
- **THEN** the import reports `unknown-ability` for review without failing check mode
