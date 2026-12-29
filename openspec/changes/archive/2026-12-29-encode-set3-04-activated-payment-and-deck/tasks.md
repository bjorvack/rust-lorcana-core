# Tasks

## 1. Encode

- [x] 1.1 Encode: `lucky-dime`, `lythos-rock-titan`, `magica-de-spell-thieving-sorceress`, `mickey-mouse-trumpeter`, `patch-intimidating-pup`, `pluto-friendly-pooch`, `pongo-determined-father`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [x] 1.2 Record interpretation calls in the coverage entries.

## 2. Verify

- [x] 2.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
- [x] 2.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 3. Gate

- [x] 3.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [x] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
