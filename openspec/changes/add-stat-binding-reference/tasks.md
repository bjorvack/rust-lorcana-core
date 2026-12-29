# Tasks

## 1. Implement

- [x] 1.1 Route `ValueExpr::Stat`'s non-`PaidWith` `Binding` reads through `resolve_value_reference` + the raw-characteristic read with the exactly-one rule (mirror the dynamic cost filter's resolution); `Source`/`ThisCard`/`PaidWith` paths untouched.
- [x] 1.2 Loud failures: empty/unpopulated binding and dissolved object produce typed errors (mirror `DamageOn`).

## 2. Tests

- [x] 2.1 One test per spec scenario: live read of a modified bound characteristic; loud failure on an unresolvable binding; existing `Source`/`ThisCard`/`PaidWith` reads pinned unchanged.

## 3. Card verification

- [x] 3.1 Land the prepared `scenario::lucky-dime` (chosen 3-lore Mufasa vs unchosen 2-lore Nala discriminates the reading; 3-ink headroom for the `{E}, 2 {I}` cost) in `cards/sets/set-3-behavior.ron`, replacing the withheld-scenario note.
- [x] 3.2 Flip `cards/sets/set-3-coverage.ron`'s lucky-dime entry to `Verified` with `scenario::lucky-dime` and the live-lore interpretation.
- [x] 3.3 `gaps --set 3` no longer lists Lucky Dime as Encoded; `coverage_matrix_diagnostics` fully green.

## 4. Docs and gate

- [x] 4.1 `docs/expression-semantics.md`: note that binding reads are live reads (contrast `PaidWith`'s last-known read).
- [x] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (orchestrator runs the close gate; agent runs the narrow suites).
