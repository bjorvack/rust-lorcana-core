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

### Requirement: Event tail for clients

The wasm facade SHALL expose the events committed after a cursor, in commit
order, carrying the provenance the event log records (kind, cause, affected
cards and players, origin and destination zones, payment reference), and
SHALL fail loudly for a cursor it cannot serve.

#### Scenario: Events after a cursor arrive in order

- **WHEN** a client submits one action and reads the tail from its previous
  cursor
- **THEN** exactly the events that action committed arrive, in sequence
  order, with their cause and affected cards

#### Scenario: An unusable cursor fails loudly

- **WHEN** the facade is asked for events after a cursor beyond the log
- **THEN** the call fails with a diagnostic instead of returning an empty or
  fabricated batch

### Requirement: Pending-decision and bag view

The wasm facade SHALL expose the ordered bag of pending triggered effects
with their source references, and the current pending decision — kind,
chooser, and source context — when one is pending.

#### Scenario: The bag is public and ordered

- **WHEN** two triggered abilities are queued
- **THEN** the pending view lists both, in resolution order, with their
  source references, identically for every viewer

#### Scenario: No pending decision is reported as such

- **WHEN** the machine awaits a command rather than an answer
- **THEN** the pending view's decision is null while the bag still lists any
  queued effects

### Requirement: Per-seat agent stepping

The wasm facade SHALL attach a registered arena agent to a seat and SHALL
apply exactly one decision for the awaiting agent-controlled seat per step,
failing loudly when the awaiting seat has no agent or the agent name is
unknown.

#### Scenario: An AI seat acts without client decisions

- **WHEN** the engine awaits a seat with an attached agent and the client
  steps
- **THEN** exactly one decision is applied inside the engine and the awaiting
  seat updates

#### Scenario: Agent parity with the native runner

- **WHEN** the same seed and agents drive the game through the facade and
  through the native arena runner
- **THEN** the choices and the final result agree

#### Scenario: Unknown agent names fail loudly

- **WHEN** a client attaches an agent name that is not registered
- **THEN** the call fails with a diagnostic listing the registered agents

### Requirement: Effective characteristics and keywords in views

The wasm facade SHALL expose each visible object's effective strength,
willpower, lore, and cost, and its active keyword families split into printed
and granted, and SHALL populate modifier amounts including continuous
modifiers whose target is visible.

#### Scenario: A buffed character shows its effective value

- **WHEN** a character with 2 printed strength is modified to 4
- **THEN** the object view reports effective strength 4 with the modifier
  amount visible to the viewer

#### Scenario: Granted keywords are distinguishable

- **WHEN** an effect grants a keyword family to a visible object
- **THEN** the object view reports the family as granted, distinct from the
  definition's printed keywords

### Requirement: Trained model as a seat agent

The wasm facade SHALL accept the trained play-policy model as agent weights
delivered by the client, SHALL construct a deterministic `trained` agent from
them and the game's definitions, and SHALL fail loudly when `trained` is
requested without weights or when the artifact's embedded vocabulary or
schema bindings do not match the game.

#### Scenario: Weights attach a trained agent

- **WHEN** a client delivers the committed model bytes for a seat
- **THEN** the seat's decisions are made by the trained policy inside the
  engine, one per step, like any attached agent

#### Scenario: Trained without weights fails loudly

- **WHEN** `set_agent(player, "trained")` is called with no model delivered
- **THEN** the call fails with a diagnostic naming the missing model

#### Scenario: Mismatched model fails loudly

- **WHEN** model bytes whose embedded vocabulary or feature schema do not
  match the game's definitions are delivered
- **THEN** the load fails with a diagnostic naming the mismatch, before any
  decision is made

### Requirement: Deterministic trained-agent parity

The trained agent SHALL be deterministic for a given model and game inputs:
the same model, seed, and decision sequence produce the same choices and
result through the facade and the native runner.

#### Scenario: Facade parity for the trained agent

- **WHEN** the same seed and trained model drive the game through the
  facade and through a native driver
- **THEN** the choices and the final result agree

### Requirement: Trained weights are pinned and loadable in the browser

The trained inference weights SHALL be committed with their checkpoint
identity, SHALL load in wasm32 from in-memory bytes through burn-store, and
`lorcana-nn` SHALL stay wasm-clean under the repository's wasm gate.

#### Scenario: Weights are committed and identified

- **WHEN** the repository is checked out at any commit after promotion
- **THEN** the model bytes and their checkpoint identity are present at the
  committed path

#### Scenario: The wasm gate covers lorcana-nn

- **WHEN** the wasm-cleanliness gate runs
- **THEN** it includes lorcana-nn and passes
