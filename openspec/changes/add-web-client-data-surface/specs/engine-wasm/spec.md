# Spec Delta

## MODIFIED Requirements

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
