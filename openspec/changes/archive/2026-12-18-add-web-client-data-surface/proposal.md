# Proposal

## Why

The web client (`lorcana-web`) consumes two engine surfaces at build time,
and both are incomplete for it:

- The card catalog: the client needs the committed catalog as the wasm
  facade's `Vec<CardDefinition>` JSON, exported from the pinned engine
  commit. No command produces that JSON (`show` prints human-readable
  summaries), so the client would have to parse RON or scrape CLI text —
  both duplicate the engine's schema outside the engine.
- Deck validation: `lorcana-wasm::validate_deck` drops the seats' declared
  inks (it builds `DeckList { inks: Vec::new() }`), so every non-exempt
  card trips the `ink-color` diagnostic and no real deck can validate
  client-side. This also breaks the wasm spec's parity promise that
  diagnostics equal the native result for the same inputs.

## What Changes

- Add `lorcana-cli export-catalog [--cards DIR] <out.json>` that loads the
  committed catalog the same way every other command does and writes all
  definitions as pretty JSON, sorted by definition id, byte-identical for
  identical input.
- Honor the seats' declared inks in `lorcana-wasm::validate_deck`: the
  seats JSON's `inks` field (already sent by every caller) reaches the
  `DeckList`, so validation matches native behavior.

## Capabilities

### New Capabilities

- `catalog-export`: deterministic JSON export of the committed card catalog
  for downstream clients.

### Modified Capabilities

- `engine-wasm`: deck validation honors the declared inks carried by the
  seats payload.

## Impact

- `crates/lorcana-cli` (one new command, reusing `load_catalog`; no new
  dependencies — `serde_json` is already a CLI dependency).
- `crates/lorcana-wasm` (`SeatSpec` gains a defaulted `inks` field;
  `validate_deck` passes it through — back-compatible for callers that
  omit it).
- Consumers: the `lorcana-web` build invokes the export from its engine
  sync script and validates its bundled decks client-side (tracked in that
  repository).
