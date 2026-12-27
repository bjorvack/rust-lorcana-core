# Tasks

## 1. Encode

- [ ] 1.1 Encode: `and-then-along-came-zeus`, `i-will-find-my-way`, `ive-got-a-dream`, `the-bare-necessities`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [ ] 1.2 Record interpretation calls in the coverage entries.

## 2. Extras

- [ ] 2.1 `the-bare-necessities` needs `add-opponent-choice-effects` (reveal-and-pick).

## 3. Verify

- [ ] 3.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 3.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 4. Gate

- [ ] 4.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
