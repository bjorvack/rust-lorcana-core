# Proposal

## Why

The ability triage (`triage --abilities`) classifies 6 pending Set 3/4
abilities as modal with no owning change. The templates refuse modal
wordings because composing the modes as a sequence would silently resolve
all of them — but the AST has a typed `ChooseOne`/`ChooseModes` shape, and
the printed bullets parse deterministically.

## What Changes

- A precedent-first pass: the five pending mode-header cards (set 3
  mauis-fish-hook SHAPESHIFT, simba-fighting-prince STEP DOWN OR FIGHT;
  set 4 camilo-madrigal-prankster MANY FORMS, make-the-potion, the-plank
  WALK!) are encoded through the proposed-encoding contract's authored
  path, creating the committed encodings the oracle needs (folded in
  2026-12-29; previously an unowned hand pass).
- Modal templates: "Choose one:" and "Choose up to N:" headers with
  bullet-mode clauses, synthesized as `ChooseOne`/`ChooseModes` over the
  composed mode effects; each mode composes through the existing clause
  vocabulary.
- A mode whose clauses do not fully match refuses the whole ability, never
  the mode alone.
- The oracle gate: re-derive the committed modal encodings (Sets 1/2
  natural-language shapes plus the task-1.0 mode-header encodings) and
  require equality before applying to Sets 3/4.

## Capabilities

### Modified Capabilities

- `card-import`: the exact-match template catalog covers the modal headers
  with fully matching modes.

## Impact

- `crates/lorcana-cli/src/draft_templates.rs`, `crates/lorcana-cli/src/draft_apply.rs`,
  docs/set-workflow.md.
