# Proposal

## Why

The importer wrote `Unencoded` ability texts from the research `effect`
field, which excludes the printed activation cost ("FOREST'S GIFT ⟳ —
Deal 1 damage…" imported as "Deal 1 damage…"). The cost is printed
official text the templates must see: without it, the 49 pending
activated placeholders cannot encode without guessing, and the triage
carried them as interpretation needs.

## What Changes

- The importer derives ability text from the full printed line minus its
  name (whitespace collapsed, glyphs braced), falling back to the bare
  `effect` field; re-imports can no longer drop the cost.
- A `repair-costs [--set N ...] [--check]` command recovers the cost
  prefix for existing pending placeholders, byte-exact: the stored text
  must equal the printed line's post-cost tail under the importer's own
  normalization, and a printed line with no activation cost rekindles the
  research-kind mislabel to `Static`.
- The draft suggestion path strips a printed activation-cost prefix
  before clause matching, so suggestions read the effect, not the cost.

## Capabilities

### Modified Capabilities

- `card-import`: ability text carries the printed activation cost; the
  repair command and its byte-exact gate.

## Impact

- `crates/lorcana-cli/src/import_set.rs`, `crates/lorcana-cli/src/repair_costs.rs`
  (new), `crates/lorcana-cli/src/draft.rs`, 49 pending card files.
