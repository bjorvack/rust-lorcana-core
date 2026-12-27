# Tasks

## 1. Encode

- [ ] 1.1 Encode: `camilo-madrigal-prankster`, `casa-madrigal-casita`, `flynn-rider-frenemy`, `vision-slab`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [ ] 1.2 Record interpretation calls in the coverage entries.

## 2. Extras

- [ ] 2.1 `vision-slab` needs `add-damage-removal-prevention` (its removal refusal) — encode the draw/lore parts regardless.

## 3. Verify

- [ ] 3.1 Add one declarative scenario per card to `cards/sets/set-4-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 3.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 4. Gate

- [ ] 4.1 Regenerate `docs/set-4-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
