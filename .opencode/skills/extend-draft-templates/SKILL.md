---
name: Extend Draft Templates
description: >
  Extend the card-text draft templates under oracle discipline: measure the
  unmatched wordings, extend only families with committed precedent, keep
  the parse oracle, round-trip harness, and Set 2 draft-coverage floor
  green, and record loud refusals for everything else. Use whenever the
  user says "extend the templates", "add a template for this wording",
  "teach draft to match X", "raise draft coverage", or names an
  `extend-draft-templates-*` OpenSpec change.
---

# Extend draft templates: oracle-gated grammar growth

Goal: grow the exact-match template grammar so more pending wordings encode
mechanically — while proving, on every change, that the grammar never claims
a match whose encoding differs from what a human committed.

Design invariants that bound every decision:

- Templates are offline authoring toolchain code. The engine never parses
  or renders card text at runtime; `text` remains display data and the
  typed AST is the behavior (docs/testing.md, "The card text grammar").
- A template match is a claim of identity with a committed hand encoding.
  Ungated templates are forbidden: no committed precedent, no pattern.
- Anything outside a pattern refuses loudly. A silent best-effort or lossy
  match is the one unrecoverable failure in this workflow.
- Cards are data: templates compose trigger prefixes and effect clauses
  with typed holes (numbers, classifications, names), never whole-card or
  card-ID special cases.

## Inputs

- The change directory, e.g.
  `openspec/changes/extend-draft-templates-statics/` (proposal names the
  families; tasks name the oracle and floor obligations).
- `crates/lorcana-cli/src/draft_templates.rs` — the read side: trigger
  prefixes, clause patterns, statics decomposition (condition/subject/
  modifier) in `compose_effect`'s callers.
- `crates/lorcana-cli/src/draft_apply.rs` — `draft`/`draft --apply`
  command plus the parse-oracle and round-trip gate tests.
- `crates/lorcana-cli/src/draft.rs` — `draft <id>` suggestions and the
  Set 2 draft-coverage floor test.
- `crates/lorcana-cli/src/grammar_render.rs` — the write side: renders the
  covered subset back to canonical printed text, refuses the rest with a
  typed `RenderError`. New template shapes usually need a render arm too,
  or the round-trip gate cannot cover them.
- docs/testing.md ("The card text grammar and its gates") and
  docs/set-workflow.md ("Static template families", "Song and action
  effect families") for the current covered/refused inventory.

## Procedure

1. **Measure first; never extend from intuition.**
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- draft --set N
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- triage --abilities --set N
   ```
   `draft --set N` reports matched counts and lists every unmatched
   wording; `triage --abilities` classifies each pending ability (template
   hit / grammar extension / primitive need / interpretation need). Work
   only on the grammar-extension class; primitive needs go to
   `add-engine-primitive`, interpretation needs to a human.

2. **Find committed precedent before writing any pattern.** Each new
   pattern must match at least one committed ability (the Set 1/2 hand
   encodings are the precedent corpus) whose committed encoding the parse
   oracle verifies equal to what the pattern produces. Grep the corpus for
   the wording and read the committed RON verbatim. If the corpus encodes
   the same wording two different ways, the wording refuses — that is a
   named regression test (step 4), not a pattern to guess between
   (precedents: Gaston/Sisu look-at shapes, Captain Hook vs Nick Wilde
   discard returns). If no committed card carries the wording at all (e.g.
   the sing static), it stays unimplemented however many pending cards
   want it.

3. **Extend the pattern conservatively.** In `draft_templates.rs`, add the
   family with typed holes only — numbers, classifications, names, kinds —
   at the granularity the precedent attests. Compose: trigger prefix +
   clause list, or the static condition/subject/modifier decomposition.
   Keep the normalizer (`normalize_text`: whitespace collapse, apostrophe
   folding) as the one canonical text shape both sides compare on. Where
   the corpus itself diverges in spelling but not meaning (e.g.
   `PrintedName` vs `AnyName` name filters), extend the oracle's canonical
   form in `draft_apply.rs` — never the pattern — and say so in the change.

4. **Pin every refusal with a named regression test.** Each wording family
   deliberately left unmatched gets a test naming the cards/wording and
   asserting refusal, next to the pattern that declines it. A future
   extension must knowingly retire that test; silent drift to "matched" is
   how ungated templates sneak in.

5. **Run the three gates that must stay green** (all in lorcana-cli):
   - **Parse oracle** — `the_parse_oracle_reproduces_the_committed_encodings`
     (`draft_apply.rs`): wherever the grammar claims a match on any
     committed ability or action effect, the produced encoding must equal
     the hand encoding in canonical form (inline selections expanded,
     bindings renamed positionally, self-references and signed amounts
     unified). A divergence fails naming the card and both shapes.
   - **Round-trip harness** —
     `rendered_shapes_round_trip_to_the_committed_encoding`
     (`draft_apply.rs`): every covered committed shape renders, normalizes,
     re-parses, and compares equal, with a minimum covered-shape floor
     keeping the gate from rotting to vacuous.
   - **Set 2 draft-coverage floor** —
     `set_two_placeholder_texts_draft_at_or_above_the_pinned_floor`
     (`draft.rs`): matched counts only grow. When an extension measurably
     raises coverage, raise the pinned floor to the new measured number in
     the same change (the statics extension moved it 87 → 88); never lower
     it to make a regression pass.

6. **Re-measure the target set.** `draft --set N` again: matched count up,
   every remaining unmatched wording accounted for by a triage class or a
   step-4 refusal test. Extending templates does not itself write card
   files or verify cards — application happens in `encode-set-batch`
   (`draft --apply` → Encoded; scenarios → Verified).

## Gates

```sh
scripts/docker-run.sh cargo test -p lorcana-cli draft_apply
scripts/docker-run.sh cargo test -p lorcana-cli set_two_placeholder
scripts/docker-run.sh ./scripts/check.sh
```

## Gotchas

- A pattern that matches a pending wording but no committed ability is
  ungated even if it looks obviously right. Precedent first, pattern second.
- The `draft` report prints each suggestion's canonical text beside its
  canonical RON — read both before applying anything; the applier's output
  is only as reviewed as that preview.
- Trigger-led placeholder texts must not draft as bare effects (the
  99-puppies lossy shape that once cost the Set 2 floor 101 → 87): exact
  triggered templates or an honest refusal.
- Update docs/set-workflow.md's covered/refused family lists in the same
  change; the doc is how the next agent knows what already refused loudly.
