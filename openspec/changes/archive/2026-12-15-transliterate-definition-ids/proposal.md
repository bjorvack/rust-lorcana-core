# Proposal

## Why

`slug_from_full_name` (`crates/lorcana-core/src/schema.rs`) drops every character outside ASCII letters, digits and separators, so "Te Kā" becomes `te-k`. The two Te Kā cards are stored as `te-k-heartless` and `te-k-the-burning-one`, and `real_names.rs:163` pins that output. Dropping letters makes IDs hard to guess, and different names can collide (for example "Kā" and "K"). Later sets will add more accented names.

## What Changes

- **BREAKING** (definition IDs): transliterate non-ASCII letters to the most similar ASCII letters (`ā` → `a`, `é` → `e`, `ñ` → `n`, `æ` → `ae`, `ß` → `ss`, `ø` → `o`) instead of dropping them.
- Fail loudly on a non-ASCII letter with no mapping, instead of dropping it silently.
- Keep current handling of everything else: apostrophes (`'`, `’`) and `&` are dropped, and dashes and whitespace become hyphens.
- Rename `te-k-heartless` → `te-ka-heartless` and `te-k-the-burning-one` → `te-ka-the-burning-one`, with every reference updated.
- Make the Python `slug()` mirror the new rule until `add-set-import-command` retires it.

## Capabilities

### New Capabilities

### Modified Capabilities
- `card-catalog`: adds a requirement for ASCII transliteration of definition IDs. Added as a new requirement, so it doesn't collide with `extract-printings`, which modifies "File organization and naming".

## Impact

- `crates/lorcana-core/src/schema.rs` (`slug_from_full_name` and its tests), `crates/lorcana-cards/tests/real_names.rs`.
- `cards/te-k-*.ron` (renamed), `cards/sets/set-1-coverage.ron`, `set-1-drafts.ron`, `set-1-triage.md`, any test that refers to the IDs.
- `scripts/generate-set-one-catalog.py` (`slug`), `docs/card-schema.md`.
- Sequencing: small and independent. Land it before `format-card-files` and `add-set-import-command` so they only ever see the new IDs.
