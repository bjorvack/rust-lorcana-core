# Set expansion plan (sets 3 and later)

Planning document for adding every released set after Set 2. Sets 1 and 2 are
complete (204 and 204 cards Verified). Nothing here is implemented yet; each
engine item is an OpenSpec change under `openspec/changes/`.

## Order of work

1. `add-importer-vocabulary-for-later-sets`: fetch every set snapshot
   (`scripts/fetch-set-snapshot.sh N`), dry-run `import-set` for all, fix unknown
   classifications and keywords, then `--write` all sets. Vanilla and
   keyword-only cards need no encoding, so they are done at this point.
2. `add-template-assisted-encoding`: apply the templates below mechanically.
3. Engine specs, ordered by how many unencoded cards they unblock (re-rank
   with real counts after step 1): `add-modal-limited-and-floating-effects`,
   `add-dual-ink-and-dual-named-cards`, `add-shift-variants`,
   `add-later-set-keywords`, `add-location-cards`, `add-boost-and-card-stacks`,
   `add-end-turn-requirements-and-rule-modifiers`.

## What can be converted without engine work

In Sets 1 and 2 (472 cards): 77 are vanilla (no abilities) and 53 carry only
keywords, so about 28% convert with no encoding. The rest carry 387
non-keyword abilities (183 triggered, 90 static, 45 activated, the rest action
effects).

## Templates

Abilities decompose into a trigger prefix plus effect clauses. Counts are
occurrences in Sets 1 and 2 research data (`research/sets/set-N/abilities.json`),
after normalizing numbers, classifications, and names. A small number of
templates cover most abilities, but the long tail is long: 279 distinct
normalized ability texts, 213 of which occur once. Templates therefore work
on the trigger and clause level, not whole abilities.

### Trigger templates

| Count | Trigger |
| --- | --- |
| 68 | When you play this character |
| 27 | Whenever this character quests |
| 12+ | During your turn, whenever this character banishes another character in a challenge |
| 7 | Whenever you play a `CLASS` character |
| 6 | Whenever you play an action |
| 5 | Whenever you play a song |
| 5 | When this character is challenged and banished |
| 5 | When this character is banished |
| 4 | When you play this character and when he leaves play |
| 3 | Whenever you remove N or more damage from one of your characters |
| 3 | Whenever one of your characters challenges another character |

### Effect clause templates

| Count | Clause |
| --- | --- |
| 29 | A character with cost N or more can exert to sing this song for free (song static) |
| ~27 | Draw a card (plain, optional, or with a cost) |
| 12 | Remove up to N damage from chosen character (and "each of your CLASS characters") |
| 9 | Deal N damage to chosen character or each opposing character |
| 9 | Look at the top N cards, take one, rest on the bottom |
| 8 | Chosen character gets +N or -N strength this turn |
| 8 | Gain N lore or each opponent loses N lore |
| 7 | Chosen character can't quest (this turn or next turn) |
| 7 | Return chosen character to hand |
| 6 | Banish or exert chosen character or item |
| 6 | You pay N less to play (next) character or item |
| 6 | Put the top card or chosen character into the inkwell facedown and exerted |
| 5 | During your turn, this character gains Evasive |
| 5 | Choose and discard a card |
| 5 | Ready this character |

Statics worth templating separately: "Your other `CLASS` characters get +N",
"While this character has N or more strength, he gets +N", "Your other
characters gain `KEYWORD`".

### How to use these

- Highest value first: the song static, "When you play this character" with a
  single clause from the table, and the quest trigger. These alone cover a
  large share of triggered abilities.
- Compose, don't match whole texts: trigger template + one to three clause
  templates, with typed holes for numbers, classifications, and names.
- Verify with sets 1 and 2 as an oracle: re-derive the committed hand
  encodings from the templates and require equality before applying them to
  later sets.
- Anything unmatched stays `Unencoded` and is triaged into the engine specs.

## Open items

- Snapshot hosts (`api.lorcast.com`, `lorcanajson.org`) were not reachable from
  the planning session, so no later-set numbers are included; every engine spec
  must be scoped with real counts after the dry run.
- The no-auto-write rule in `docs/set-workflow.md` and the "Set 1 first"
  invariant in `AGENTS.md` need an explicit update before the template applier
  and later-set mechanics land.
