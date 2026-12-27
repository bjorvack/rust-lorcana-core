# Tasks

## 1. Encode

- [ ] 1.1 Encode: `gustav-the-giant-terror-of-the-kingdom`, `maui-whale`, `pluto-determined-defender`, `the-queens-castle-mirror-chamber`, `bernard-brand-new-agent`, `mr-smee-bumbling-mate`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [ ] 1.2 Record interpretation calls in the coverage entries.

## 2. Verify

- [ ] 2.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
- [ ] 2.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 3. Gate

- [ ] 3.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
