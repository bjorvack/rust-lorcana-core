# Design: template-assisted encoding

Deterministic ability encoding from the pinned research snapshots. The
bottleneck in set work is hand encoding; sets 1 and 2 show the wording
decomposes into a small set of trigger prefixes combined with a small set of
effect clauses. This change turns the `draft` suggestion machinery into an
exact-match applier, gates it against the committed hand encodings of sets 1
and 2, and uses it on Set 3 (Into the Inklands).

Owner sign-off: the set-workflow rule that no command writes drafts into card
files was decided after an unreviewed draft once landed. The project owner
directed this change (2026-12-24 session): convert abilities
deterministically and start Set 3. The rule is amended here, not bypassed:
`draft --apply` is the one sanctioned writer, it only ever writes an
exact-template match, and the oracle gate below is what makes that safe.

## Scope: which cards need this (task 1.1)

Counts from the pinned snapshots (`research/sets/set-N/abilities.json`),
non-keyword abilities only:

| Set | Cards | Vanilla | Keyword-only | With abilities | Triggered | Static | Activated | Distinct texts |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 245 | 70 | 31 | 144 | 85 | 46 | 23 | 115 |
| 2 | 227 | 47 | 22 | 158 | 98 | 44 | 22 | 128 |
| 3 | 234 | 41 | 20 | 173 | 95 | 74 | 32 | 156 |

Sets 1 and 2 are fully encoded and Verified: they are the oracle corpus, not
customers of the applier. Set 3 imports as placeholders and is the first
consumer. The long tail is long (121 of set 3's 156 distinct texts occur
once), so the applier must be conservative: templates cover what they can
prove, everything else stays a placeholder for hand rounds.

## Template architecture

The matcher is the existing `draft` machinery with two additions and one
strictness layer.

### Trigger-prefix templates (task 2.1)

A triggered ability's printed text is a trigger prefix followed by the effect
text. Prefix parsing is ordered, ASCII-case-insensitive, and must consume the
whole prefix up to its `,` boundary; the remainder drafts through the
existing effect machinery and composes into one `TriggeredAbility`. The
initial template set, each pinned to the committed shape it must reproduce:

| Printed prefix | Typed trigger |
| --- | --- |
| When/Whenever you play this character | `ThisCardPlayed` |
| Whenever this character quests | `CharacterQuested { card: Some(Source) }` |
| During your turn, whenever this character banishes another character in a challenge | `CharacterBanishedInChallenge { participation: Banisher }` + `condition: ControllerIsActive`, `Intervening` |
| When this character is banished in a challenge | `CharacterBanishedInChallenge { participation: Victim }` |
| When this character is challenged and banished | `CharacterBanishedInChallenge { participation: DefenderVictim }` |
| When this character is banished | `CharacterBanished { filter: Source }` |
| Whenever you play a/an [CLASS] character | `CardPlayed { kind: Character, player: You, filter: classifications }` |
| Whenever you play an action / a song / a character / an item | `CardPlayed { kind, player: You }` |
| When this character leaves play | `CardLeftPlay { card: Some(Source) }` |
| When you play this character and when he/she/it leaves play | two trigger occurrences of one ability |
| At the start / end of your turn | `StartOfTurn` / `EndOfTurn` + `condition: ControllerIsActive` |

"During your turn" inside other prefixes becomes the same
`ControllerIsActive` condition at `AtTrigger` timing unless the wording is
the banish prefix above (which the committed corpus encodes as
`Intervening`).

### Exact-match strictness

The suggestion path skips clauses that match no pattern and prints the
skipped remainder for a human. The apply path never skips:

- Every clause of the (trigger-stripped) text must match a pattern, in
  printed order; one unmatched clause refuses the whole placeholder.
- Parenthetical clauses are reminder text; the engine generates them from
  typed data, so they are ignored by both paths, never encoded.
- A purpose clause ("... to draw a card") already refuses in the existing
  patterns; per-object amounts ("for each 1 damage on him") refuse; nothing
  that would silently widen a selection or fix a counted amount applies.

`you may ` at the start of an effect text wraps the composed effect in
`Optional { bind_outcome: None }`. A wording whose later clause reads the
optional's outcome has no deterministic template and refuses.

### Effect and static clause templates

The existing effect patterns carry over (draw, gain/lose lore, deal/remove
damage, banish, exert, ready, keyword grants, stat modifiers, returns,
discards, reveal, look-at, per-opponent discard). Added for the later-set
corpus, each only where a committed set 1/2 encoding pins the shape:

- `deal N damage to each opposing character` and `each of your characters`
  selections (`AllMatching`).
- `chosen character can't quest / can't challenge (this turn)` —
  `ApplyModifier` with `CanQuest`/`CanChallenge`, `Set 0`.
- `draw a card for each <description>` — `Draw` with a counted amount.
- `put the top card of your deck into your inkwell facedown and exerted` —
  `MoveCards` to the inkwell with `enter_exerted`.
