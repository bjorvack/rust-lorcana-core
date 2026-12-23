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
| `Shift` without printed value / `Universal Shift`, `Puppy Shift` variants | ~8 (set 6 gains 1 "named A or B" duo) | `add-shift-variants` |
| Collector numbers with letters (`4a`, `65f`, ...) | 6 | Importer needs a rule for variant printings |
| Lorcast keyword list disagrees with LorcanaJSON | 29 → 0 | Fixed by the relaxed cross-check below |

## Importer changes in this change

- Lorcast `keywords: null` (sets 12–14) is read as no keywords.
- Duplicate-entry comparison ignores line-wrap whitespace (fixed sets 4–8).
- `map_snapshot` reports every failing card at once instead of the first.
- `Alert` and `Adventurous` are recognized keywords with the same scope.
- `Sing Together N` and `Vanish` are recognized keywords (typed `Keyword::SingTogether(u32)` and `Keyword::Vanish`). Only recognition and the data model exist; the multi-character singing payment and the Vanish trigger are not yet implemented in the engine (`add-later-set-keywords`).
- Duplicate-entry comparison also ignores parenthesized reminder text and the
  unnamed "can ⟳ to sing this song for free" rule ability that only some
  printings of a song carry. Remaining disagreements no longer abort the run:
  they are collected per card with the other errors.

## Sets 9–14 dry run (after the Shift reminder fix)

Each count is one failing card line from `import-set --set N` (nothing written).

| Blocker | 9 | 10 | 11 | 12 | 13 | 14 | Total |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Shift display text carries no printed reminder | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Shift reminder names a different target ("named A or B"; a variant) | 0 | 0 | 0 | 0 | 12 | 0 | 12 |
| Unknown Shift variant keyword (`Combo`, `Duo`, `Temporary`, `Madrigal`, `Floodborn`, `Potato`, ...) | 0 | 0 | 0 | 0 | 10 | 0 | 10 |
| `Shift` keyword without a printed value (`Shift Remove 2 ink drops`) | 0 | 0 | 0 | 0 | 0 | 1 | 1 |
| Card kind `Location` unsupported | 6 | 9 | 7 | 8 | 7 | 8 | 45 |
| Unknown keyword `Boost` | 0 | 18 | 13 | 0 | 0 | 0 | 31 |
| Unknown keyword `Alert` (now recognized) | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Unknown keyword `Adventurous` (now recognized) | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Duplicate entries genuinely disagree on wording | 0 | 1 | 2 | 0 | 0 | 0 | 3 |
| No LorcanaJSON entry for a card with rules text | 0 | 0 | 0 | 0 | 0 | 1 | 1 |
| **Failing card lines** | 6 | 28 | 22 | 8 | 29 | 10 | 103 |

Notes:

- The 80 "Shift display text carries no printed reminder" lines were two
  importer gaps, now fixed. Most cards print `Shift N {I} (reminder)`, with the
  ink symbol between the value and the reminder, which the reminder scan did
  not accept. A few (for example Kida, Mrs. Incredible, Belle) print a bare
  `Shift N {I}` line with no reminder at all; that is plain Shift and is read
  as the same-name target. A reminder that is present but malformed, or a
  keyword line with anything beyond the value, still fails.
- Shift reminders that name a target other than the card itself ("named
  Pocahontas or Meeko", "Chip or Dale") used to be read as same-name. They are
  Shift variants, now refused with a clear message and left for
  `add-shift-variants`. This also affects set 6 (Chip 'n' Dale).
- Fixing the Shift error revealed blockers it used to mask: `Boost` in set 10
  (18), `Alert` (12) and `Adventurous` (1). The failing-line total dropped
  from 187 to 116 even so.
- The 3 genuine duplicate disagreements are real printing wording differences
  (`Next Stop, Olympus` "another character" vs "a character", `Anna - Soothing
  Sister` "this card" vs "this character", `Colors of the Wind` "ink type" vs
  "ink symbol"); they need a human decision on which printing is authoritative.
- `Alert` (12 lines) and `Adventurous` (1) are now recognized keywords, typed
  `Keyword::Alert` and `Keyword::Adventurous` (no value). Only recognition and
  the data model exist; the Evasive-style challenge override and the
  can't-challenge/must-quest restriction are not yet implemented in the
  engine. The failing-line total drops from 116 to 103.
- Sets 3–8 still total 69 failing lines.

## Keyword cross-check (relaxed)

LorcanaJSON's structured keyword abilities are the source of truth. A keyword
present in LorcanaJSON but missing from Lorcast's list is accepted (Lorcast
omits `Boost`, `Alert`, Shift variants and others). Lorcast names are compared
case-insensitively, and a Lorcast `shift` is covered by any LorcanaJSON
`<Name> Shift` variant. A keyword Lorcast lists
that LorcanaJSON does not carry is ignored when the display text only
mentions it (a named ability such as `SUPPORT ...`, "gains Evasive", "Shift a
character ..."), and still fails the card when the display text prints it as a
keyword line. Sets 3–8 went from 29 to 0 disagreeing lines (set 7: 22 → 0);
sets 3–8 failing lines total 69 after.

## Next small steps

1. Add the three classifications.
