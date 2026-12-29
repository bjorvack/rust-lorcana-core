# Tasks

## 1. Evidence and closure

- [ ] 1.1 Confirm Set 3 has closed and `enforce-per-set-verification`, the location scenario runner, and every Set 4 batch have landed; run `gaps --set 4` and the generic matrix-integrity checks, requiring zero Pending, zero Encoded, exact membership, and no dangling evidence.
- [ ] 1.2 Run `import-set --set 4 --check` and `crosscheck --set 4`, resolving the `we-dont-talk-about-bruno` identity finding before registering Set 4 after Set 3 in the shared completed-set list; verify the generic completed-set test and crosscheck include both sets.

## 2. Docs and gates

- [ ] 2.1 Regenerate `docs/set-4-status.md`, update `docs/index.md`, confirm `vocab --check` and the completed-set crosscheck pass, and record any reminder-text warnings as separate strict-audit follow-up rather than hiding them.
- [ ] 2.2 Run `scripts/docker-run.sh ./scripts/check.sh` green with no known-red exception and confirm Set 3's completion gate remains green.
