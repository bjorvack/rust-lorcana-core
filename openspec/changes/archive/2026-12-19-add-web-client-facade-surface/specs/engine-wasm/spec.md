# Spec Delta

## ADDED Requirements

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
