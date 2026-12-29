# Tasks

## 1. Encode

- [x] 1.1 Encode: `divebomb`, `olympus-would-be-that-way`, `on-your-feet-now`, `voyage`. Template-applied where the triage report marks a hit; typed abilities otherwise. (No template hits for any of the four; all hand-encoded. divebomb needed the `BanishBound` cost primitive (add-banish-bound-cost) plus the PayThen binding-collection validator fix; olympus needed the `InChallengeWith` predicate (add-challenge-defender-condition).)
- [x] 1.2 Record interpretation calls in the coverage entries. (voyage: destination scope, CR 4.7.1. divebomb: resolution-cost reading + unpayable-cost skip, CR 6.1.5.1/6.7.7. olympus/on-your-feet-now: printed wording determinate, none recorded.)

## 2. Extras

- [x] 2.1 `divebomb` banishes a Reckless character as a cost; `voyage`/`on-your-feet-now` are location-aware (add-location-move-primitives). (divebomb: `PayThen` + `BanishBound` bound cost. voyage: `MoveToLocation` free move — the location-aware card. on-your-feet-now has no location behavior; its clause is the CanQuest turn restriction — treated as a task-list typo.)

## 3. Verify

- [x] 3.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only). (Plus one shared Rust test: on-your-feet-now's rejected-quest seam the scenario DSL cannot express, `set_three_behavior::on_your_feet_now_readies_damages_and_bars_questing_for_the_turn`.)
- [x] 3.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence.

## 4. Gate

- [x] 4.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [ ] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build). (Pending the trained-model re-promotion for the regenerated vocabulary: `trained_agent`/wasm parity are the only known reds, VocabHash-stale by design until the retrain lands.)
