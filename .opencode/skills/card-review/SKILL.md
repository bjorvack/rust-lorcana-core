---
name: Card Review
description: >
  Review encoded Lorcana cards: compare every encoded ability and effect in a
  card's RON definition against the printed ability text, verify trigger
  timing, selections, amounts, and bindings, run the validation gates, and fix
  or escalate mismatches. Use whenever the user asks to review a card, check a
  card against its text, audit card encoding fidelity, or when working through
  the Set 1 encoding backlog (e.g. "go over each card", "review rapunzel",
  "check the next card in triage").
---

# Card review: encoded abilities vs. printed text

Goal: prove that every encoded ability in `cards/<id>.ron` produces exactly
the behavior the printed text describes — no missing clauses, no invented
behavior, no silent reinterpretation.

Design invariants that bound every decision (from `docs/index.md`):

- Cards are data; behavior comes from the typed AST fields, never from the
  `text` field. The `text` field is the *specification* you review against.
- Never invent a normalized interpretation where printings or errata differ;
  record non-obvious interpretations in the coverage matrix instead.
- Unsupported behavior fails loudly; never encode a no-op.

## Inputs

- A card ID (`rapunzel-gifted-with-healing`) or file path. Without one, take
  the next card from `cargo run -q -p lorcana-cli -- triage` (smallest first).
- Sources for the printed text, in priority order:
  1. The card's own `text` fields (already reviewed content).
  2. `cards/sets/set-1-triage.md` — per-card clarifications and errata notes.
  3. `interpretation` entries in `cards/sets/set-1-coverage.ron` — recorded
     exceptions; an interpretation doubles as the audit allowlist.
- Lorcast / LorcanaJSON are research sources only, never authoritative.

## Procedure

1. **Read the definition.** `cards/<id>.ron`: stats, classifications,
   keywords, play options, and every ability with its `name`, `text`,
   trigger, condition timing, effect sequence, and usage policy.

2. **Decompose the printed text.** Split each ability's `text` into clauses.
   For each clause identify: trigger event and timing, who chooses (controller
   vs. opponent), the target query (zone, owner, filters, quantity — "up to N"
   vs. exactly N vs. "any number"), the effect and its amount, ordering
   ("then", "the rest"), bindings ("this way", "that much"), and duration.

3. **Map clause → AST.** Walk the encoded effect sequence in order and match
   every clause to exactly one encoded construct. Pay attention to:
   - Effect step indices: `ActualOutcome { effect: N }` counts steps from 0
     within the sequence; a binding read must reference an earlier step.
   - `UpTo(Fixed(n))` vs `Exactly(n)` vs `Fixed(n)` for "up to", "choose N",
     and plain amounts.
   - `Chooser::Controller` vs `Chooser::Opponent` (or owner) for "you choose"
     vs. "chosen by opponent".
   - Query owner `You`/`Any`/`Opponent` for "your", "another", "an opponent's".
   - Optional clauses ("you may") must be wrapped in an optional construct;
     mandatory clauses must not be.
   - Bindings: "for each 1 damage removed this way" reads the removal step's
     `AmountRemoved` outcome, not a fixed value.
   - Multi-clause abilities: every clause must appear; extra encoded behavior
     with no textual basis is a mismatch too.

4. **Run the gates.**
   ```sh
   cargo run -q -p lorcana-cli -- validate <id>
   cargo test -p lorcana-cards --test set_one_behavior <id_slug>
   ```
   The full gate (`./scripts/check.sh`) runs before declaring the card done.

5. **Check the coverage matrix.** In `cards/sets/set-1-coverage.ron` the entry
   must have the right behavior family, an official reference, and `tests:`
   entries that name real, passing tests. Status meanings:
   - `Encoded` = mechanics data complete and covered by tests.
   - `Authored` = keyword data complete, behavior tests still outstanding.
   - `Pending` = abilities or effects not yet encoded.

6. **Verdict per ability.** One of:
   - **Match** — encoded AST reproduces the text; evidence: clause→construct
     mapping plus passing validation.
   - **Mismatch** — fix the RON data, re-run gates. Behavior bugs also need a
     regression test (write it first where practical).
   - **Interpretation needed** — the text is ambiguous or the errata differs;
     encode the chosen reading and record a non-empty `interpretation` in the
     coverage entry explaining why, citing the official wording.

7. **Update status** only when the verdict justifies it: flip to `Encoded`
   only if mechanics data is complete, every clause maps cleanly, and the
   named tests exist and pass.

## Authoring the missing behavior test

