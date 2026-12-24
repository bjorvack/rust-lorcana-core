# Later-set import dry run (sets 3–14)

Snapshots for sets 3–14 are pinned under `research/sets/` (each with a
`SOURCE.ron` SHA-256 hash). `lorcana-cli import-set --set N` aggregates
every vocabulary blocker and research-source disagreement across the whole
set into a single deterministic report naming each card and the OpenSpec
change that unblocks it. Nothing is written to `cards/` by a dry run, and
`--write` refuses any set that still has blockers.

Location cards stopped being blockers when `add-location-cards` landed the
runtime and the importer learned the `Location` mapping: locations import
with their version, move cost, willpower, and lore, a location without a
printed Lore part maps to lore 0 (CR 5.6.5.4), and their abilities import as
unencoded placeholders for template-assisted encoding. Sets 3, 5, 9, and 12
now have zero vocabulary blockers. The remaining 67 findings across sets
3–14 are:

| Blocker | Findings | Owning change |
| --- | --- | --- |
| Shift variants (`<Name> Shift`, alternative-cost `Shift`, non-self-name target) | 32 | `add-shift-variants` |
| Unknown keyword `Boost` | 32 | `add-boost-and-card-stacks` |
| Duplicate research entries with genuinely different wording | 3 | research data decision |

Per set:

| Blocker | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `add-shift-variants` | 0 | 6 | 0 | 1 | 2 | 0 | 0 | 0 | 0 | 0 | 22 | 1 | 32 |
| `add-boost-and-card-stacks` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 18 | 14 | 0 | 0 | 0 | 32 |
| research data | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 2 | 0 | 0 | 0 | 3 |
| **Findings** | 0 | 6 | 0 | 1 | 2 | 0 | 0 | 19 | 16 | 0 | 22 | 1 | 67 |

The 3 genuine duplicate disagreements are real printing wording differences
(`Next Stop, Olympus` "another character" vs "a character", `Anna - Soothing
Sister` "this card" vs "this character", `Colors of the Wind` "ink type" vs
"ink symbol"); they need a human decision on which printing is authoritative.

## Vocabulary and data-shape fixes in this change

- All 20 later-set classifications are in `KNOWN_CLASSIFICATIONS` (sorted,
  additive), and every keyword already typed in `Keyword` is mapped:
  `Sing Together N`, `Vanish`, `Alert`, `Adventurous`, `Ward`. Engine runtime
  hooks for these keywords are still pending `add-later-set-keywords`.
- Location kinds map to `CardKind::Location` now that the runtime exists:
  the snapshot's version, move cost, willpower, and lore fill the kind, a
  location without a printed Lore part maps to lore 0 (CR 5.6.5.4), and
  location abilities import as `Unencoded` placeholders awaiting
  template-assisted encoding.
- Dual-ink cards are read from Lorcast's `inks` array (preferred over the
  primary-only `ink` field) into `InkSet`, which already supports multiple
  inks.
- Official collector numbers with an alphabetic variant suffix (`3 4a`–`4e`,
  `1f`, `65f`, `125f` in sets 3 and 8) are parsed as a decimal prefix plus
  optional lowercase suffix, canonicalized as `{number:03}{suffix}`, and
  ordered by `(number, suffix)`. `PrintingEntry::collector_number` and
  `crosscheck`'s zero-stripped join need no schema change.
- Official-name overrides cover capitalization (`If It's Not Baroque`) and a
  research-source misspelling that changes the derived ID (`Russel` →
  `Russell` in set 14), keeping definition IDs aligned with LorcanaJSON.
- Lorcast `keywords: null` is read as no keywords; duplicate-entry comparison
  ignores line-wrap whitespace, parenthesized reminder text, and the unnamed
  "can ⟳ to sing this song for free" rule ability. Lorcast's keyword list is
  compared case-insensitively, accepts plain `shift` for any LorcanaJSON
  `<Name> Shift` variant, and ignores keywords only mentioned in ability
  names. Research sources are evidence, not authority: official English card
  text wins.

## Next steps

1. `add-shift-variants` (32 findings, concentrated in sets 13 and 4) and
   `add-boost-and-card-stacks` (32 findings in sets 10 and 11).
2. Resolve the 3 duplicate-wording decisions, then re-run `--write` for every
   set and use `add-later-set-keywords` for runtime hooks on already-typed
   keywords.
