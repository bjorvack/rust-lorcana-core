# Proposal

## Why

Only ten keyword families exist. Later sets add keywords the importer rejects. Candidates seen in official rules and sets: Vanish, Sing Together, Boost (own change), and valued or conditional variants of existing keywords. The set snapshots decide the final list, so the first task is the dry-run import.

## What Changes

- Run the all-sets dry run and list every unknown keyword name and value shape.
- Per keyword: typed instance, grant/duration support, stacking, reminder-text generation, validation, and a hook table entry (selection, challenge legality, damage, end-turn, singing, play permission).
- Sing Together as a multi-character alternate payment with teammates-ready design.
- Vanish as a targeting-triggered banish through the existing trigger and event vocabulary.

## Capabilities

### Modified Capabilities

- `set-one-keywords`: see the spec delta.

## Impact

Estimated: small each; do after the dry run so only keywords that really occur are built.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
