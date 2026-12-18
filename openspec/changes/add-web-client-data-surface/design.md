# Design

## Context

`lorcana-cli` already owns catalog loading (`load_catalog` builds the
registry from `cards/*.ron`, manifests, and printings) and every command
shares it. The wasm facade's JSON surface (`Vec<CardDefinition>`) is the
client contract; serde derives make the registry's definitions directly
serializable to it.

## Decisions

### D1 — Export through the shared catalog loader, sorted by definition id

`export-catalog` calls `load_catalog(cards_dir)` and serializes
`registry.definitions()`, explicitly sorted by definition id, with
`serde_json::to_string_pretty`.

- *Why sorting*: the registry's iteration order is an implementation
  detail; an explicit sort makes the output byte-stable across builds from
  the same commit, which the client's hash gate depends on.
- *Why pretty JSON*: the file is committed by downstream builds and read
  by humans in reviews; size is irrelevant at catalog scale.

### D2 — One file, no provenance in the payload

The command writes a bare JSON array — exactly what the facade parses. Pin
provenance (commit, hash) is recorded by the consumer alongside the file,
not embedded in it, so the payload stays a pure `Vec<CardDefinition>`.

### D3 — Declared inks flow through wasm deck validation

`SeatSpec` gains a serde-defaulted `inks` field and `validate_deck` passes
it into the `DeckList`, replacing the hard-coded empty declaration.

- *Why*: the seats payload already carried `inks` (every caller sends it);
  dropping it made every non-exempt card trip `ink-color`, so no real deck
  could validate client-side and the wasm-vs-native parity promise broke.
- *Back-compatibility*: omitted `inks` defaults to empty — the pre-fix
  behavior — so existing callers keep working.

## Risks / Trade-offs

- [Catalog load errors (unencoded placeholders, malformed RON)] →
  `load_catalog` already fails with a diagnostic naming the card; the
  command propagates it and writes nothing.

## Migration Plan

Additive command; no existing behavior changes.

## Open Questions
