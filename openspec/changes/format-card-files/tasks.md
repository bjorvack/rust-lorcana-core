# Tasks

## 1. Formatter

- [x] 1.1 Add a shared pretty-print function with a pinned `PrettyConfig`, and verify formatting is idempotent on a fixture.
- [x] 1.2 Add `lorcana-cli fmt [--check]` for `cards/` only (never test fixtures) that refuses files containing comments, and verify `--check` exits non-zero on a compact fixture.
- [x] 1.3 Add a test that formatting leaves the loaded registry unchanged.

## 2. Apply

- [x] 2.1 Reformat `cards/*.ron` in a standalone commit and verify the registry is byte-for-byte equal in a loaded-value comparison.
- [x] 2.2 Decide whether `cards/sets/set-1-coverage.ron` and `set-1-drafts.ron` stay hand-formatted (they hold comments) and document the choice.

## 3. Gate and docs

- [x] 3.1 Add `lorcana-cli fmt --check` to `scripts/check.sh` and CI, and verify an unformatted card file fails the gate.
- [x] 3.2 Update `docs/testing.md` and `docs/set-01-scope.md`, then run `./scripts/check.sh` and resolve all failures.
