# Spec Delta

## ADDED Requirements

### Requirement: Declarative scenario catalogs

The system SHALL express a single card's behavior verification as a declarative scenario (setup steps, scripted choices, actions, expectations) stored as data per set, and SHALL execute each scenario against the real turn machine through the shared behavior harness.

#### Scenario: Scenario drives the engine
- **WHEN** a scenario file is loaded and run
- **THEN** the referenced card's behavior is exercised through the real engine and observable outcomes are asserted, not a restatement of the encoding

#### Scenario: Setup is reproducible
- **WHEN** two runs execute the same scenario
- **THEN** the arranged game state and asserted outcomes are identical

### Requirement: Closed scenario format with loud failures

The system SHALL refuse scenario operations it does not recognize and SHALL reject scenarios that assert nothing, instead of skipping or passing vacuously.

#### Scenario: Unknown operation fails
- **WHEN** a scenario file contains an operation the runner does not implement
- **THEN** the run fails with a diagnostic naming the file and operation

#### Scenario: Empty expectations fail
- **WHEN** a scenario declares no expectations
- **THEN** loading fails with a message that the scenario asserts nothing

### Requirement: Per-card scenario evidence

The system SHALL credit a scenario's verification evidence only to the card named in the scenario's card field, so cards that merely appear in setup gain no coverage.

#### Scenario: Setup card gains no credit
- **WHEN** a scenario uses another card only as setup
- **THEN** only the scenario's card-under-test is credited

#### Scenario: Duplicate scenarios fail
- **WHEN** two scenarios verify the same card
- **THEN** loading fails naming the duplicate
