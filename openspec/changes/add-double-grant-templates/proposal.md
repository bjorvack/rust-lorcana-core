# Proposal

## Why

Two mechanical completions of landed template work, both recorded during
the location-templates landing (2026-12-30):

- The set-2 exact-match floor dropped 89→88 because the old charge shape
  was **lossy** — a single-keyword grant silently dropping "Resist +2"
  from `Charge Now's` double valued-keyword grant ("gets +2 {S} and
  gains Challenger +2 and Resist +2" family). The refusal is correct and
  pinned; the correct pattern exists as committed precedent
  (`Sequence[Select, GrantKeyword(Challenger(2)), GrantKeyword(Resist(2))]`
  — charge's own encoding) and restores the floor to 89+.
- While-here triggers (`TriggerExpr::EventAtLocation`) are claimed by the
  grammar but have no `render_trigger` arm, so the location family falls
  out of round-trip coverage (skipped, not failed) after the apply —
  the round-trip gate stops meaning anything for exactly the shapes the
  location templates just made deterministic.

## What Changes

- Double valued-keyword grant template: "gets/gains KEYWORD(+N) and
  KEYWORD(+N)" composes as `Sequence[Select(bind), GrantKeyword,
  GrantKeyword]` over the committed charge encoding; oracle-gated with
  charge as the pin; named refusals stay for mismatched values.
- `render_trigger` gains the `EventAtLocation` arm so while-here
  triggered abilities render and re-parse (round-trip gate covers the
  location family; no spec-text change — the existing renderer
  requirement already claims the grammar's covered subset).

## Capabilities

### Modified Capabilities

- `card-import`: the exact-match template catalog covers double
  valued-keyword grants; the round-trip renderer covers location
  while-here triggers.

## Impact

- `crates/lorcana-cli/src/draft_templates.rs` (grant family),
  `crates/lorcana-cli/src/grammar_render.rs` (render arm + test),
  oracle tests. Sequenced after `extend-draft-templates-modal-effects`
  (same file surface); restores the set-2 floor to 89+.