When the review finds no test exercises the card (the common case — verify
with the id-mention check: a test exercises a card only if the card's id
string appears in that test's function body):

1. Read the card file and quote its cost, inks, and effects verbatim.
2. Study the nearest family test in
   `crates/lorcana-cards/tests/set_one_behavior.rs` (grep the test named in
   the coverage entry or a same-family test) and copy its exact harness
   syntax: scenario setup, `begin_behavior`, `ChoiceScript`, `play_card`,
   `expect_*` assertions.
3. Append ONE test named `<card>_<behavior>` to the end of the file. Setup
   must pay the card's real cost from the inkwell; script every pending
   choice; assert the behavior (zone/state changes and the key
   `EventKind`), and never assert through a card id the test does not set up.
   Turn-timing rule (CR 5.1.1.11, CR 8.9.1): a newly played character enters
   play drying and CANNOT quest or challenge during the turn it was played —
   cross the turn boundary first (see
   `vanilla_representatives_play_and_resolve_across_the_turn_boundary` for
   the pattern) before questing. Never script a same-turn quest.
4. Run `cargo test -p lorcana-cards --test set_one_behavior <filter>`. Fix
   failures from the actual compiler output, max 6 rounds, each round
   changing code based on the real error. If still failing: `git checkout`
   the test file and report honestly.
5. Link the passing test in the card's coverage entry, then flip the status
   per step 7. A passing test that does not exercise the card counts as no
   test — the id-mention check is what separates coverage from bookkeeping.

## Evidence discipline

These rules exist because an unguided review run has been observed to loop on
multi-step tool use and to fabricate a plausible review of a card it never
read. Both failure modes look like output; neither survives these rules:

- **Verbatim or nothing.** Every claim in the report must be backed by a
  verbatim quote from a file actually read with a tool. Never write card
  text, stats, or AST structure from memory — the printed text is in the
  RON file, not in your training data. A review of a fictional card is the
  worst possible outcome; a recorded tool failure is acceptable.
- **One step at a time, no retries.** Follow the procedure steps in order
  with one tool call per step. If a step fails, record the failure in the
  report and move on. Never repeat a step that already failed the same way.
- **Run the gates, paste the output.** "Tests pass" without the actual test
  output is not evidence. Small honest gaps ("check.sh not run") beat big
  silent assumptions.

## Uncertainty protocol

When unsure, stop and say so — never guess. Record the card in the report's
**Unsure** section with the exact reason, change nothing for that card, and
move on to the next. Genuine unsure reasons include:

- a clause has no clean mapping to the typed vocabulary (no plausible
  `EffectExpr`/selection), or two mappings are equally defensible;
- the printed text needs an interpretation (errata ambiguity, "the rest",
  ordering) that is not already recorded in the coverage matrix;
- the behavior test keeps failing after the bounded rounds, or the failure
  looks like an engine gap rather than a test mistake;
- the card's data looks wrong against the text (stats, keywords) in a way
  only official sources can settle.

An unsure card is a handoff, not a failure: it is queued for a stronger
model with the reason attached. Forcing a mapping or a passing test is the
one unrecoverable mistake in this workflow.

## Bounded edits (destructive-write protection)

A review run once rewrote the 2195-line coverage matrix from partial memory,
wiping all 204 entries. These rules make that failure impossible to repeat:

- **Edit, never write.** Changes to shared files (coverage matrix, test
  file) are small `edit` operations anchored on unique context — for a
  matrix entry, the `id: "<card>"` line plus its `tests:` block. Never
  rewrite a whole file, never use a whole-file write on anything you did
  not fully read in this run.
- **A failed match is never widened.** If `oldString` is not found, do not
  grow the match window or fall back to rewriting the file. Re-read the
  exact lines and retry with tighter context, or mark the card Unsure.
- **Verify the blast radius after every shared-file edit.** After each
  matrix edit run
  `cargo test -p lorcana-cards --test set_one_catalog`; after each test-file
  edit run the full `set_one_behavior` suite. If the matrix loses entries
  or the suite breaks in code you did not write, restore immediately with
  `git checkout -- <file>` and record the incident in the report.

## Linting and formatting

Run the narrow tool first, the full gate only when declaring a card done.
The full gate is `./scripts/check.sh`, which runs, in order:

```sh
openspec validate --all --strict --no-interactive   # change/spec docs
cargo fmt --all -- --check                          # rustfmt on all crates
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run --quiet -p lorcana-cli -- fmt --check     # card-file layout gate
cargo test --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
```

Per-surface commands:

- **Card RON files** — `cargo run -q -p lorcana-cli -- fmt <file>` rewrites
  the canonical layout; `fmt --check` is the gate. `fmt` only touches
  top-level `cards/*.ron`: it refuses files with comments, never touches
  `cards/sets/*.ron` (hand-formatted, they carry provenance) and never
  touches test fixtures. After hand-editing a card file, run
  `fmt --check` on it; a diff means you edited in a non-canonical shape.
- **Single-card semantics** — `cargo run -q -p lorcana-cli -- validate <id>`
  (prints `no unencoded placeholders` when clean).
- **Test code (Rust)** — after writing a test:
  `cargo fmt --all` then
  `cargo clippy -p lorcana-cards --all-targets --all-features -- -D warnings`
  before running the test; clippy warnings are errors in the gate.
- **Coverage matrix edits** — `cargo test -p lorcana-cards --test
  set_one_catalog` re-checks entry shape, id matching, and references.
- **Before declaring any card or batch done** — the full
  `./scripts/check.sh` must pass; it aborts on the first failing stage, so
  reaching the rustdoc stage at the end means everything passed.

## Report format

```markdown
# Review: <id> (TFC <collector number>)

**Verdict:** Match | Mismatch (fixed) | Interpretation needed

| Clause (printed text)                  | Encoded as                              | Verdict |
| -------------------------------------- | --------------------------------------- | ------- |
| "When you play this character, ..."    | Triggered, ThisCardPlayed, AtTrigger    | Match   |
| "remove up to 3 damage from one of ..."| RemoveDamage UpTo(Fixed(3)) on selection| Match   |

**Gates:** validate: <result> · behavior tests: <result> · check.sh: <result>
**Coverage:** status <old> → <new>; family; tests verified: <list>
**Open items:** anything needing errata/official-text review (task 5.2)
```

Keep the clause table exhaustive — one row per printed clause, including
static lines like stat modifiers or keyword grants.
