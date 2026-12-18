# catalog-export Specification

## Purpose

Deterministic JSON export of the committed card catalog for downstream
clients: the wasm facade's definition payload, byte-stable for a given
commit so consumers can hash-pin the data they build and ship against.


## Requirements

### Requirement: Deterministic JSON export of the committed catalog

`lorcana-cli export-catalog` SHALL write every committed card definition as
one pretty-printed JSON array sorted by definition id, byte-identical for
identical catalog input, shaped exactly as the wasm facade's definition
payload.

#### Scenario: Same catalog, same bytes

- **WHEN** the command runs twice against the same `cards/` directory
- **THEN** both output files are byte-identical and every definition id
  appears exactly once, in ascending order

#### Scenario: Facade-compatible payload

- **WHEN** the exported file is parsed as `Vec<CardDefinition>`
- **THEN** it deserializes without error and matches the committed
  definitions

### Requirement: Export fails loudly without writing

The command SHALL fail with the catalog loader's diagnostic when the
catalog cannot be loaded, and SHALL write no output file in that case.

#### Scenario: Broken catalog is reported

- **WHEN** a card file under `cards/` fails to load and the command runs
- **THEN** it exits non-zero naming the failing card and no output file is
  written
