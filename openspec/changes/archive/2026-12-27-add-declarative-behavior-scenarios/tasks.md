# Tasks

## 1. Scenario format

- [x] 1.1 Define the closed `Scenario`/`Setup`/`Choice`/`Act`/`Expect` RON schema with `deny_unknown_fields`.
- [x] 1.2 Reject empty-expectation scenarios at load; reject duplicate per-card scenarios; reject unrecognized file names.

## 2. Runner

- [x] 2.1 Execute each catalog scenario against the real `TurnMachine` via the shared behavior harness with scripted choices in offer order.
- [x] 2.2 Fail loudly on unscripted pending choices, unused scripted choices, and unmatched expectations.

## 3. Catalogs

- [x] 3.1 Land `cards/sets/set-3-behavior.ron` and `cards/sets/set-4-behavior.ron` with the first verified scenarios.
- [x] 3.2 Document the format in `docs/testing.md`.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
