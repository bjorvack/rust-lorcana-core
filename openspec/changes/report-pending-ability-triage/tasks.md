# Tasks

## 1. Report

- [ ] 1.1 Walk configured sets; classify each Unencoded ability against the template vocabulary and the primitive registry (trigger families, effect clauses, location, permission, once-per-turn, hand-inkability, deck limits).
- [ ] 1.2 Emit stable text plus a machine-readable mode; name the owning OpenSpec change for primitive needs.

## 2. Queue sync

- [ ] 2.1 Regenerate the batch membership table in `docs/set-expansion-plan.md` from the report; confirm or discard the primitive candidate changes (add-location-move-primitives, add-location-condition-primitives, add-hand-inkability-modifier, add-damage-removal-prevention, add-opponent-choice-effects, add-once-per-turn-trigger-gate, add-deck-construction-copy-limits).

## 3. Gate

- [ ] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
