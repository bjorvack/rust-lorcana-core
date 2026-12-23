# Later-set import dry run (sets 3–14)

Snapshots for sets 3–14 are pinned under `research/sets/`. A dry run of
`lorcana-cli import-set --set N` fails for every set; nothing was written to
`cards/`. Blockers found, with counts for sets 3–8 (sets 9–14 stop at the first
duplicate-entry error and need a re-run after the fixes below):

| Blocker | Count | Notes |
| --- | --- | --- |
| Card kind `Location` unsupported | 54 | Needs `add-location-cards` |
| Unknown keyword `Sing Together` | 12 | `add-later-set-keywords` |
| Unknown keyword `Vanish` | 4 | `add-later-set-keywords` |
| Unknown classifications `Hyena` (7), `Titan` (5), `Robot` (5) | 17 | Add to the classification list |
| `Shift` without printed value / `Universal Shift`, `Puppy Shift` variants | ~8 | `add-shift-variants` |
| Collector numbers with letters (`4a`, `65f`, ...) | 6 | Importer needs a rule for variant printings |
| Lorcast keyword list disagrees with LorcanaJSON | ~35 | Lorcast lists are often incomplete or lowercase; the cross-check is too strict |
| Enchanted printing differs from base only by reminder text | sets 9–14 | Duplicate-entry comparison should ignore reminder text |

## Importer changes in this change

- Lorcast `keywords: null` (sets 12–14) is read as no keywords.
- Duplicate-entry comparison ignores line-wrap whitespace (fixed sets 4–8).
- `map_snapshot` reports every failing card at once instead of the first.
- `Sing Together N` and `Vanish` are recognized keywords (typed `Keyword::SingTogether(u32)` and `Keyword::Vanish`). Only recognition and the data model exist; the multi-character singing payment and the Vanish trigger are not yet implemented in the engine (`add-later-set-keywords`).

## Next small steps

1. Ignore reminder text in the duplicate comparison and re-survey sets 9–14.
2. Add the three classifications.
3. Decide how the keyword cross-check should treat Lorcast omissions.