- Location statics ("while here"): stat modifiers, keyword grants, and
  challenge prevention over a query with `at_location: Source`. Locations
  first print in set 3, so these have no oracle; they are Encoded, never
  Verified, and their behavior tests come with the set-3 verification rounds.

## The oracle gate (task 2.3)

Sets 1 and 2 are committed hand encodings; they decide whether a template is
allowed to write. Two tests enforce it:

1. **In-memory accuracy gate.** For every ability on every set 1/2
   definition, run the exact matcher over the ability's printed text; when
   it matches, the produced `AbilityExpr` must equal the committed one.
   A mismatch is a test failure naming the card, so a template that would
   write a wrong or lossy encoding cannot land.
2. **End-to-end scenario (spec delta).** Demote a real set 1 card to
   placeholders in a temporary copy of the cards directory, run
   `draft --apply`, reload, and require the produced abilities to equal the
   committed ones; a card matching no template must keep its placeholder
   byte-for-byte.

Equality is **semantic**, compared after canonicalization, because the
committed corpus spells identical semantics two ways: a one-shot object
effect is an inline `Select` target in some cards and a `Select` + binding
pair in others (both behavior-Verified), the ability's own card is `Source`
in some effects and `ThisCard` in others, and printed text wraps lines. The
canonical form expands inline selections into binding pairs with positional
names, unifies the self-reference, and collapses whitespace — on both sides.
Where the corpus is genuinely split (a wording encoded with different
semantics per card), the template refuses instead of picking a side: the
discard-to-hand return's destination owner is `CardOwner` in set 1 and
`EffectController` in set 2, the your-other-characters stat modifier omits
the exclusion in one card and keeps it in another, and multi-clause
object effects use hand-picked binding names with extra clauses — all
stay placeholders for hand rounds.

A wording the templates cannot reproduce exactly simply does not match: the
gate only constrains what does match.

## `draft --apply` mechanics (task 2.2)

`draft [<id> | --set N] [--apply]`.

- **Report mode (default).** Per set: abilities on cards with placeholders,
  matched share, applied share, and the unmatched worklist grouped by
  normalized text with occurrence counts (task 2.4). No writes.
- **Apply mode.** For each target card in ascending id order: replace exactly
  the placeholders whose wording matched, keep the rest as placeholders,
  render the file with `to_canonical_ron`, and write only after every target
  file rendered without error. A file containing comments is refused (the
  formatter's rule; comments are hand annotations the applier must not drop).
  After writing, the file is reloaded to prove it still parses.
- **Coverage.** A card whose placeholders are all gone moves its `Pending`
  coverage entries to `Encoded` in the per-set coverage matrix. Entries are
  edited in place (status field only) because the matrix files carry a
  hand-written header comment. `Verified` is never written by the applier:
  only referenced behavior tests move a card there.
- **Never writes** an ability it did not derive from an exact template match,
  an existing encoded ability, a `Verified` entry, or anything in report mode.

## Set 3 roll-out

1. Hand-write `cards/sets/set-3.ron` (the manifest is hand-maintained, like
   set 2's).
2. `lorcana-cli import-set --set 3 --write` — zero vocabulary blockers, so
   the write passes the per-set gate today. The importer change's "write all
   sets" step stays open for sets 4, 6, 7, 10, 11, 13, 14; writing set 3 now
   is the owner-directed start of set work, not that step.
3. `draft --set 3 --apply`; re-run the report for the leftover worklist.
4. `crosscheck --set 3` and the status page (`scripts/gen-set-status.py`
   learns set 3).
5. Verification round: `set_three_behavior.rs` exercises every template
   applied card plus the vanilla/keyword representatives (74 cards moved to
   `Verified`), registered in both evidence lists. Verification caught two
   lossy encodings — a play-trigger qualifier ("with Bodyguard") the
   vocabulary cannot express, and a floating-trigger action worded as an
   effect — both cards reverted to placeholders with template refusals and
   regression tests added; `has-set-my-heaaaaaaart` stays `Encoded` until a
   set-3 item is seated to exercise its banish-an-item select.

One consequence outside this change's crates: the training and deck-search
harnesses (`lorcana-decksearch`, `lorcana-nn`) declare their catalog as
"Sets 1 and 2" and build it strictly. A later set imported into `cards/`
would strand that build with missing printings, so their loaders now scope
card files to the printings of the sets they actually declare. Their set
list is the point where a later set joins training — extending it is a
deliberate act, not a side effect of importing.

## Non-goals

- No new engine primitives: templates compose existing typed vocabulary.
- No hand encoding of the unmatched tail in this change; it is measured and
  left to the behavior-family rounds.
- No `Verified` statuses, no test-reference fabrication.
- No change to import behavior; `--write` still refuses vocabulary blockers.
