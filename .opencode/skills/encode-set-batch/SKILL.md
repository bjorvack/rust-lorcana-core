---
name: Encode Set Batch
description: >
  Convert a batch of pending Lorcana cards to Verified: apply the exact
  draft templates, propose and approve near-misses, hand-encode the
  remainder, add one declarative behavior scenario per card, flip the
  coverage matrix, regenerate the set status doc, and run the full gate.
  Use whenever the user says "encode the
  next batch", "work through encode-set3-01", "verify this batch", "convert
  these pending cards", or hands you an `encode-setN-*` OpenSpec batch.
  Closing a whole set belongs to `verify-set-complete`.
---

# Encode set batch: pending cards to Verified

Goal: every card named in one batch change ends mechanically encoded,
exercised by a real behavior test, flipped to `Verified` in the coverage
matrix, and reflected in the generated status doc — with no silent
interpretation and no card-specific engine code.

Design invariants that bound every decision (from `AGENTS.md`):

- Work one set at a time. Set 3 is the current target; do not apply Set 4
  batches until `verify-set-3-complete` has closed. A batch is not a set
  completion change.
- Cards are data; behavior comes from typed AST fields, never the `text`
  field and never a branch on a card ID or name in the engine.
- Unsupported behavior fails loudly; never reduce an ability to a no-op or
  leave an `Unencoded` placeholder behind a `Verified` claim.
- Official English card text and current errata win over research sources
  (Lorcast/LorcanaJSON) and over snapshot wording that disagrees with print.
- A test counts as evidence for a card only when its body mentions that
  card's quoted definition ID (docs/testing.md, "Set 1 status and gap
  evidence").

## Inputs

- The batch's OpenSpec change directory, e.g.
  `openspec/changes/encode-set3-01-actions-damage-and-heal/` — its proposal
  lists the card IDs (its authority on batch membership), its tasks list
  the encode/verify/gate steps.
- `cards/sets/set-N-coverage.ron` — per-card status, family, `reference`,
  `interpretation`, and `tests:` evidence. This matrix is the source of
  truth; `docs/set-N-status.md` is only a projection of it.
- `cards/sets/set-N-behavior.ron` — the declarative scenario file.
- Each named card's `cards/<id>.ron` definition (verbatim — never from
  memory).
- `docs/testing.md` ("Declarative behavior scenarios") and
  `docs/set-workflow.md` (Phase 3/4), read before starting.

## Procedure

