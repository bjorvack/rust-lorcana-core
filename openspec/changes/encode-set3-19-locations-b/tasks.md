# Tasks

## 1. Prerequisites

- [ ] 1.1 Confirm `extend-scenario-runner-for-locations` has landed; otherwise stop this batch.
- [ ] 1.2 Confirm `add-location-move-primitives` has landed; otherwise stop this batch.

## 2. Encode

- [ ] 2.1 Encode: `jim-hawkins-space-traveler`, `magic-carpet-flying-rug`, `map-of-treasure-planet`, `moana-born-leader`, `rls-legacy-solar-galleon`, `shenzi-hyena-pack-leader`, `the-sorcerers-tower-wondrous-workspace`, `wildcats-wrench`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [ ] 2.2 Record interpretation calls in the coverage entries.

## 3. Verify

- [ ] 3.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 3.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 4. Gate

- [ ] 4.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
