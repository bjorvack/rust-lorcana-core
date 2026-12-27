# Tasks

## 1. Matrix assertions

- [ ] 1.1 Add a catalog test asserting Set 3 has 204 entries, all Verified with evidence.

## 2. Docs and gates

- [ ] 2.1 Regenerate `docs/set-3-status.md`; confirm `vocab --check` passes with the complete set.
- [ ] 2.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
