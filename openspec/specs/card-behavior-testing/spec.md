# card-behavior-testing Specification

## Purpose

Provides reusable, deterministic integration-test machinery for proving that catalog card definitions produce their encoded gameplay behavior under explicitly arranged game states.

## Requirements

### Requirement: Catalog-backed scenario arrangement
The system SHALL let card behavior tests construct a deterministic game using real catalog definitions while explicitly arranging test-relevant state instead of depending on opening draws or ad hoc state mutation.

#### Scenario: Arranged state is reproducible
- **WHEN** two equivalent scenarios arrange the same cards, zones, readiness, damage, lore, inkwell contents, and active player
- **THEN** the resulting test-relevant game state is equivalent before any behavior is exercised

#### Scenario: Invalid arrangement fails loudly
- **WHEN** a scenario references an unknown card or requests an impossible arrangement
- **THEN** test setup fails with a diagnostic identifying the invalid arrangement rather than silently omitting it

### Requirement: Behavior-family drivers
The system SHALL provide reusable ways to exercise static abilities, triggered abilities, activated abilities, and card plays through engine-level commands, queries, and resolution flows rather than duplicating bespoke machinery in every card test.

#### Scenario: Triggered ability uses the bag
- **WHEN** a test causes an event that matches a card's triggered ability
- **THEN** the driver resolves the pending triggered ability through the normal bag flow before assertions run

#### Scenario: Static ability is observed continuously
- **WHEN** a test arranges or changes state affecting a static ability
- **THEN** the driver observes the resulting effective characteristics, keywords, permissions, or legality without requiring a manual refresh event

### Requirement: Explicit deterministic choices
The system SHALL require tests to script meaningful player choices explicitly and SHALL make unexpected or unused choice scripts fail the test.

#### Scenario: Unscripted choice fails
- **WHEN** behavior resolution reaches a pending choice for which the scenario has no scripted answer
- **THEN** the test fails with a diagnostic identifying the pending choice instead of selecting an arbitrary candidate

#### Scenario: Unused scripted choice fails
- **WHEN** a scripted choice remains unused after the behavior has finished resolving
- **THEN** the test fails so stale expectations cannot mask a change in card behavior

### Requirement: Semantic state assertions
The system SHALL compare normalized, semantically relevant game facts rather than requiring equality of raw complete engine state.

#### Scenario: Focused final-state comparison
- **WHEN** a behavior finishes resolving
- **THEN** the test can assert relevant zone contents, object readiness and damage, player lore, effective characteristics, keywords, active modifiers, and action legality without depending on unrelated allocation or setup details

#### Scenario: Raw-state equality is not required
- **WHEN** two executions differ only in irrelevant internal identities or arrangement order but agree on the asserted semantic facts
- **THEN** the semantic comparison succeeds

### Requirement: Event and rejection evidence
The system SHALL let behavior tests assert selected event ordering, event provenance, payment-relevant history, and illegal-action rejection outcomes when those facts are part of the card behavior under test.

#### Scenario: Event provenance is asserted
- **WHEN** a card behavior depends on damage, banishment, movement, draw, or payment provenance
- **THEN** the test can assert the relevant event type and participants rather than inferring success only from final zone contents

#### Scenario: Illegal action remains rejected
- **WHEN** a card behavior makes an action illegal or leaves it legal
- **THEN** the test can assert the corresponding rejection or acceptance at the ordinary action-validation seam

### Requirement: Unsupported behavior is visible
The system SHALL treat unsupported, partially resolved, or silently skipped card behavior as a test failure rather than as a passing vacuous scenario.

#### Scenario: Unsupported primitive does not pass vacuously
- **WHEN** a catalog definition reaches behavior the engine cannot represent or resolve
- **THEN** the test reports that unsupported behavior instead of treating the missing effect as a no-op

### Requirement: Reusable coverage without flattening complex cards
The system SHALL support reusable behavior-family scenarios for simple cards while preserving full bespoke scenarios for complex interactions and timing edges.

#### Scenario: Complex interaction remains bespoke
- **WHEN** a card requires a timing, targeting, payment, or multi-card interaction not expressible as a simple reusable family case
- **THEN** coverage requires a dedicated scenario that scripts the interaction explicitly rather than weakening it to fit the reusable form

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
