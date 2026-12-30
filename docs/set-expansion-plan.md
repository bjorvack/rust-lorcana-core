# Set expansion plan (sets 3 and later)

Planning document for adding every released set after Set 2. Sets 1 and 2 are
complete (204 and 204 cards Verified). Set 3 (Into the Inklands) is imported
and had its exact-template share applied by `draft --apply`
(`add-template-assisted-encoding`); 92 of its cards remain placeholders for
hand rounds, plus one more that is encoded but still awaits its exercising
test. Pinned snapshots for sets 3–14 are committed under
`research/sets/`, and the all-sets dry run is measured in
[`set-import-findings.md`](set-import-findings.md). Each engine item is an
OpenSpec change under `openspec/changes/`; the order below is the current
recommendation.

## Order of work

1. `add-importer-vocabulary-for-later-sets`: fetch every set snapshot
   (`scripts/fetch-set-snapshot.sh N`), produce one aggregated dry-run blocker
   report, add vocabulary and data-shape fixes, then `--write` all sets once
   the dry run is clean. The dry-run report is measured in
   [`set-import-findings.md`](set-import-findings.md); location cards import
   (`add-location-cards` landed the runtime and the importer's `Location`
   mapping), and `--write` waits on the remaining shift-variant and Boost
   blockers because `--write` must refuse unsupported vocabulary.
2. `add-shift-variants` implemented Set 4's discard-cost and either-name
   target shapes; the 2026-12-28 all-sets dry run (`probe/report.md`, preserved on branch
   `all-sets-probe-archive`: `git show all-sets-probe-archive:probe/report.md`)
   measures 12 remaining named-keyword Shift
   blockers (set 7 ×2, set 13 ×10) and `add-boost-and-card-stacks` owns 32
   Boost findings (sets 10 and 11) — the last two mechanic blockers.
3. `add-dual-ink-and-dual-named-cards`: dual ink is already read from the
   snapshots; dual-name identity and `CardName.also_named` remain.
4. `add-later-set-keywords`: runtime hooks for already-typed keywords such as
   `SingTogether`, `Vanish`, `Alert`, and `Adventurous`.
5. `add-template-assisted-encoding`: apply the templates below mechanically,
   together with `add-modal-limited-and-floating-effects` and
   `add-end-turn-requirements-and-rule-modifiers` as the remaining ability
   corpus requires.

## All-14 ordering decision (2026-12-29)

The all-sets probe (2026-12-28, preserved on branch
`all-sets-probe-archive`: `git show all-sets-probe-archive:probe/report.md`)
measured the deterministic flow against every pinned snapshot: the six
sets `--write` accepted (5, 6, 8, 9, 12, 14) carry 997 placeholders on
1051 new definitions, and the exact-template tier matched 174 of them
(17%), fully encoding 134 cards (15%), with the 2026-12-28 catalog. That
17% exact-match floor is the baseline the template flywheel improves on;
with the probe's queued trigger-template and trigger-AST changes landed,
the probe projects a 60–70% mechanical conversion floor before the
residue reaches the assisted and authored tiers.

The `Order of work` items above are the change-level detail behind the
first two phases of the arc across all 14 sets, now fixed as:

1. **Phase 0 — encoding tooling** (the three changes planned 2026-12-29):
   `add-proposed-encoding-contract` states the three-tier pipeline and
   its one gated path (docs-only); `add-assisted-draft-apply` implements
   the assisted tier (`draft --propose` / `draft --approve`);
   `add-parameterized-family-scenarios` makes scenario evidence scale by
   authoring a family once and instantiating it per member card. The
   tier flow lands before scale: every campaign below runs through its
   gates.
2. **Importer completion**: `add-shift-variants`' deferred shapes (12
   named-keyword Shift blockers: set 7 ×2, set 13 ×10),
   `add-boost-and-card-stacks` (32 Boost findings, sets 10–11), and the
   3 duplicate-wording decisions (`Next Stop, Olympus`; `Anna - Soothing
   Sister`; `Colors of the Wind` — which printing is authoritative);
   then `import-set --write` for every remaining set once the dry run is
   clean.
3. **Sets 3–4 closure** through the tier flow: the open Set 3/4 batches
   run measure → apply → propose → approve → hand to Verified (Set 3 at
   111/204 and Set 4 at 102/204 Verified as of 2026-12-29), and close
   via `verify-set-3-complete` then `verify-set-4-complete` — Set 3
   first.
4. **Per-set campaigns, sets 5–14**: each imported set runs the same
   batch loop to Verified, one set at a time, re-measuring the template
   floor as the flywheel extends the families.

## Sets 1–4 verified queue (2026-12-27)

The OpenSpec queue under `openspec/changes/` covers everything between the
current state (Sets 1–2 complete; Set 3 111/204 Verified, Set 4 102/204
Verified, as of 2026-12-29) and Sets 1–4
fully Verified, split into ~15-minute changes. Each batch is one sitting:
encode → scenario-verify → flip coverage → regenerate status → full gate.

- **Track A — landed work captured and archived** (2026-12-27):
  `add-declarative-behavior-scenarios`, `count-scenarios-as-coverage-evidence`,
  `add-permission-seams-for-ability-shapes`,
  `resolve-inline-remove-damage-selections`, `enforce-trainable-vocabulary`.
