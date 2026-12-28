# Tasks

## 1. Vocabulary

- [ ] 1.1 Add player scoping to `StartOfTurn`/`EndOfTurn` (your turn, each opponent's turn, any turn); validate resolvable scopes.
- [ ] 1.2 Route "during an opponent's turn" window wordings onto the scoped triggers or the existing window flags.

## 2. Templates

- [ ] 2.1 Turn-boundary trigger templates: prefix + condition (exerted state, board-state thresholds, per-turn event counts and negated counts) + clause families from the existing vocabulary.
- [ ] 2.2 Triage classifier routes the prefixes to this family, out of the unowned bucket.

## 3. Verification

- [ ] 3.1 Tests per scenario; determinism of trigger ordering at the boundaries asserted; `scripts/docker-run.sh ./scripts/check.sh` green.
