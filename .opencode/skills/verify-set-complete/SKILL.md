---
name: Verify Set Complete
description: >
  Close one Lorcana set only after every card is Verified by fresh behavior
  evidence, the coverage matrix passes integrity checks, pinned snapshot
  crosschecks have no error-level findings, status docs are regenerated, and
  the full gate is green. Use for "verify set N complete", "close set N",
  "finish set 3", or a `verify-setN-complete` OpenSpec change; not for an
  individual `encode-setN-*` batch.
---

# Verify one set complete

Goal: produce an auditable set-closure change without confusing declared
matrix labels with evidence, encoding a later set early, or weakening card
behavior to make completion pass.

## Sequencing and scope

- Work one set at a time. Sets 1–2 are complete; Set 3 is the current target
  and Set 4 remains queued until `verify-set-3-complete` closes. Apply the
  same ordering to every later set.
- This skill owns `verify-setN-complete`, not `encode-setN-*`. Use
  `encode-set-batch` until every card in the target set is verified, then
  return here. Model retraining/promotion belongs to
  `train-and-promote-model`, not to set closure.
- Read `AGENTS.md`, `docs/testing.md`, `docs/set-workflow.md`, the target
  set's coverage/status files, and the complete `verify-setN-complete`
  proposal/tasks/spec artifacts before acting.

## Inputs

- Target set number N and its `openspec/changes/verify-set-N-complete/` (the
  actual directory uses `verify-set-3-complete` / `verify-set-4-complete`).
- `cards/sets/set-N.ron`, `set-N-printings.ron`, `set-N-coverage.ron`, and
  `set-N-behavior.ron` when present.
- Every `encode-setN-*` batch and prerequisite scenario-runner change.
- The pinned snapshot under `research/sets/set-N/`.
- `enforce-per-set-verification`, which owns the generic matrix and
  completed-set gates. Do not invent a competing one-off checker.

## Procedure

1. **Prove this is the next set.** Confirm all earlier sets have their
   completion gates and all target-set batch/prerequisite changes are
   reviewed complete. Do not run Set 4 closure while Set 3 has open card or
   location-scenario work. Leave unrelated later-set imports and mechanics
   alone.

2. **Derive the real card status.**
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- gaps --set N
   ```
   Closure requires `0 Pending` and `0 Encoded` from current card data and
   evidence. If either is nonzero, stop and return the named cards to their
   owning batch. Never flip statuses wholesale, delete an `Unencoded`
   placeholder, cite a bystander card as evidence, or accept a comment-only
   definition-ID mention.

3. **Require generic matrix integrity before closure.** Every printed
   definition must have exactly one matrix entry, every evidence reference
   must resolve, and every declared status must equal fresh observed status.
   Run the shared checks delivered by `enforce-per-set-verification`. If that
   change has not landed yet, stop before registering another completed set;
   only Set 1 has full ordinary-gate enforcement today, and a green
   `gaps --set N` report alone does not prove matrix membership or every
   dangling reference.

4. **Check the pinned snapshot and imports.**
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- import-set --set N --check
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- crosscheck --set N
   ```
   `import-set --check` must report no missing ability. The default
   crosscheck must exit zero: identity, cost, ink, type-line,
   classification, rarity, and collector-number findings block closure.
   Reminder-text differences remain visible warnings and do not change the
   behavior-based meaning of `Verified`. An optional `--strict` run is a
   separate text-fidelity audit; record its findings as follow-up scope
   rather than hiding or silently allowlisting them.

5. **Register closure through the shared path.** After the generic change is
   in place, add N to its single completed-set registry and run its
   completed-set crosscheck mode. Do not add a bespoke Set-N copy of the old
   `set_one_catalog` reader or a second completed-set list in CI.

6. **Regenerate and inspect the projection.**
   ```sh
   python3 scripts/gen-set-status.py
   ```
   Inspect the actual diff: the target set must show 204/204 (or its
   manifest's expected inventory) Verified, zero Pending/Encoded, and no
   awaiting-test rows. Update `docs/index.md` only to reflect measured
   reality, including later sets still in progress.

7. **Run the complete gate with no exceptions.**
   ```sh
   scripts/docker-run.sh ./scripts/check.sh
   ```
   The 2026-12-29 baseline passed strict OpenSpec validation, formatting,
   Clippy, card/vocabulary checks, all workspace tests (including
   `trained_agent` and wasm parity), and rustdoc. No failure is known-red by
   default. Tick closure tasks only from output actually observed.

8. **Hand off, do not expand scope.** Report the closure evidence and leave
   archiving/committing to the requested workflow. After closure, the next
   set may become the encoding target. A training run still requires the
   model skill's separate staleness, vocabulary, evaluation, and promotion
   checks.

## Evidence report

```markdown
**Set:** N — <name>; predecessor closed: yes/no
**Card evidence:** gaps 0 Pending / 0 Encoded; generic matrix integrity <output>
**Snapshots:** import-set --check <output>; crosscheck <output>
**Strict text audit:** <warning count and follow-up, or not run>
**Projection:** docs/set-N-status.md regenerated; <Verified>/<expected>
**Gate:** scripts/docker-run.sh ./scripts/check.sh — <actual result>
**Unsure:** <anything not proven; never guess>
```

Paste command output or precise summaries with counts. A clean status page,
a checked task, or a subagent's assertion is not a substitute for running
the gates and reading the resulting diff.
