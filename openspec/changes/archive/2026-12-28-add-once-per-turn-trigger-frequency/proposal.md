# Proposal

## Why

The all-sets probe (sets 5–14, `probe/report.md`) measures 19 triggered
abilities prefixed "Once during your turn, whenever …" (set 6 ×3, set 8
×4, set 9 ×2, set 12 ×4, set 14 ×6). The usage-limit primitive they need
("once per turn", counting only successful resolution) is already owned
by `add-modal-limited-and-floating-effects`; what is missing is the
trigger-side composition: a frequency qualifier on a triggered ability
that fires its trigger at most once per turn window even though the
underlying event repeats. Without it the prefix stays in the triage's
unowned bucket and the wording would silently re-trigger.

## What Changes

- A once-per-turn frequency qualifier on triggered abilities, counting
  successful resolutions per turn, composed with (not duplicating) the
  usage-limit machinery from `add-modal-limited-and-floating-effects`.
- A "Once during your turn" trigger template mapping to the qualifier.
- Triage routing for the prefix.

## Capabilities

### Modified Capabilities

- `expression-language`: the trigger frequency qualifier; see the spec
  delta.

## Impact

- `crates/lorcana-core/src/expression/ability.rs` (triggered-ability
  frequency), the trigger queue, `crates/lorcana-cli/src/
  draft_templates.rs` and `triage_abilities.rs`,
  `docs/expression-semantics.md`. Depends on
  `add-modal-limited-and-floating-effects` for the counting primitive.

Measured: 19 findings (set 6 ×3, set 8 ×4, set 9 ×2, set 12 ×4, set 14
×6).
