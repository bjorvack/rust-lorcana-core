# Proposal

## Why

The ability triage (`triage --abilities`) classifies 40 pending Set 3/4
abilities as activated with no owning change — the single largest unowned
family. The templates refuse activated placeholders wholesale ("an
activation cost is never inferable from printed text alone"), but the
printed costs are structured (`⟳, Pay 1 ink — …`, `{E} — …`) and parse
deterministically.

## What Changes

- Activation-cost templates: the exert/paid-ink/none cost prefixes, mapped
  to the typed `Activated` ability shape.
- Effect clauses reuse the existing composed-clause vocabulary; a cost the
  vocabulary cannot express refuses, never guesses.
- The Sets 1/2 oracle gate: re-derive the committed activated encodings
  from the templates and require equality before applying to Sets 3/4.

## Capabilities

### Modified Capabilities

- `card-import`: the exact-match template catalog covers the recurring
  activation-cost prefixes.

## Impact

- `crates/lorcana-cli/src/draft_templates.rs`, `crates/lorcana-cli/src/draft_apply.rs`,
  docs/set-workflow.md.
