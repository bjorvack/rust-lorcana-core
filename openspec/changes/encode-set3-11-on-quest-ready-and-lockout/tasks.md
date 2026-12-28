# Tasks

## 1. Encode

- [x] 1.1 Encode: `mama-odie-voice-of-wisdom`, `prince-john-phony-king`, `queen-of-hearts-wonderland-empress`, `scrooge-mcduck-uncle-moneybags`, `the-queen-mirror-seeker`, `ursula-sea-witch`. Template-applied where the triage report marks a hit; typed abilities otherwise.
- [x] 1.2 Record interpretation calls in the coverage entries.

## 2. Verify

- [x] 2.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only).
  - Confirmed 2026-12-28: all six scenarios present in `cards/sets/set-3-behavior.ron` (`Scenario(card: ...)` for each of the six card IDs; 30 scenarios in the file), listed as `scenario::<card-id>` in the regenerated `docs/set-3-status.md` "Done — verified" table.
- [x] 2.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.
  - Confirmed 2026-12-28 in `cards/sets/set-3-coverage.ron` (the machine-checked matrix the status doc projects): all six entries `status: Verified` with `tests: ["scenario::<card-id>"]`.

## 3. Gate

- [x] 3.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [x] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
  - Orchestrator gate 2026-12-28 on main (post set3-11 tick): openspec 101/101, fmt, clippy, card fmt, vocab `sha256 136653df…` up to date, all workspace suites green; only red is the known pre-existing stale-artifact pair `lorcana-nn trained_agent` VocabHash (`the_trained_agent_loads_and_decides_deterministically`, `two_trained_agents_drive_a_deterministic_episode`), untouched by this change.
