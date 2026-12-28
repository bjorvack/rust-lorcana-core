# Proposal

## Why

The all-sets probe (sets 5–14, `probe/report.md`) hit a data-shape gap:
`import-set --write` creates the definitions, the per-set printings
file, and the coverage matrix, but never the set manifest
(`cards/sets/set-N.ron`). The printings join pairs a printings file with
the manifest whose stem it carries, so the written catalog is unloadable
until a manifest is hand-authored — the probe measured 1051
`MissingPrinting` plus 6 `UnknownSetReference` diagnostics across six
freshly written sets before authoring them by hand. Two generated
artifacts need the same treatment: the quality gate's vocabulary fixture
drifted until `vocab --write` regenerated it, and the manifest's set
code is unverifiable for later sets (current vendor APIs disagree on
3-letter codes), so the importer should not guess one.

## What Changes

- `import-set --write` derives and writes the set manifest from the
  snapshot metadata (number, official name, release date), with
  `code: None` — the `SET<N>` matrix fallback stays, and a code is
  authored by hand only where one is verified.
- A manifest that already exists is reported, never modified (the
  never-rewrite-committed-data rule).
- The dry run reports a missing manifest as a finding so the gap is
  visible before any write.
- The vocabulary fixture refresh (`vocab --write`) is named as the
  follow-up step a written set requires, so the gate's generated
  artifacts are part of the workflow instead of a discovered failure.

## Capabilities

### Modified Capabilities

- `card-import`: the written catalog loads without hand-authored set
  manifests; see the spec delta.

## Impact

- `crates/lorcana-cli/src/import_set.rs` (manifest derivation and
  write), `docs/set-workflow.md` (Phase 2 write list).

Measured: 6 manifests hand-authored during the probe (sets 5, 6, 8, 9,
12, 14); without them the catalog refused to load with 1051
`MissingPrinting` + 6 `UnknownSetReference` diagnostics.
