# Tasks

## 1. Export command

- [x] 1.1 Add `export-catalog [--cards DIR] <out.json>` to `lorcana-cli`: load via `load_catalog`, sort definitions by id, write pretty JSON; a load failure exits non-zero naming the card and writes no file. Verify: unit tests assert byte-identical output across runs, ascending unique ids, and no file on failure.
- [x] 1.2 Add a round-trip test parsing the exported file back as `Vec<CardDefinition>` and comparing it with the registry's definitions. Verify: the Set 1 catalog round-trips.

## 2. Documentation and gates

- [x] 2.1 Document the command where the CLI commands are documented and note the `lorcana-web` consumer. Verify: the doc names the determinism contract.
- [x] 2.2 Honor declared inks in `lorcana-wasm::validate_deck` (SeatSpec.inks, defaulted; regression test first: a Ruby-only deck declared Ruby trips no ink-color diagnostic, declared Amber trips ink-color). Verify: the wasm-vs-native parity test passes and the pre-fix behavior fails it.
- [x] 2.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