1. **Measure, then run the templates first.** Nothing else first.
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- draft --set N
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- draft --apply --set N
   ```
   `draft --apply --set N` mechanically encodes every exact template hit
   across the set and refuses the rest loudly. Review its `git diff` as the
   review surface; applied cards move `Pending` → `Encoded`, never
   `Verified` — only referenced behavior tests verify a card.
   No host cargo exists on this machine; every cargo run goes through
   `scripts/docker-run.sh`.

2. **Propose near-misses; approve only after review.** For batch
   placeholders the apply run refused, run `draft --propose` (set or id):
   it emits one reviewable proposal per near-miss — the owning family,
   the typed holes it filled, the proposed encoding in canonical form,
   and the unconsumed remainder of the placeholder text — and writes
   nothing. A placeholder with no owning family, or a remainder the
   vocabulary cannot express, gets no proposal and the report names why.
   Review each proposal against the printed card text (card-review
   procedure: trigger, chooser, query, quantity, bindings, durations),
   then `draft --approve` the ones that hold. Approval is the gate: a
   tier-2 proposal is written only after explicit approval — never
   because it was emitted — and `--approve` re-validates before writing
   (registry validation plus unchanged placeholder text), refusing
   loudly on drift or a validation error. An approved write is
   `Encoded` with the assisted tier recorded, never `Verified`; evidence
   still comes from the scenario steps below.

3. **Hand-encode only the remainder.** For each batch card neither the
   apply run nor an approved proposal fully encoded, replace every
   `Unencoded` placeholder by hand
   with typed abilities/effects matching the printed text clause by clause
   (card-review procedure: trigger, chooser, query, quantity, bindings,
   durations). Shared primitives only — if a wording needs vocabulary the
   engine lacks, stop that card and escalate to `add-engine-primitive`
   rather than inventing a shape or a no-op. After editing a card file,
   run `fmt --check` on it (`cards/sets/*.ron` is hand-formatted and is
   never touched by `fmt`).

4. **Record interpretation calls, never silently.** Any reading that the
   printed text does not fully determine goes in the coverage entry's
   `interpretation` field, citing the official wording. An ambiguous card
   with no recorded interpretation is unfinished, however well it encodes.

5. **Write one scenario per card** in `cards/sets/set-N-behavior.ron`.
   The format is closed (docs/testing.md): a `Scenario` with `card`,
   `setup` (`InHand`/`InPlay`/`InDiscard`/`InDeck`/`Inkwell`/`Arrangement`/
   `ActivePlayer`/`Lore`), `choices` in offer order, `act`
   (`Play`/`Quest`/`Challenge`/`Activate`/`EndTurn`; statics need no act),
   and `expect` (`InZone`/`InPlay`/`ObjectState`/`Lore`/`Keyword`/
   `Characteristic`/`Event`). Rules that make it evidence, not bookkeeping:
   - `expect` must be nonempty — an empty scenario is rejected at load.
   - Unknown ops or fields fail to parse (fail-loud); never widen the
     vocabulary in `.ron` to make a card pass.
   - Use explicit `Some(...)` for `Option` fields, matching the catalog.
   - One scenario names only its own card under test; merely appearing in
     another scenario's setup earns no verification credit.
   Pay the card's real cost from arranged inkwell ink; a newly played
   character is drying and cannot quest/challenge the turn it was played —
   cross the turn boundary first.

6. **Shared Rust tests may stand in for scenarios** only when a scenario
   cannot express the behavior. Family tests belong in
   `crates/lorcana-cards/tests/set_<word>_behavior.rs` following the
   existing harness (`BehaviorScenario`, `ChoiceScript`, `begin_behavior`);
   deck-construction copy limits are deck-legality tests, not scenarios —
   they verify `deck_copy_limit` data through the legality seam and never
   get a `scenario::` entry (the card's *other* abilities may still need
   one). Either way the evidence test's body must mention the card ID.

7. **Flip coverage with small edits.** In `cards/sets/set-N-coverage.ron`,
   edit (never rewrite) the entry anchored on its unique `id:` line:
   `status: Verified` and `tests: ["scenario::<card-id>"]` (or the real
   `module::function` of the shared test). Verify the blast radius:
   ```sh
   scripts/docker-run.sh cargo test -p lorcana-cards --test behavior_scenarios
   scripts/docker-run.sh cargo test -p lorcana-cards --test set_three_behavior  # this set's shared-test file, if used
   ```
   Run `gaps --set N` and confirm the batch's cards no longer appear.
   Only Set 1 currently has full matrix membership/status enforcement in
   the ordinary test gate; Sets 2–4 require this explicit fresh-evidence
   check and dangling-reference review. Do not claim `cargo test` already
   validates their matrices. `enforce-per-set-verification` owns the
   generic gate; do not invent a one-off replacement in a card batch.

8. **Regenerate the status projection** (host python, no cargo):
   ```sh
   python3 scripts/gen-set-status.py
   ```

9. **Run the gate and tick the batch tasks** only on green output below.

## Gates

```sh
scripts/docker-run.sh cargo run -q -p lorcana-cli -- validate <id>       # per card
scripts/docker-run.sh cargo run -q -p lorcana-cli -- gaps --set N        # fresh set evidence
scripts/docker-run.sh cargo run -q -p lorcana-cli -- crosscheck --set N  # snapshot drift
scripts/docker-run.sh ./scripts/check.sh                                  # before declaring the batch done
```

Plus the step-7 scenario/shared-test runs. Paste actual output; "tests pass"
without it is not evidence. Error-level crosscheck findings block closure;
reminder-text differences remain warnings unless `--strict` is requested.

When every card in the set is Verified, stop here and hand closure to
`verify-set-complete`; do not mark `verify-set-N-complete` done from a batch.

## Gotchas

- Template-first is the order, not a shortcut around it: hand-encoding a
  wording a template already covers creates an encoding the parse oracle
  did not pin and invites divergence on the next template extension.
- A refused template match is information, not a failure to work around by
  loosening the pattern in this batch — pattern work belongs to
  `extend-draft-templates`, which requires committed precedent.
- The flywheel runs through the oracle only: an approved or authored
  encoding becomes template precedent when a later
  `extend-draft-templates` change re-derives it under the catalog-wide
  parse oracle — never by the approval itself. An approved proposal does
  not widen `draft --apply`; apply stays exact-match.
- A failed gate is a refusal to record, not a problem to force: when
  registry validation or a proposal's re-validation fails, the card
  stays (or returns) at its `Unencoded` placeholder with a diagnostic
  naming the card and the failed gate, and the batch record lists the
  failure. An `Unencoded` placeholder plus a recorded failure is a valid
  batch outcome; a forced or silently weakened encoding is not.
- Edit shared files (matrix, scenario file) with small anchored `edit`
  operations only; a failed anchor match is re-read and retried tightly,
  never widened into a whole-file rewrite.
- If a scenario cannot express the behavior and no shared-test seam fits,
  mark the card unsure with the reason in your report; do not force a
  vacuous scenario.
