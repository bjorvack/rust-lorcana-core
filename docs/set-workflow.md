# New-set workflow

This document defines the end-to-end workflow for adding a new set: pin a
research snapshot, import the typed data, encode abilities by hand, and
verify coverage. It was introduced by the OpenSpec change
`add-set-import-command`, which retired the original Python bootstrap
pipeline in favor of a reproducible, offline CLI workflow; that change holds
the behavior contract, this document is the design-side walkthrough.

## Research sources are not authorities

The workflow consumes two third-party research sources; what each provides,
and their terms, are recorded in [`references.md`](references.md). Neither
is authoritative: current official English card text and the Comprehensive
Rules win over anything in a snapshot. Import output is therefore research
data, not reviewed content — statistics, printings, and display text until
official-text review, and every non-keyword ability and action effect as an
explicit placeholder until hand encoding.

## Phase 1: Pin a snapshot

```sh
scripts/fetch-set-snapshot.sh <set-number>
```

The script uses curl only — the CLI itself never touches the network — and
downloads the set's two research sources into `research/sets/set-N/`:

| File | Source | Provides |
| --- | --- | --- |
| `cards.json` | Lorcast set API (`https://api.lorcast.com/v0/sets/N/cards`) | Statistics, printings (collector numbers, rarities), classifications, display text |
| `abilities.json` | LorcanaJSON set data (`https://lorcanajson.org/files/current/en/sets/setdata.N.json`) | Structured keyword instances with values, typed abilities, action effects |

It also writes `SOURCE.ron`, recording for each file the source URL, the
retrieval date, and the SHA-256. The snapshot directory is committed to the
repo, so imports are reproducible offline and the hash check pins the exact
research bytes a set was built from.

## Phase 2: Import

```sh
lorcana-cli import-set --set N [--write] [--check]
```

The import first verifies every recorded SHA-256 and refuses a snapshot
whose bytes no longer match, naming the offending file, before doing
anything. An unknown keyword, classification, Shift wording, or card kind
also fails the import: the dry run aggregates every vocabulary blocker
across all cards and fields into one report naming each card and the
OpenSpec change that unblocks it. Research data must never be silently
dropped, and `--write` refuses to create a partial catalog while any
blocker remains.

After importing, crosscheck the committed catalog back against the snapshot:

```sh
lorcana-cli crosscheck --set N [--strict]
```

The diff is classified (`identity`, `inks`, `cost`, `inkwell`, `type-line`,
`classifications`, `rarity`, `collector-number`, `reminder-text`) and
validates the committed definitions against official data; reminder-text
drift is a warning unless `--strict`. Run it after every encoding round on
the imported set (see [ai-arena.md](ai-arena.md) for the legality snapshots
the same data feeds).

`crosscheck --completed` runs the same pinned offline crosscheck for exactly
the sets registered complete in
`lorcana_cards::coverage::devtool::completed_sets()` (currently Sets 1 and
2); the quality gate and CI replay it, error-level findings fail the build,
and reminder-text findings stay warnings unless `--strict` is passed.

| Mode | Writes | Reports |
| --- | --- | --- |
| default (dry-run) | nothing | New definitions, printings, and matrix entries; the set manifest's state (present, missing, or written); aggregated vocabulary blockers with card names and owning changes; field-level drift against committed data (text drift compares after glyph normalization, so a re-import reports real wording changes only); `missing-ability` and `unknown-ability` findings |
| `--write` | new files and entries only | The same findings; refuses all writes when any vocabulary blocker exists; differences against existing files, reported but never applied |
| `--check` | nothing | Ability findings; exits non-zero on any `missing-ability` |

### What `--write` writes

- One new definition file per ID that does not exist yet, with one
  `Unencoded` placeholder (source name, kind, and normalized text) for
  every non-keyword source ability and action effect. Placeholder and
  action texts render the research sources' stat glyphs (`¤`, `◊`, `⬡`,
  `⟳`) in the engine's braced notation (`{S}`, `{L}`, `{I}`, `{E}`), so
  imported files carry the same convention as the committed corpus —
  the decided convention from set 2 onward; the raw glyph text stays
  readable in the pinned snapshot.