- **Track B — deterministic template extensions** (Sets 1/2 oracle gate):
  `extend-draft-templates-on-play-and-quest`, `extend-draft-templates-statics`,
  `extend-draft-templates-songs-and-actions`, `extend-draft-templates-locations`,
  plus the two the triage surfaced: `extend-draft-templates-activated-abilities`,
  `extend-draft-templates-modal-effects`.
  `extend-draft-templates-locations` implements its template and oracle-gate
  tasks (2026-12-30): while-here statics and triggers, here-existence
  conditions, and the ⛉ → `{W}` glyph normalization; the five encoded Set 3
  locations re-derive unchanged under a two-way pin. Set 3 application
  (`draft --apply --set 3`) still waits on the batch loop (tasks 3.1/3.2),
  and the move-cost-reduction, free-move, and arrival-trigger wordings stay
  named refusals — their gaps are primitive and family gaps (no static
  move-cost variant, no self-move trigger, the activated family unlanded),
  not template gaps.
  `extend-draft-templates-modal-effects` implements its template and
  oracle-gate tasks (2026-12-30): the "Choose one:" / "Choose up to N:" /
  "Choose any number:" bullet-header modes compose into
  `ChooseOne`/`ChooseModes` all-or-nothing (a partial mode match refuses the
  whole ability), the five task 1.0 precedents re-derive unchanged under a
  two-way pin, and claiming them filled the source-banishment cost, the
  pronoun challenge-banish trigger, the valued-keyword duration tail, and the
  anaphoric quest ban. The Set 1/2 natural-language modals and the
  it-calls-me/ratigan selection-quantity wordings stay named refusals; Set
  3/4 application still waits on the batch loop.
- **Track C — triage and primitives**:
  `report-pending-ability-triage` (landed, then retriaged after the
  expressiveness probes: 261 placeholders — 1 template hit, 195 grammar
  extensions, 21 primitive needs, 44 interpretation needs). Confirmed real:
  `add-location-move-primitives` (15),
  `add-hand-inkability-modifier` (3),
  `add-conditional-payment-reductions` (2),
  `add-deck-construction-copy-limits` (1), plus
  `extend-scenario-runner-for-locations`. Discarded as already expressible:
  the location-condition, once-per-turn, and opponent-choice candidates —
  the machine probes pinned `StaticTarget::Query` over `at_location: Source`,
  `TriggeredCard` location filters, `UsagePolicy::OncePerTurn`, and the
  opponent-choice selection machinery.
- **Track D — Set 3 batches** (`encode-set3-01` … `encode-set3-22`):
  22 family-coherent batches planned against the 128 then-pending cards
  (4 archived, 18 open); 92 remain Pending as of 2026-12-29, plus one
  Encoded card awaiting its exercising test.
- **Track E — Set 4 batches** (`encode-set4-01` … `encode-set4-20`):
  20 family-coherent batches covering all pending cards (111 when planned);
  102 remain Pending as of 2026-12-29.
- **Track F — closure**: `verify-set-3-complete`, `verify-set-4-complete`.

Order: A → B ∥ C1 → confirmed C primitives → D/E interleaved by dependency →
F. Every batch names its dependencies in its proposal; the triage report is
the authority on batch membership and primitive gaps.

## Snapshot crosscheck follow-ups (2026-12-29 audit)

Fresh offline `crosscheck --set N` runs on 2026-12-29 (current CLI): Sets 1–3
pass in default mode with reminder-text warnings only (exit 0); Set 4 fails
on one error-level identity finding — `we-dont-talk-about-bruno` declares the
full name "We Don’t Talk About Bruno" where the snapshot spells "We Don't
Talk About Bruno" (curly vs straight apostrophe). Resolving that mismatch is
an explicit prerequisite for `verify-set-4-complete`.

Strict mode (`--strict`) currently reports findings in every set: Set 1: 1,
Set 2: 21, Set 3: 6, Set 4: 8 (7 reminder-text findings plus the identity
error), counted per printing — unique-card counts are Set 1: 1, Set 2: 20,
Set 3: 4, Set 4: 8. Three cards each carry a second printing that repeats the
finding: `beast-relentless` ×2 (printings 070/210), `pride-lands-pride-rock`
×2 (033/207), `ursula-deceiver-of-all` ×2 (091/212).

Reminder-text warning families by set, one representative card each:

- Set 1 — paraphrased modal wording (`befuddle`, "chosen" vs "a").
- Set 2 — omitted activation costs / banish-this-item clauses ×16
  (`binding-contract`; also `gumbo-pot`, `pawpsicle`,
  `sword-in-the-stone`); ability/keyword ordering ×2 (`madam-mim-fox`);
  "takes damage" vs "is damaged" ×2 (`beast-relentless`); granted-ability
  text duplicated (`cogsworth-talking-clock`).
- Set 3 — "takes damage" vs "is dealt damage" (`hydra-deadly-serpent`);
  willpower glyph ⛉ vs `{w}` ×2 (`pride-lands-pride-rock`);
  keyword/ability ordering (`slightly-lost-boy`); paraphrase ×2
  (`ursula-deceiver-of-all`).
- Set 4 — glyph rendering (♅/◉ vs `{w}`/`{iw}`) ×3; punctuation/typographic
  (em-dash vs en-dash) ×2 (`the-plank`); keyword-block condensation
  (`mickey-mouse-musketeer-captain`); paraphrase
  (`prince-eric-seafaring-prince`).

These findings are follow-up scope: none is allowlisted, dismissed, or fixed
by this note. Reminder-text differences keep their warning severity under the
default gate per the `catalog-crosscheck` severity policy, and the identity
error keeps blocking Set 4 closure until resolved.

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

- Measure unencoded-ability counts per set once `--write` produces the later-set
  catalogs; scope `add-template-assisted-encoding` and the remaining engine
  specs from those counts.
- The no-auto-write rule in `docs/set-workflow.md` and the "Set 1 first"
  invariant in `AGENTS.md` need an explicit update before the template applier
  and later-set mechanics land.
