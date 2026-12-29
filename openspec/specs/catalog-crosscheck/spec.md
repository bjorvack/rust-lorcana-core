# catalog-crosscheck Specification

## Purpose

The committed catalog is validated against pinned official data with classified, exit-coded drift findings, offline by default and reproducible from committed snapshots.

## Requirements

### Requirement: Registry-vs-snapshot drift report
The system SHALL provide a CLI command that diffs the card registry against a committed lorcast snapshot and reports drift as classified findings: identity (name/version/full name), inks, cost, inkwell, classifications, set membership, collector numbers, rarity, and generated reminder text versus printed text.

#### Scenario: A clean catalog passes
- **WHEN** the registry is diffed against the committed Set-1 snapshot it was built from
- **THEN** the report lists no findings and the command exits zero

#### Scenario: Each drift class is detected
- **WHEN** a mutated fixture changes one compared field at a time (for example a cost, a classification, or a collector number)
- **THEN** the report lists exactly the mutated card under the matching class

### Requirement: Dual-ink comparison
The system SHALL compare dual-ink definitions against the snapshot's dual-ink representation rather than the single-ink string field, which lorcast leaves null for dual-ink cards.

#### Scenario: A dual-ink card compares correctly
- **WHEN** the diff reaches a definition with two inks whose snapshot entry carries the dual-ink representation
- **THEN** both inks are compared and no false drift is reported

### Requirement: Exit codes and strictness
The command SHALL exit zero when unclean findings are absent, non-zero when any finding exists, and SHALL treat the reminder-text class as fatal under `--strict`.

#### Scenario: Strict mode escalates reminder-text drift
- **WHEN** a generated reminder text differs from the printed text and `--strict` is set
- **THEN** the command exits non-zero naming the card and both texts

#### Scenario: Without strict, reminder-text drift is a warning
- **WHEN** the same drift is present without `--strict`
- **THEN** the report lists the finding as a warning and the command still exits zero

### Requirement: Pinned offline snapshots
The command SHALL run from the committed snapshot by default and SHALL only fetch live data when explicitly asked, recording the fetch date and source with the refreshed snapshot.

#### Scenario: Default runs are offline and reproducible
- **WHEN** the command runs without refresh flags
- **THEN** it reads only the committed snapshot and produces identical output across runs on the same registry

### Requirement: Completed-set snapshot crosscheck
A set SHALL pass its pinned offline snapshot crosscheck without error-level findings before it is designated complete. Reminder-text findings SHALL remain warnings unless strict mode is explicitly requested.

#### Scenario: Error-level drift blocks completion
- **WHEN** a set's identity, inks, cost, inkwell, type-line, classifications, rarity, or collector-number data differs from its pinned snapshot
- **THEN** its completion gate fails and names the card and drift class

#### Scenario: Reminder-text warning preserves current policy
- **WHEN** a completed-set crosscheck finds only reminder-text differences and runs without `--strict`
- **THEN** the findings remain visible as warnings and do not by themselves invalidate behavior-based `Verified` statuses

#### Scenario: Strict text audit remains available
- **WHEN** a reviewer runs the set's crosscheck with `--strict`
- **THEN** reminder-text differences also produce a failing audit that can be scheduled separately from matrix completion
