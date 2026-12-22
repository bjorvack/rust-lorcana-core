# Proposal

## Why

Shift is modeled with cost plus a same-name, classification, or unrestricted target requirement. Later sets add other costs and target rules; `docs/future-compatibility.md` lists them.

## What Changes

- Non-ink Shift costs (discard, banish, exert) through the existing cost expression.
- Universal Shift, Duo Shift (two underlying characters, dual-named counts once), Combo Shift, temporary Shift, and Shift onto non-characters.
- Combined Shift variants satisfy all conditions together (CR 8.10.9).
- Effects overriding valid Shift targets.
- Importer derives the variant from the research reminder text and fails loudly on an unknown one.

## Capabilities

### Modified Capabilities

- `expression-language`: see the spec delta.

## Impact

Estimated: medium; builds on the stack model above for Duo/temporary variants.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
