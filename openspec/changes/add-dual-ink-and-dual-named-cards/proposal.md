# Proposal

## Why

Later sets print cards with two inks and characters with two names (for example "A & B"). The schema already stores `inks` as a set but validation, legality, and name matching have never been exercised with more than one ink or with `also_named`.

## What Changes

- Validation, deck legality (every card ink must be in the deck inks), ink-based queries and "different ink types" counting accept multi-ink cards.
- `also_named` names match "named X" filters, Shift same-name targets, and Duo Shift counting while the card stays one character and one stack entry.
- Full name and copy limits derive from the printed name, never by parsing `&`.
- Importer maps the research sources' multi-color and dual-name fields.

## Capabilities

### Modified Capabilities

- `card-catalog`: see the spec delta.

## Impact

Everything dual-ink or dual-name in later sets. Estimated: small to medium; data model exists, mostly validation, queries, and importer.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
