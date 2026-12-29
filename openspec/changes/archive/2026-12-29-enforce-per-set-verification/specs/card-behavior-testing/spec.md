# Spec Delta

## ADDED Requirements

### Requirement: Declarative scenario catalogs

The system SHALL express a single card's behavior verification as a per-set declarative scenario containing setup, scripted choices, actions, and expectations, and SHALL execute it against the real turn machine through the shared behavior harness.

#### Scenario: Scenario drives the engine

- **WHEN** a declarative scenario is loaded and run
- **THEN** the named card's behavior is exercised through real engine commands and observable outcomes are asserted rather than restating the encoding

#### Scenario: Setup is reproducible

- **WHEN** two runs execute the same scenario with the same seed and choices
- **THEN** the arranged state, behavior events, and asserted outcomes are identical

### Requirement: Closed scenario format with loud failures

The scenario runner SHALL refuse unknown operations and scenarios without expectations instead of skipping them or letting them pass vacuously.

#### Scenario: Unknown operation fails

- **WHEN** a scenario file contains an operation the runner does not implement
- **THEN** loading or execution fails with a diagnostic naming the file and operation

#### Scenario: Empty expectations fail

- **WHEN** a scenario declares no expectations
- **THEN** loading fails with a diagnostic that the scenario asserts nothing

### Requirement: Per-card scenario evidence

A declarative scenario SHALL credit verification evidence only to the card named as its card under test; cards used only in setup SHALL receive no coverage credit.

#### Scenario: Setup card gains no credit

- **WHEN** a scenario uses another card only to arrange the game state
- **THEN** only the scenario's named card under test receives behavior evidence

#### Scenario: Duplicate scenarios fail

- **WHEN** two scenarios name the same card under test
- **THEN** scenario loading fails and names the duplicate evidence key
