# Tasks

## 1. Prerequisites

- [ ] 1.1 Confirm `add-deck-construction-copy-limits` has landed; otherwise stop this batch.

## 2. Encode

- [ ] 2.1 Encode: `99-puppies`, `dalmatian-puppy-tail-wagger`, `mauis-fish-hook`, `morph-space-goo`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [ ] 2.2 Record interpretation calls in the coverage entries.

## 3. Extras

- [ ] 3.1 Deck-limit cards verify with a deck-legality test plus a scenario for their non-limit abilities.

## 4. Verify

- [ ] 4.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 4.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 5. Gate

- [ ] 5.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 5.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
