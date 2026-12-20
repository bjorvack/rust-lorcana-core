# Spec Delta

## ADDED Requirements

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
