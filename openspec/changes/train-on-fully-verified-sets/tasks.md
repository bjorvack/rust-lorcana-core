# Tasks

## 1. Filter

- [ ] 1.1 Seat only definitions of fully verified sets using the shared evidence evaluator from `enforce-per-set-verification`: every entry must be evidence-derived `Verified`; raw declared labels are insufficient, and sets with any observed `Pending`/`Encoded` entry are excluded wholesale. Print the seated set list (id + Verified count) at trainer startup.
- [ ] 1.2 Tests: a fully verified set seats; a set with one Pending entry is excluded entirely; an over-claimed matrix whose labels all say `Verified` but whose evidence derives Pending/Encoded is excluded; comment-only evidence does not qualify; the seated-set report names exactly the qualifying sets; no qualified set silently drops out (assert the known Sets 1–2 result against the committed matrices).

## 2. Spec and docs

- [x] 2.1 Author the `rl-training` delta (ADDED requirement: training seats only fully verified sets, named at startup) and drop `skip_specs` from this change.
- [ ] 2.2 Note the discipline in `docs/ai-arena.md`'s training-profile section.

## 3. Gate

- [ ] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
- [ ] 3.2 Confirm the promoted artifact's vocabulary hash against the filtered seated catalog; if it shifted, flag that the next promotion must retrain (do not promote inside this change).
