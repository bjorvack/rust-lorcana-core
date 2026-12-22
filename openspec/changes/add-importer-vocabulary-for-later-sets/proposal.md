# Proposal

## Why

The importer fails loudly on any unknown keyword, classification, or card kind. A first all-sets dry run will surface every such gap at once so they can be fixed in one pass instead of discovered per set.

## What Changes

- `scripts/fetch-set-snapshot.sh` for every released set; commit snapshots with hashes.
- `import-set --set N` (dry run) for every set; collect unknown keywords, classifications, kinds, and Shift wordings into one report.
- Add classifications additively; map any keyword whose engine support exists; leave the rest as a named blocker for the other changes here.
- `--write` all sets once the dry run is clean, producing catalogs, printings, and `Pending` coverage entries.

## Capabilities

### Modified Capabilities

- `card-import`: see the spec delta.

## Impact

Estimated: about a day once the snapshot hosts are reachable. Unblocks everything else.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
