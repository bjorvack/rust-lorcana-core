# Proposal

## Why

Template-assisted encoding matches whole printed texts against an exact-pattern
vocabulary. That converts the recurring shapes but cannot prove its own output:
nothing re-reads what the applier writes, the oracle only pins Sets 1 and 2
(Set 3's and 4's committed encodings are unpinned), and the renderer side of
the language does not exist — so "did the conversion guess right?" has no
mechanical answer. Card text is a controlled language (trigger prefix × clause
list with typed holes), which makes a closed, deterministic grammar possible.

## What Changes

- A shared normalizer for ability text: whitespace collapse and apostrophe
  folding, so the parser and the renderer see one canonical shape.
- A renderer for the grammar's covered subset (`Triggered` abilities and
  action-effect compositions): typed AST → canonical printed text. Anything
  outside the subset refuses with a typed `RenderError` — never a paraphrase.
- The round-trip gate: every committed ability that renders must re-parse to
  the same typed encoding (semantic equality after the oracle's canonical
  form), with the printed text carried through unchanged. The language the
  templates write is thereby provably the language the parser reads.
- The parse oracle widens from Sets 1–2 to every configured set: whenever the
  grammar claims a match on any committed ability, the produced encoding must
  equal the hand encoding. A Set 3/4 divergence is a finding, not noise.

The engine never parses text: the grammar lives in the CLI toolchain, produces
committed data, and the "no runtime text parsing" invariant is untouched.

## Capabilities

### Modified Capabilities

- `card-import`: the grammar's renderer, round-trip gate, and the
  catalog-wide parse oracle.

## Impact

- `crates/lorcana-cli/src/grammar_render.rs` (new: normalizer + renderer),
  `crates/lorcana-cli/src/main.rs` (module wiring),
  `crates/lorcana-cli/src/draft_apply.rs` (widened oracle + round-trip harness),
  `docs/testing.md` (the grammar and its gates).
- Untouched: `crates/lorcana-core/**`, `cards/**` — data and engine unchanged.
