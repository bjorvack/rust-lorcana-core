# Proposal

## Why

The Python pipeline (`scripts/generate-set-one-catalog.py`, `set_one_templates.py`, `apply-set-one-drafts.py`, about 2.5k lines) is the only way to bootstrap a new set, and Set 2 will need it. In its current form it also:
- builds RON by string templates instead of the real serde types;
- fetches live third-party APIs, so results can't be reproduced;
- rewrites `set-1-coverage.ron` wholesale (`generate-set-one-catalog.py:410`), discarding hand-added data;
- lets `apply-set-one-drafts.py` paste wording-matched drafts straight into card files, which is how the Anna ownership error landed.

Moving it into `lorcana-cli` keeps the capability, makes the output valid by construction, and removes a second language from the toolchain.

## What Changes

- Add `lorcana-cli import-set` that reads a pinned local research snapshot and writes only unambiguous typed data: identity, names, inks, cost, inkable, kind statistics, classifications, song flag, keywords with values, and printings.
- Add a fetch step that downloads a snapshot into the repo and records its source URL, retrieval date and SHA-256, so imports are reproducible offline.
- Write an `Unencoded(name, kind, text)` placeholder for every non-keyword ability and action effect in the source, instead of leaving abilities empty, so a newly imported card is visibly incomplete.
- On re-import, compare the source's ability names with the encoded and placeholder names per card, and report any source ability that has neither as `missing-ability`. Run against today's Set 1 data, this flags Mickey Mouse – Wayward Sorcerer's CEASELESS WORKER.
- Default to dry-run; `--write` creates missing card files and printings entries, adds `Pending` matrix entries for new cards, and reports (never applies) differences against existing files.
- Keep ability drafting as an optional, output-only `lorcana-cli draft` command that prints suggestions built from real types and never edits card files.
- Retire the Python scripts once a parity test shows the CLI reproduces Set 1's typed fields.

## Capabilities

### New Capabilities
- `card-import`: reproducible, non-destructive import of new-set card data from pinned research snapshots.

### Modified Capabilities

## Impact

- `crates/lorcana-cli` (new subcommands; adds `serde_json` to the CLI crate only, no HTTP client).
- New pinned snapshot location `research/sets/set-N/`; `docs/references.md`, `docs/set-01-scope.md` (rename or generalise to a new-set workflow).
- Removes `scripts/generate-set-one-catalog.py`, `scripts/set_one_templates.py`, `scripts/apply-set-one-drafts.py`.
- Sequencing: after `format-card-files` (shared formatter), `simplify-card-expression-schema` and `extract-printings` (writes schema v2 and printings files), and alongside `consolidate-set-one-status`.
