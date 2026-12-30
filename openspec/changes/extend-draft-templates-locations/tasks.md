# Tasks

## 1. Templates

- [x] 1.1 Add exact-match templates for: arrival triggers (lore when a character moves here); "whenever a character quests while here"; move-cost reduction; while-here statics.
  Landed 2026-12-30 (69be260): while-here statics and the
  quests/banished/challenged-and-banished while-here trigger arms are in;
  set-3 exact matches 0→8. Arrival triggers and move-cost reductions
  REFUSE by precedent-first discipline — they need location primitives
  that do not exist yet (static move-cost variant, self-move trigger,
  destination-lore reference); named, regression-tested refusals. The
  correct pattern for the lossy charge match (double valued-keyword
  grant as `Sequence[Select, GrantKeyword(Challenger(2)),
  GrantKeyword(Resist(2))]`, charge as precedent) is recorded as a
  follow-up that restores the set-2 floor to 89+.
- [x] 1.2 Composing stays trigger-prefix + clause list with typed holes for numbers, classifications, and names; anything unmatched stays Unencoded.

## 2. Oracle gate

- [x] 2.1 Re-derive the Sets 1 and 2 encodings from the extended template vocabulary and require equality with the committed hand encodings before applying to Sets 3/4. Also require the encoded Set 3 locations (agrabah-marketplace family) to re-derive unchanged.
  The set-3 clause is a named two-way pin
  (`the_set_three_location_precedents_rederive_unchanged`) over the 5
  encoded locations — the generic oracle skips unclaimed shapes silently;
  this test requires the grammar to keep claiming them.

## 3. Apply

- [x] 3.1 Run `draft --apply --set 3`; applied output is Encoded, never Verified; unmatched cards stay Unencoded.
  Ran on main 2026-12-30: 7 cards / 8 abilities written, 7 coverage
  entries → Encoded, catalog re-validated clean. New op first-uses
  drifted the vocabulary fixture (2bfd6caa…); the RL artifact retrain
  follows per the train-and-promote-model skill.
- [ ] 3.2 After `verify-set-3-complete` closes, run `draft --apply --set 4` with the same evidence rules; do not apply Set 4 templates ahead of Set 3.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
  Green in the implementing worktree; on main the only reds after the
  apply were the vocabulary fixture (regenerated) and the stale RL
  artifact (retrain in progress) — both expected and owned by the
  recorded procedures.
