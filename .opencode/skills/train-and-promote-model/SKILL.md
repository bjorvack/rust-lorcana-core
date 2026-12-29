---
name: Train and Promote Model
description: >
  Retrain and re-promote the RL play-policy model when the card catalog changes: diagnose a
  stale committed artifact, train a fresh policy against the current vocabulary, and promote
  `best/model.bpk` into `crates/lorcana-nn/assets/trained/`. Use whenever the `trained_agent`
  tests or the wasm parity test (`the_trained_agent_matches_the_native_runner`) fail with a
  `VocabHash` mismatch, when the user says "retrain the model", "re-promote the trained agent",
  "the trained model is stale", or after importing a set or changing encoding-relevant card data.
---

# Train and promote the RL play-policy model

Goal: replace the committed trained artifact with a policy trained against the *current* card
vocabulary, so `trained_agent` and the wasm parity tests load it again — by training, never by
editing weights or metadata by hand.

Design invariants that bound every decision:

- `docs/ai-arena.md` is the authoritative record (training profiles, gate record, "the trained
  model as a seat agent", promotion flow). Read its promotion flow before promoting.
- The artifact binds its vocabulary hash and feature-schema version (`artifact.rs`); `load_embedded`
  verifies both against the runtime and refuses loudly on mismatch. That refusal is the staleness
  signal this skill acts on.
- `runs/` is git-ignored and stays ignored. Only the promoted inference artifact (556 KB) is
  committed; optimizer state never leaves training.

## Inputs

- Failure output from `crates/lorcana-nn/tests/trained_agent.rs` (same root cause in the wasm
  parity test in `crates/lorcana-wasm/tests/parity.rs`).
- `crates/lorcana-nn/assets/trained/model.bpk` + manifest `trained.json` in the same directory.
- Committed vocabulary fixtures under `fixtures/vocab/` — the training binary loads these.
- `docs/ai-arena.md`: run profiles, gate records, promotion flow.

## Procedure

1. **Confirm staleness is the only failure.**
   ```sh
   scripts/docker-run.sh cargo test -p lorcana-nn --test trained_agent
   ```
   The signature is `VocabHash { artifact, expected }` naming two different hashes: the artifact
   was promoted against an older vocabulary. That proves staleness, not corruption — do not delete
   or hand-edit `model.bpk`. Any other failure (compile error, `FeatureSchema` mismatch, missing
   file) is a different bug: stop and report it instead of training over it.

2. **Make the vocabulary current first.** The artifact trains against the committed fixtures, so
   they must match the catalog before training starts:
   ```sh
   scripts/docker-run.sh cargo run -p lorcana-cli -- vocab --check
   ```
   If it reports drift, regenerate and re-check (`vocab --write`, then `--check` again). Note the
   printed `sha256` — the new artifact must bind it, and `trained.json` records it in step 5.
   Also confirm the training seats only fully verified sets (see the
   "Train only on fully verified sets" invariant). Derive that qualification
   from current card data and behavior evidence, not from `status:` labels or
   generated status docs alone: run `gaps --set N` for each imported set and
   require zero Pending and zero Encoded for every seated set. Sets 1 and 2
   qualify as of 2026-12-29; Set 3 must close before Set 4 can qualify.

3. **Train a fresh run.**
   ```sh
   scripts/docker-run.sh cargo run --release -p lorcana-nn --bin train -- --out runs/<run> --checkpoint-every 25 --max-minutes <budget>
   ```
   Pick a new `<run>` name and set `--max-minutes` explicitly. Operator facts:
   - The release build of the burn stack is a one-time ~6 min compile; do not mistake it for a hang.
   - Training runs ~30–50 s/iteration with 2 workers: budget ~1 min/iteration, rounded up
     (100 iterations ≈ 50–85 min plus evals, e.g. `--max-minutes 120`).
   - `--checkpoint-every 25` checkpoints and evaluates every 25 iterations (`eval-latest.json`); the
     SPRT promotion gate (`promote_best`) decides what enters `best/` — first eval promotes, later
     checkpoints must reach H1 against the incumbent or the incumbent stands.
   - The vs-heuristic gate needs ≥50% win rate (G2). The recorded full-batch gate reached 86% vs
     heuristic (peak 89% at iteration 1000; see `docs/ai-arena.md`). The smoke example's 10 iterations
     (`smoke-train.rs`, 37.5% vs heuristic, checkpoint to `/tmp`) is evidence-only — **not promotable**.
   - Runs are resumable: rerunning the same command resumes from `cursor.ron`. `--max-minutes`
     makes the binary exit cleanly, save its final checkpoint, evaluate, and promote its best.

4. **Resuming an old run: check the cursor's vocabulary first.** The cursor records the
   `vocab_sha256` it trained against, and resume refuses a mismatch loudly. If the catalog changed
   since that run (compare `runs/<old>/cursor.ron` with the `vocab --check` sha from step 2), start
   a **fresh** run in a new directory instead of resuming — never delete a cursor to force a resume.
   If the catalog is unchanged, rerunning the same command is the correct resume path.

5. **Promote the best checkpoint, per `docs/ai-arena.md`.**
   - Use only `runs/<run>/best/model.bpk` — the SPRT-promoted best, never the run's final checkpoint
     (the recorded long run had an instability episode near iteration 1500; best-retention preserved
     the peak policy). Copy it over the committed artifact:
     ```sh
     cp runs/<run>/best/model.bpk crates/lorcana-nn/assets/trained/model.bpk
     ```
   - Update `crates/lorcana-nn/assets/trained/trained.json` by small anchored edits:
     `checkpoint_identity` = new vocabulary sha (step 2), `iteration` = best checkpoint's iteration,
     `promoted_from` = `runs/<run>/best`, `promoted` = today's date, `eval` (win rates, games, gates)
     copied verbatim from the eval report that promoted that best.
   - Commit exactly `model.bpk` + `trained.json` (plus regenerated `fixtures/vocab/` if step 2
     changed them). `runs/` stays ignored; never force-add it or the optimizer state.

6. **Verify.** All three must be green:
   ```sh
   scripts/docker-run.sh cargo test -p lorcana-nn --test trained_agent
   scripts/docker-run.sh cargo test -p lorcana-wasm --test parity the_trained_agent_matches_the_native_runner
   scripts/docker-run.sh cargo run -p lorcana-cli -- vocab --check
   ```
   Then run the full gate: `scripts/docker-run.sh ./scripts/check.sh`. After a correct promotion
   the gate's only permitted red is nothing — promotion is what turns these tests green.

## Gotchas

- A genuinely stale artifact makes `trained_agent` + wasm parity red — this skill is the fix path.
  The full gate was green on 2026-12-29, including both suites; no current failure may be ignored
  as a known-red exception.
- **Train only on fully verified sets.** The training catalog seats only
  definitions from sets whose current card data and referenced behavior
  evidence derive every card as `Verified`; raw matrix labels and generated
  status docs are not sufficient. Sets 1 and 2 qualify on the 2026-12-29
  evidence audit, and Set 3 must close before Set 4 can qualify. A partially
  encoded set skews the policy toward whichever cards encoded first
  (vanillas before mechanics), so its cards stay out of training until the
  set completes. Until `train-on-fully-verified-sets` lands the filter, the
  operator applies it: run `gaps --set N` for each imported set, confirm the
  trainer's seated-set printout, and refuse any run that seats a set with
  Pending or Encoded cards.
- Only fully encoded definitions seat in training (`catalog.encoded_definitions()`); `Unencoded`
  placeholders are excluded, so coverage silently shrinks if encoding lags the import —
  which is why a partially encoded set is excluded wholesale rather than
  trained on its encoded subset.
- Never hand-edit `model.bpk`: weights are written only by the trainer's checkpoint path, which
  binds vocab hash + schema versions at save time (`artifact::save`).
- Never fake `trained.json` — the hash binding is the point. `load_embedded` verifies it, so a
  fabricated `checkpoint_identity` cannot redeem stale weights, only mask the mismatch.
- Docker-only cargo: no host Rust toolchain. Prefix every command with `scripts/docker-run.sh`.
- A `FeatureSchema` mismatch is not fixed by retraining: the encoding code changed shape and needs
  its own change first. Fresh-run init is not reproducible across processes; resume is exact.

## Report format

```markdown
**Staleness:** VocabHash artifact <old sha> ≠ expected <new sha>
**Vocabulary:** vocab --check <before> → <after>; fixtures regenerated: yes/no
**Run:** runs/<run>; best iteration <n> of <total>; --max-minutes <n>
**Best eval:** vs heuristic <n>% / <games> games; vs random <n>%; gates <...>
**Promoted:** model.bpk + trained.json (checkpoint_identity <sha>, iteration <n>)
**Verify:** trained_agent · wasm parity · vocab --check · check.sh — paste actual output
```

Paste actual test output; "tests pass" without it is not evidence.
