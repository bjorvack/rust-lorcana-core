# Spec Delta

## ADDED Requirements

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