- The set manifest `cards/sets/set-N.ron` when the set has none yet,
  derived from the snapshot's setdata metadata: the set number, official
  name, release date, and expected base gameplay card count, with `code`
  left unset — the vendor codes disagree for later sets, so a code is
  authored by hand only where one is verified, and the `SET<N>` matrix
  label covers the gap until then. Without the manifest the printings
  join cannot pair the written printings file with a set, and the
  catalog refuses to load.
- The per-set printings file `cards/sets/set-N-printings.ron`, created or
  extended with the snapshot's printings.
- `Pending` matrix entries for the new IDs, appended to
  `cards/sets/set-N-coverage.ron`.

### What the import never writes

- Any change to an existing card file, an existing matrix entry, or an
  existing set manifest: differences against committed data are reported
  field by field instead, so hand-authored abilities, interpretations,
  test references, and verified set codes survive every re-import.
- Encoded abilities, effects, or play options — placeholders only.
- Drafts: no command writes drafts into card files.
- Anything at all in dry-run or `--check` mode.

A written set adds definitions the committed vocabulary fixture does not
know yet, so the gate's vocabulary step fails with drift until
`lorcana-cli vocab --write` regenerates `fixtures/vocab/card-vocab.ron`
and its JSON twin. Refresh the fixture as the follow-up step after every
`--write` run, before the quality gate.

On every run the import also compares each card's source ability names
(case-insensitive, ignoring punctuation) with its encoded and placeholder
names. A source ability carried by neither is reported as
`missing-ability`; an encoded ability with no source counterpart is
reported as `unknown-ability` for review and does not fail. `--check`
lists every finding and exits non-zero when any `missing-ability` exists,
so a lost ability cannot pass silently. CI runs `import-set --check`
against the pinned snapshot of every imported set, making a lost ability a
build failure.

## Phase 3: Encode

Placeholders are replaced by typed abilities and effects by hand, in
behavior-family batches, each batch exercised by behavior tests. When the
snapshot wording differs from the printed card, official English card text
is authoritative; the card-content rules in
[`set-01-scope.md`](set-01-scope.md) cover interpretation recording. For
wording that matches a known pattern, `lorcana-cli draft <id>` prints
suggested typed clauses for a card's unencoded placeholders; the echoed
printed text renders glyphs in the engine's braced notation.

### Three encoding tiers, one gated path

Every encoding that replaces an `Unencoded` placeholder follows the
three-tier pipeline of the OpenSpec change
`add-proposed-encoding-contract`. The tiers are pipeline stages, not
quality grades — they name who or what wrote the bytes, and the author
does not change the gates the encoding passes:

1. **Template-applied** — `draft --apply` writes exact template matches,
   each pinned by the oracle (below). The only tier claimed as
   deterministic output.
2. **Assisted** — `draft --propose` emits reviewable proposals for
   near-miss wordings; a human approves, and `draft --approve` writes
   exactly the approved encoding (below).
3. **Authored** — the batch agent or a hand writes the typed definition
   directly, in behavior-family batches.

All three funnel through one gated path:

- **Registry validation.** The written definition must validate against
  the registry. Any failed gate refuses loudly — a diagnostic naming the
  card and the failed gate — and the placeholder stays `Unencoded`.
- **Scenario evidence before `Verified`.** A write moves the coverage
  entry to `Encoded` at most — or leaves it `Pending` until referenced
  evidence exists — never `Verified` as a side effect of the write. Only
  referenced behavior tests, or passed family scenarios (Phase 4), verify
  a card.
- **Interpretation provenance.** When the printed text admits more than
  one reading (severity, timing, target scope), the coverage entry's
  `interpretation` field names the chosen reading before the card is
  flipped to `Verified`, and the batch record names the authoring tier,
  so later audits can distinguish template-applied, approved, and
  hand-authored bodies. An ambiguous card with no recorded
  interpretation is unfinished.

