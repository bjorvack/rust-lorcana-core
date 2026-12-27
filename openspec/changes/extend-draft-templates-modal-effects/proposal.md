# Proposal

## Why

The ability triage (`triage --abilities`) classifies 6 pending Set 3/4
abilities as modal with no owning change. The templates refuse modal
wordings because composing the modes as a sequence would silently resolve
all of them — but the AST has a typed `ChooseOne`/`ChooseModes` shape, and
the printed bullets parse deterministically.

## What Changes

- Modal templates: "Choose one:" and "Choose up to N:" headers with
  bullet-mode clauses, synthesized as `ChooseOne`/`ChooseModes` over the
  composed mode effects; each mode composes through the existing clause
  vocabulary.
- A mode whose clauses do not fully match refuses the whole ability, never
  the mode alone.
- The Sets 1/2 oracle gate: re-derive the committed modal encodings and
  require equality before applying to Sets 3/4.

## Capabilities

### Modified Capabilities

- `card-import`: the exact-match template catalog covers the modal headers
  with fully matching modes.

## Impact

- `crates/lorcana-cli/src/draft_templates.rs`, `crates/lorcana-cli/src/draft_apply.rs`,
  docs/set-workflow.md.
