# Later-set import dry run (sets 3–14)

Snapshots for sets 3–14 are pinned under `research/sets/`. A dry run of
`lorcana-cli import-set --set N` fails for every set; nothing was written to
`cards/`. Blockers found, with counts for sets 3–8. Sets 9–14 are tallied in the
second table below.

| Blocker | Count | Notes |
| --- | --- | --- |
| Card kind `Location` unsupported | 54 | Needs `add-location-cards` |
| Unknown keyword `Sing Together` | 12 | `add-later-set-keywords` |
| Unknown keyword `Vanish` | 4 | `add-later-set-keywords` |
| Unknown classifications `Hyena` (7), `Titan` (5), `Robot` (5) | 17 | Add to the classification list |
| `Shift` without printed value / `Universal Shift`, `Puppy Shift` variants | ~8 | `add-shift-variants` |
| Collector numbers with letters (`4a`, `65f`, ...) | 6 | Importer needs a rule for variant printings |
| Lorcast keyword list disagrees with LorcanaJSON | ~35 | Lorcast lists are often incomplete or lowercase; the cross-check is too strict |

## Importer changes in this change

- Lorcast `keywords: null` (sets 12–14) is read as no keywords.
- Duplicate-entry comparison ignores line-wrap whitespace (fixed sets 4–8).
- `map_snapshot` reports every failing card at once instead of the first.
- `Sing Together N` and `Vanish` are recognized keywords (typed `Keyword::SingTogether(u32)` and `Keyword::Vanish`). Only recognition and the data model exist; the multi-character singing payment and the Vanish trigger are not yet implemented in the engine (`add-later-set-keywords`).
- Duplicate-entry comparison also ignores parenthesized reminder text and the
  unnamed "can ⟳ to sing this song for free" rule ability that only some
  printings of a song carry. Remaining disagreements no longer abort the run:
  they are collected per card with the other errors.

## Sets 9–14 dry run (after the duplicate-comparison fix and the `Sing Together`/`Vanish` keywords)

Each count is one failing card line from `import-set --set N` (nothing written).

| Blocker | 9 | 10 | 11 | 12 | 13 | 14 | Total |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Unknown rarity `Epic` | 18 | 12 | 14 | 16 | 16 | 17 | 93 |
| Shift display text carries no printed reminder | 14 | 10 | 11 | 14 | 16 | 15 | 80 |
| Lorcast/LorcanaJSON keyword cross-check disagreement | 2 | 23 | 3 | 3 | 12 | 5 | 48 |
| Card kind `Location` unsupported | 6 | 9 | 7 | 8 | 7 | 8 | 45 |
| Unknown keyword `Boost` | 0 | 0 | 13 | 0 | 0 | 0 | 13 |
| Unknown rarity `Iconic` | 1 | 1 | 1 | 1 | 0 | 0 | 4 |
| Duplicate entries genuinely disagree on wording | 0 | 1 | 2 | 0 | 0 | 0 | 3 |
| No LorcanaJSON entry for a card with rules text | 0 | 0 | 0 | 0 | 0 | 1 | 1 |
| `Shift` keyword without a printed value | 0 | 0 | 0 | 0 | 0 | 1 | 1 |
| **Failing card lines** | 41 | 56 | 51 | 42 | 51 | 47 | 288 |

Notes:

- New blockers revealed once the duplicate error stopped masking them: rarities
  `Epic` and `Iconic`, the `Boost` keyword (set 11), and many Shift cards whose
  display text has no reminder.
- The keyword cross-check rows are mostly Lorcast omitting `Boost`, `Alert`, or
  a Shift variant that LorcanaJSON lists.
- The 3 genuine duplicate disagreements are real printing wording differences
  (`Next Stop, Olympus` "another character" vs "a character", `Anna - Soothing
  Sister` "this card" vs "this character", `Colors of the Wind` "ink type" vs
  "ink symbol"); they need a human decision on which printing is authoritative.

## Next small steps

1. Add `Epic` and `Iconic` rarities, then re-survey sets 9–14.
2. Add the three classifications.
3. Decide how the keyword cross-check should treat Lorcast omissions.
