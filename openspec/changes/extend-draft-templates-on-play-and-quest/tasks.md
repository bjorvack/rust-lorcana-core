# Tasks

## 1. Templates

- [x] 1.1 Add exact-match templates for: "When you play this character" + one clause (draw, discard, deal damage, banish, stat modifier, deck-view, bounce, lore); "Whenever this character quests" + one clause (draw, lore, ready, exert + lockout, stat modifier).
  - [x] paythen-pattern (chernabogs-followers) and shuffle-then-draw-pattern (genie) integrated, alongside the named-pair quest condition (huey), the activated reveal-and-take with cost filter (lucky GOOD AS NEW), and the cost-lore If-guard (magica)
  - [x] audrey-ramirez-the-engineer's "ready one of your items" remains outside this template family; archived `encode-set3-10-on-quest-lore-and-draw` later hand-encoded it and its `scenario::audrey-ramirez-the-engineer` evidence is Verified, so no placeholder remains
- [ ] 1.2 Refresh the stale Audrey refusal paragraph in `docs/set-workflow.md` to distinguish the intentional template refusal from the later hand encoding, and verify the documented card status against `gaps --set 3`.
- [ ] 1.3 Composing stays trigger-prefix + clause list with typed holes for numbers, classifications, and names; anything unmatched stays Unencoded.

## 2. Oracle gate

- [x] 2.1 Re-derive the Sets 1 and 2 encodings from the extended template vocabulary and require equality with the committed hand encodings before applying to Sets 3/4.
  - The oracle test re-derives every committed encoding with the extended vocabulary (green); five precedent-named regression tests (chernabogs-followers, genie, huey, lucky GOOD AS NEW, magica) re-derive the on-play/quest shapes byte-for-byte, each with a named refusal test for the family's near-miss wordings.

## 3. Apply

- [ ] 3.1 Run `draft --apply --set 3`; applied output is Encoded, never Verified; unmatched cards stay Unencoded.
- [ ] 3.2 After `verify-set-3-complete` closes, run `draft --apply --set 4` with the same evidence rules; do not apply Set 4 templates ahead of Set 3.

## 4. Gate

- [ ] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
