# Tasks

## 1. Encode

- [ ] 1.1 Encode: `hans-noble-scoundrel`, `heihei-bumbling-rooster`, `hidden-inkcaster`, `jasmine-desert-warrior`, `julieta-madrigal-excellent-cook`, `megara-captivating-cynic`, `mrs-potts-enchanted-teapot`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [ ] 1.2 Record interpretation calls in the coverage entries.

## 2. Extras

- [ ] 2.1 `hidden-inkcaster` needs `add-hand-inkability-modifier`.

## 3. Verify

- [ ] 3.1 Add one declarative scenario per card to `cards/sets/set-4-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 3.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 4. Gate

- [ ] 4.1 Regenerate `docs/set-4-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
