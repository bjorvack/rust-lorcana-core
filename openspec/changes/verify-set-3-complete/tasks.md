# Tasks

## 1. Evidence and closure

- [ ] 1.1 Confirm `enforce-per-set-verification`, the location scenario runner, and every Set 3 batch have landed; run `gaps --set 3` and the generic matrix-integrity checks, requiring zero Pending, zero Encoded, exact membership, and no dangling evidence.
- [ ] 1.2 Run `import-set --set 3 --check` and `crosscheck --set 3`, then register Set 3 in the shared completed-set list and verify the generic completed-set test and crosscheck both include it.

## 2. Docs and gates

- [ ] 2.1 Regenerate `docs/set-3-status.md`, update `docs/index.md`, confirm `vocab --check` and the completed-set crosscheck pass, and record any reminder-text warnings as separate strict-audit follow-up rather than hiding them.
- [ ] 2.2 Run `scripts/docker-run.sh ./scripts/check.sh` green with no known-red exception; do not start Set 4 batches or closure before this task and all Set 3 batch changes are complete.
