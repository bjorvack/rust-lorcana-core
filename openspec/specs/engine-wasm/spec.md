# engine-wasm Specification

## Purpose

The engine, catalog, and legality run in the browser: one wasm build, JSON in and out, with native/wasm parity gated by node tests.

## Requirements

### Requirement: wasm engine target

The system SHALL compile the rules engine and card registry to
`wasm32-unknown-unknown` behind a wasm-bindgen session facade exposing game
creation, deck validation against a format, legal-action enumeration, and
action submission. Deck validation SHALL honor the inks declared by each
seat in the seats payload, so wasm diagnostics equal the native validation
result for the same deck and declaration.

#### Scenario: A session can be created and driven from wasm

- **WHEN** a session is created for a validated deck pair and a seed
- **THEN** enumeration returns at least the mulligan decision, and
  submitting an enumerated action is accepted

#### Scenario: Legality is available in wasm

- **WHEN** a deck is validated from the wasm facade against a format
  snapshot
- **THEN** the result and diagnostics equal the native validation result
  for the same inputs

#### Scenario: Declared inks reach validation

- **WHEN** a deck is validated with a declared ink set covering its cards
- **THEN** no `ink-color` diagnostic is produced, while the same deck
  declared with a foreign ink set trips `ink-color` for the uncovered cards

### Requirement: Native/wasm parity
The wasm build SHALL reproduce native results exactly for the same seed and decision log.

#### Scenario: A fixed transcript agrees across targets
- **WHEN** a fixed-seed decision transcript is executed natively and in wasm (node)
- **THEN** both executions reach an identical `GameResult` and event log

#### Scenario: Rejections agree across targets
- **WHEN** an illegal action is submitted natively and in wasm
- **THEN** both reject with the same rejection kind