The batch loop runs measure → apply → propose → approve → hand; the
encode-set-batch skill's front-end steps follow the same order.

The flywheel rule: a committed encoding — approved or authored — becomes
precedent for a template extension only through the oracle. Any later
template that matches a committed ability is pinned against it by the
catalog-wide parse oracle and must re-derive it semantically before the
extension applies anywhere; a proposal is not a template, and approval
writes exactly that encoding without widening the exact-match catalog or
changing `draft --apply` output.

`draft --set N` reports a set's template coverage: how many ability
placeholders the exact templates match, which cards they would fully encode,
and the unmatched worklist grouped by wording. `draft --apply` (with an id or
a set) writes exact template matches into card files, sanctioned by the
OpenSpec change `add-template-assisted-encoding`; with
`add-assisted-draft-apply` it is joined by `draft --approve` (below) as
one of exactly two commands that can modify card files:

- It writes only exact template matches — a trigger prefix plus effect
  clauses (or a static) whose every clause matches a pattern; one unmatched
  clause refuses the whole placeholder, and refused wordings stay
  `Unencoded` placeholders for hand rounds.
- Every template shape is pinned to the committed set 1 and 2 hand encodings
  by the oracle test: wherever the templates claim a match, their encoding
  must equal (semantically — inline selections and binding pairs compare
  equal, as the engine treats them) what a human chose. A wording the
  corpus encodes two different ways refuses.
- Applied cards move their coverage entries `Pending` → `Encoded`, never
  `Verified`; only referenced behavior tests move a card to `Verified`.

### Assisted tier: propose, review, approve

`add-assisted-draft-apply` adds the assisted tier's command surface.
`draft --propose` (per set or card) writes nothing: for each placeholder
the exact tier refuses, it derives a proposal from the triage-owned
family nearest the wording and reports the family name, the typed holes
it filled (numbers, classifications, names, filters), the proposed typed
encoding in canonical form, and the remainder of the placeholder text the
proposal does not consume. A placeholder with no owning family, or whose
remaining clauses the vocabulary cannot express, produces no proposal —
the report names the refusal reason instead of emitting a partial
encoding.

`draft --approve` names a reviewed proposal and writes exactly that
proposal's encoding. Approval is the gate that replaces the oracle where
no template precedent exists, and it re-validates before writing:
registry validation of the encoding, and equality of the card's
placeholder text with the text the proposal was derived from. A drifted
placeholder or an invalid encoding refuses with the reason and writes
nothing; so does a proposal whose remainder carries clause text beyond
reminder text — a partial ability encoding is never written, while the
propose report still shows the partial composition for review. A written
approval records the assisted tier, its card is
`Encoded`, and its coverage entry stays `Pending` until referenced
scenario evidence exists — approved is never Verified.

### Static template families

The static templates decompose a wording into condition, subject, and
modifier, and each family lands only when at least one committed set 1/2
ability carries the wording — a family without a committed precedent stays
unimplemented and its wordings refuse loudly (recorded refusal regression
tests name them). The covered families as of `extend-draft-templates-statics`:

