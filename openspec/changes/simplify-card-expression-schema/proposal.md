# Proposal

## Why

The card vocabulary is verbose and easy to get wrong. The same `CardQuery(zone: Play, owner: Any, card_type: Character)` appears 38 times and `owner: Opponent` characters 12 times. About 51 effects use `Sequence([Select(.. bind: "chosen"), Op(target: Binding("chosen"))])` for a single target. `guard` and `resolution_condition` repeat the same expression on 9 cards, and Anna repeats an entire Elsa query. Abilities carry no required name, so "LOVING HEART" exists only inside the free-text `text` string, which also mixes ability names, rules text and keyword reminder text. These are the conditions under which the Anna ownership error went unnoticed.

## What Changes

- **BREAKING** (schema version 2, with migration): add named reusable selectors (e.g. `AnyCharacter`, `OpposingCharacter`, `YourHand`) that expand to `CardQuery` values.
- Let single-target effects take an inline selection, as `DealDamage(target: Select(..))` already does, and reserve `bind` for multi-step cases.
- Let one triggered ability carry several independent triggers (`triggers: [ThisCardPlayed, CharacterQuested(..)]`), replacing the duplicated abilities on Jasmine – Queen of Agrabah, John Silver – Alien Pirate and Tamatoa – So Shiny!.
- Derive the Sing play option from `Action(song: true)` instead of repeating `PlayOption(kind: Sing, cost: None)` on all 12 songs, and generate the song reminder text.
- Replace paired `guard` and `resolution_condition` with one `condition` plus a timing mode (`AtTrigger`, `AtResolution`, `Intervening` for both).
- Require a typed `name` on every triggered, activated, static and replacement ability, and store `text` per ability.
- Generate keyword reminder text from typed keyword data instead of storing it.
- Add explicit placeholders for abilities and action effects that are not encoded yet (`Unencoded(name, kind, text)`), so a missing ability is data the validator and engine can see instead of an absence. Mickey Mouse – Wayward Sorcerer's missing CEASELESS WORKER was invisible because an absent ability looks the same as a card that has none.
- Provide a migration tool that rewrites version 1 files to version 2 with an equality gate on the loaded semantics.

## Capabilities

### New Capabilities

### Modified Capabilities
- `expression-language`: named selectors, inline single-target selection, single-condition timing modes.
- `card-catalog`: explicit unencoded-ability placeholders that are reported by validation and rejected at game setup, required ability names, per-ability display text, generated keyword reminder text, schema version 2 migration.

## Impact

- `crates/lorcana-core/src/expression/{values,effects,ability}.rs`, `schema.rs`.
- `crates/lorcana-cards/src/{semantic,validation,loader}.rs`, `crates/lorcana-cli`.
- All card files, `set-1-drafts.ron`, `scripts/set_one_templates.py` output.
- `docs/card-schema.md`, `docs/expression-semantics.md`, `docs/golden-expression-matrix.md`.
- Depends on `format-card-files` landing first so the migration diff is reviewable.
