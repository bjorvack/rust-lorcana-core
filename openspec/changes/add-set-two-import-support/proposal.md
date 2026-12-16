# Proposal

## Why

Set 2 (Rise of the Floodborn) is the next implementation set and its research snapshot is already pinned (`research/sets/set-2/`), but `import-set --set 2` refuses it today: the set's one new keyword (Resist) is unknown to the schema, the Shift import mapping is hardcoded to Set 1's same-name reminder shape while every Set 2 Shift instance carries an empty structured reminder, and two of the set's classifications (Knight, Seven Dwarfs) are missing from the known-classification registry. Set 1 is complete (204/204 Verified), so this is the cheapest point to clear the import path before the Set 2 content campaign starts.

## What Changes

- Add the Resist keyword as a typed, valued keyword instance (`Resist +N`): damage that would be dealt to the character is reduced by N per instance before counters are placed, reduced to zero meaning no damage; damage put or moved onto the character is unaffected (CR 8.8.1–8.8.3, verified against CR 2.3.0). Resist rides the existing keyword machinery: grants by effects (Magic Broom, Charge!, Mouse Armor, and Four Dozen Eggs grant it to other characters), duration-aware expiration, valued-instance stacking, reminder-text generation, and semantic validation (characters only, positive value).
- Extend the Shift import mapping to derive the target requirement from the snapshot's display text — same-name, classification-restricted, or unrestricted — instead of requiring a structured reminder field the research source leaves empty. The engine already supports all three requirement kinds, so this is importer-only.
- Add `Knight` and `Seven Dwarfs` to the known-classification registry, additively as its design anticipates.
- Contract the classification/unrestricted Shift target requirements as spec behavior so Set 2 exercises them under an explicit requirement. The Set 2 import itself (placeholder files, printings, coverage entries, manifest) is a later change.

## Capabilities

### New Capabilities

- `set-two-keywords`: The keyword behavior Set 2 adds to the engine — Resist's damage reduction and Shift's classification/unrestricted target requirements — plus Set 2 keyword coverage. Mirrors the per-set organization of `set-one-keywords`.

### Modified Capabilities

- `card-import`: Adds the requirement that a Shift keyword's target requirement is derived from the research display text, not from the structured source's reminder field.

## Impact

- `crates/lorcana-core`: `expression/keyword.rs` (Resist variant, keyword kind, valued stacking, reminder text); the damage-deal paths (challenge damage and effects that deal damage) reduce the dealt amount by the victim's effective Resist before counters are placed, floored at zero; damage put or moved onto the character is unaffected (CR 8.8.3); banishment provenance records keyword families and gains Resist; `schema.rs` known classifications.
- `crates/lorcana-cards`: semantic validation accepts Resist on characters and Resist inside keyword grants; reminder text generation covers Resist.
- `crates/lorcana-cli`: `import_set.rs` keyword mapping (Resist with its value; Shift requirement derivation from display text). Import write behavior is unchanged.
- No card data, printings, or research snapshots change in this change.
- The CR 2.3.0 Resist wording (8.8.1–8.8.3, with 1.9.2.1, 1.9.4.2, and 4.6.6.1) was verified during planning and is quoted in `design.md`.
