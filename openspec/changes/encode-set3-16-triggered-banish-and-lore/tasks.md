# Tasks

## 1. Encode

- [ ] 1.1 Encode: `lyle-tiberius-rourke-cunning-mercenary`, `maleficent-mistress-of-all-evil`, `maui-soaring-demigod`, `milo-thatch-king-of-atlantis`, `peter-pan-lost-boy-leader`, `pua-potbellied-buddy`, `rufus-orphanage-cat`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [ ] 1.2 Record interpretation calls in the coverage entries.

## 2. Extras

- [x] 2.1 Confirmed `peter-pan-lost-boy-leader` uses the once-per-turn frequency support landed by archived `add-once-per-turn-trigger-frequency` (`UsagePolicy::OncePerTurn`); no new gate change is required.

## 3. Verify

- [ ] 3.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 3.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 4. Gate

- [ ] 4.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