- Stat modifiers and keyword grants over the source, a query ("your [other]
  [class] characters"), or a printed-name subject ("your characters named
  Jetsam"); the exclusion a printed "other" states always encodes as the
  source-excluding query filter.
- Conditions keyed on the turn, the challenge role, the source's state
  (exerted, undamaged), the source's strength threshold ("has N {S} or
  more"), the source's location, and the existence of another, classified,
  or named character in play.
- A subjectless payment reduction ("you pay 1 {I} less to play this
  character") and a trailing counted amount ("gets +1 {L} for each item you
  have in play").
- On-play and on-quest trigger families (extend-draft-templates-on-play-and-quest):
  - "Whenever this character quests, you may banish them to draw a card" (chernabogs-followers-creatures-of-evil)
  - "Whenever this character quests, you may shuffle this card into your deck to draw 3 cards" (genie-supportive-friend)
  - "Whenever this character quests, if you have characters named X and Y in play, you may draw 3 cards" (huey-savvy-nephew)
  - "{E} — Reveal the top 3 cards of your deck. You may put each character card with cost 2 or less into your hand. Put the rest on the bottom of your deck in any order" (lucky-the-15th-puppy GOOD AS NEW — the activated reveal-and-take family, composed as a whole like the look-at family)
  - "Whenever this character quests, gain lore equal to the cost of one of your items in play" (magica-de-spell-the-midas-touch)

The on-play/quest families' near-miss wordings refuse loudly with named
regression tests: magic-broom's "you may banish this character to draw"
(the only committed pay-then precedent is the source "banish them"),
pua's draw-less "shuffle this card into your deck" (the committed shape
carries a draw payoff), a three-name or "or"-joined named quest condition
(the committed pair is exactly two "and"-joined names), a cost-less or
"from among them" reveal-and-take (the committed clause carries its
printed cost filter), and a cost-lore gain reading a kind other than
items.

audrey-ramirez-the-engineer's "ready one of your items" is deferred out of
this batch rather than landed: the descriptor vocabulary carries "chosen"
and "each", not the "one of your" single selection the shape needs, so the
wording refuses and stays an `Unencoded` placeholder.

Two spellings of one filter also compare equal in the oracle: the corpus
encodes "your characters named X" name filters both as `PrintedName` and as
`AnyName`, and no committed card carries additional names, so the oracle
unifies the modes instead of failing on the human's choice.

### Song and action effect families

The exact templates for action effects and effect clauses follow the same
precedent discipline: a family lands only when the committed set 1/2 corpus
carries the wording, and the oracle re-derives every committed encoding the
templates now claim. The families as of
`extend-draft-templates-songs-and-actions`:

- The look-at family composes the corpus's look-at-top-N shapes as a whole,
  because their middle clause states an `UpTo` selection rather than an
  `Optional` wrapper the clause loop's mixed-optional rule describes:
  reveal-and-take with the rest to the deck bottom (Be Our Guest, Ariel –
  Spectacular Singer), one card to hand with the other to a stated
  destination (Develop Your Brain — the deck bottom, or the inkwell facedown
  and exerted in the corpus's One Jump Ahead spelling), and a counted put
  ahead of the committed rest clause. The kind vocabulary extends the
  attested character and song kinds with item and action.
- The unnamed discard-to-hand return: every committed instance, set 1 and
  set 2 alike, spells the destination owner `CardOwner`, so the flat move
  composes in both modes.
- The all-matching banish sweep (Be Prepared): "banish all <qualifiers>
  <kind>" reads through the descriptor vocabulary, and only the banish
  pattern consults it — deal, exert, and ready keep refusing "all".

Wordings the corpus encodes contradictorily or without precedent refuse
loudly, with named regression tests: a named discard return (Captain
Hook's flat `CardOwner` move against Nick Wilde's bound `EffectController`
selection), the "you may put one into your hand" look-at shape (Gaston and
Sisu carry the identical wording under two different encodings), free
reordering ("put any number of them on the top or the bottom"), counted
discard returns ("return up to 2 item cards ... into your hand"), the
per-opponent choose-and-X sweeps ("each opponent chooses and banishes one
of their characters" — the corpus's per-opponent precedents are lose-lore
and choose-and-discard only), the proposal's sing static ("a character with
cost N or more can exert to sing this song for free" — no committed card
encodes it and no pending snapshot card carries it), and the other
look-at shapes the corpus spells divergently (top-and-bottom splits, "put
them back on the top", per-opponent decks, conditional reveals).

### Location template families

`extend-draft-templates-locations` extends the grammar to the recurring Set 3
location wordings. The five encoded Set 3 locations (rls-legacy, jolly-roger,
the-sorcerers-tower, tianas-palace, and maui's-place) are pinned two ways:
the catalog-wide oracle enforces "claimed ⇒ equal", and
`the_set_three_location_precedents_rederive_unchanged` additionally requires
the grammar to keep claiming each wording and re-derive the committed
encoding — an oracle skip would be silent, a lost claim would not. Covered
families:

- While-here statics: keyword grants (single, "and"-joined pairs, and valued
  ones like "Resist +1"), stat modifiers, and challenge prevention, each
  scoped by a "while here" tail onto the source location
  (`at_location: Source` over a `Play`/`Any`/`Character` query) instead of
  becoming a condition.
- Here-existence conditions: "if you have a character here" and classified
  forms; "a Prince or King character here" is an `Any` of two `CardExists`
  queries, because `CardQuery.classifications` is conjunctive.
- The subjectless payment reduction "you pay N {I} less to play
  items/characters" (`StaticModifier::PaymentReduction` over a hand query).
- While-here trigger arms: "whenever a character quests / is banished / is
  challenged and banished while here" wraps the inner trigger in
  `TriggerExpr::EventAtLocation { subject: EventSource, ... }`.
- Whole-text effect families the ", then" clause loop cannot split:
  draw-then-discard (the-bayou), "banish the challenging character" (kuzco's
  Palace; Helga Sinclair shares the effect without the location wrapper),
  and "you may put that card into your inkwell facedown and exerted"
  (Motunui).
- The willpower glyph ⛉ normalizes to `{W}` with the other stat glyphs, so
  the Set 3/4 sources that print the glyph match the braced convention.

Wordings the location vocabulary cannot carry refuse loudly, with named
regression tests: move-cost reductions ("you pay N {I} less to move ..." —
`StaticModifier` carries no move-cost variant; `PaymentReduction` is
play-only, and the landed `add-location-move-primitives` is the effect-level
`MoveToLocation`), static and activated free moves ("may move here for free"
— jolly-roger, the-sorcerers-tower, magic-carpet; no move-permission static
exists and the activated family is still unlanded), self-move watchers
(cubby, heihei, peter-pan — no "mover == source" trigger filter, and no
`ReferenceExpr` names an event's destination location, so peter-pan's
destination-lore value is unencodable), qualified while-here challengers
(snuggly's "with 3 {S} or more" plus escalation), and arrival-trigger lore
("when a character moves here, gain lore" — no committed Set 1/2 instance
and no self-move trigger). These are primitive and family gaps, not template
gaps: a future primitive change lands the vocabulary and the templates follow
through this same oracle gate.

The retired Python pipeline once pasted unreviewed drafts straight into card
files; that path stays closed — everything `--apply` writes is provably the
same encoding the oracle pinned, and the `git diff` of an apply run is the
review surface.

### Modal choice template families

`extend-draft-templates-modal-effects` extends the grammar to the mode-header
modal wordings: "Choose one:", "Choose up to N:", and "Choose any number:",
each optionally preceded by "you may ". A claimed header must head the effect
text and end in a colon; the text after it splits on the printed `•` bullets,
one mode per bullet, and every mode's clauses compose through the shared
strict composer into `ChooseOne` (exactly one mode) or `ChooseModes`
("up to N" / "any number"), the whole choice wrapped in `Optional` under the
"you may " prefix (the simba/camilo shape).

The family is all-or-nothing: any mode whose clauses do not all compose
refuses the whole ability. A partial choice would silently narrow the printed
options, so a mode is never partially encoded — the refusal names the text
(the collecting tier's `Modal` refusal carries it into the propose report).

The five task 1.0 precedents (mauis SHAPESHIFT, simba STEP DOWN OR FIGHT,
camilo MANY FORMS, make-the-potion, the-plank WALK!) are pinned two ways:
the catalog-wide oracle enforces "claimed ⇒ equal", and
`the_mode_header_precedents_rederive_unchanged` additionally requires the
grammar to keep claiming each wording and re-derive the committed encoding.
Claiming them filled four named grammar gaps, each pinned by a committed
precedent: the source-banishment activation cost ("Banish this item",
`CostExpr::BanishSource`, the-plank/cleansing-rainwater), the pronoun
challenge-banish trigger with its printed turn scope ("whenever he banishes
another character in a challenge during your turn" → `ControllerIsActive`
intervening, simba), the valued keyword's duration tail ("This character
gains Challenger +2 this turn.", camilo), and the anaphoric quest ban ("They
can't quest for the rest of this turn." modifies the most recent selection's
binding, the-plank/go-the-distance/fan-the-flames/shield-of-virtue).

Wordings the modal vocabulary does not claim refuse loudly, with named
regression tests: the Set 1/2 natural-language modals ("banish her or
return...", "either 2 cards or 1 action card", "Put it on either the top or
the bottom..." — madam-mim-fox, lucifer, madam-mim-purple-dragon,
madam-mim-snake, yzma, merlin; no `or`/`either` synthesis exists, and they
have no committed header-form precedent to pin), selection-quantity wordings
that are not mode headers (it-calls-me's "choose up to 3 cards from chosen
opponent's discard", ratigan's "Choose one of your characters" — no colon,
no bullets), and headers with no bullets or text between the header and the
first bullet. `it-calls-me` stays a named refusal in the triage modal bucket.

## Phase 4: Verify

The coverage matrix remains the single committed source for per-card
status. Entries move `Pending` → `Encoded` → `Verified` as placeholders
disappear and referenced behavior tests exercise the card; the
evidence-based status semantics are documented in
[`set-01-scope.md`](set-01-scope.md) and the test requirements in
[`testing.md`](testing.md). The same generic gate applies to every
configured set on every run: matrix membership (exactly one entry per
printed gameplay definition), resolvable evidence references, and declared
status equal to evidence-derived status. An in-progress set's gaps are
reported without failing the gate merely for being unfinished.

A parameterized family scenario counts as that evidence
(`add-parameterized-family-scenarios`): the scenario is authored once as
a family over typed parameters — card under test, names, amounts, zones,
expected values — and instantiated once per member card bound in the
family's manifest, each instance executed against the real turn machine
with that member's encoding. A passed instance is the member's referenced
executable evidence: the member's quoted definition ID is the evidence
key, and cards used only in the instance's setup gain no credit, so the
member derives `Verified` by the ordinary gaps derivation when its
encoding is `Encoded` and the instance's reference is present in its
coverage entry. A member whose behavior diverges from the family's shape
fails alone, named, with its siblings' evidence unaffected; a member
whose encoding cannot fill the family's parameters refuses at load; and
a member whose instance has not run or failed derives `Pending` or
`Encoded` without evidence — never `Verified`. Instantiation is
deterministic: the same manifest arranges identical state, produces
identical events, and asserts identical outcomes per member on every
run.

Closing a set is an explicit review owned by its `verify-set-N-complete`
change (Set 3 closes before Set 4):

1. Fresh evidence: `cargo run -q -p lorcana-cli -- gaps --set N` reports no
   `Pending` or `Encoded` cards.
2. Matrix integrity: every entry derives `Verified` under fresh evidence and
   the per-set diagnostics are clean.
3. `lorcana-cli import-set --set N --check` passes against the pinned
   snapshot.
4. The default `lorcana-cli crosscheck --set N` reports no error-level
   findings; reminder-text differences stay warnings.
5. Optionally run `--strict` as a reminder-text audit and record its
   findings as follow-up scope — never silently allowlisted.
6. Extend `completed_sets()` in `lorcana_cards::coverage::devtool` with the
   set number.
7. Regenerate the set-status page (`python3 scripts/gen-set-status.py`).
8. The full quality gate passes.

From then on the set is protected by the completed-set regression gates:
the catalog tests replay its coverage gate,
`cargo run -q -p lorcana-cli -- crosscheck --completed` replays its pinned
offline crosscheck in the gate and CI, and CI keeps replaying
`import-set --check` against its pinned snapshot on every build.
