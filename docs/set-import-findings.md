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
now have zero vocabulary blockers; Set 4 joined them when `add-shift-variants`
implemented its discard-cost, ink-drop-removal, and either-name target shapes.
The remaining 61 findings across sets 3–14 are:

| Blocker | Findings | Owning change |
| --- | --- | --- |
| Shift variants (classification/universal/duo/combo/temporary/potato/named Shift) | 26 | `add-shift-variants` |
| Unknown keyword `Boost` | 32 | `add-boost-and-card-stacks` |
| Duplicate research entries with genuinely different wording | 3 | research data decision |

Per set:

| Blocker | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `add-shift-variants` | 0 | 0 | 0 | 1 | 2 | 0 | 0 | 0 | 0 | 0 | 22 | 1 | 26 |
| `add-boost-and-card-stacks` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 18 | 14 | 0 | 0 | 0 | 32 |
| research data | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 2 | 0 | 0 | 0 | 3 |
| **Findings** | 0 | 0 | 0 | 1 | 2 | 0 | 0 | 19 | 16 | 0 | 22 | 1 | 61 |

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

## Shift variants implemented in `add-shift-variants`

Set 4's six `Shift: Discard …` cards and `"named Flotsam or Jetsam"` target
(plus the `Shift Remove 2 ink drops` shape in Set 14) now map to typed
`CostExpr::Discard`/`RemoveCounters` and `ShiftTargetRequirement::Named`. The
generated keyword reminder is checked against the printed Shift line verbatim;
a qualifier like "non-character card", a Duo/Combo/Temporary wording, or a
reminder disagreement still records an `add-shift-variants` blocker naming the
card. `ShiftTargetRequirement::Named` matches a target's primary or
`also_named` name, so dual-named characters work with either-name targets.

Printings whose names differ only in punctuation (curly vs straight apostrophe,
as in `We Don’t Talk About Bruno`) are grouped into one definition before
writing, so `--write` never collides on the same derived ID.

A LorcanaJSON `errata` entry in the official `Card Text / Printed text /
Updated text` shape replaces stale Lorcast display text (Befuddle still
carries its pre-errata wording). The printed dual-name reminder (`This
character counts as being named both Flotsam and Jetsam.`) maps to
`also_named` instead of an ability placeholder — the same
generated-never-stored treatment as the sing reminder — so either-name
Shift targets work without hand edits.

## Next steps

1. `add-shift-variants`'s deferred shapes (26 findings, concentrated in set 13)
   need multi-target stacks and delayed triggers, plus the distinct keyword
   wordings; `add-boost-and-card-stacks` has 32 findings in sets 10 and 11.
2. Resolve the 3 duplicate-wording decisions, then re-run `--write` for every
   set and use `add-later-set-keywords` for runtime hooks on already-typed
   keywords.
