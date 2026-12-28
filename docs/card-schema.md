# Card schema

Card definitions are authored in RON and loaded into a validated registry. The schema is versioned, strongly typed, and composable.

The examples below use schema version 2, the only version the loader accepts. Version 1 files are rewritten by `lorcana-cli migrate` (see [Schema evolution](#schema-evolution)). Exact field names may be refined before implementation, but the structural principles are stable.

## Principles

1. **One card, one definition.** The card's mechanics are represented once, not split across special cases.
2. **Names and inks are collections.** This future-proofs dual-named and dual-ink cards.
3. **Kind determines required statistics.** A character must have strength, willpower, and lore; an action must not.
4. **Rules text is not behavior.** Printed text (per-ability `text`, an action's `text`) is for display and audit; reminder text is generated from typed data.
5. **Unknown fields fail.** Typos must be caught during validation.
6. **All effects are typed AST nodes.** The engine does not interpret prose.
7. **Identity is set-free.** A definition is identified by its full name, never by set or collector number; sets belong to printings.
8. **Filenames are navigational.** The loader validates that filenames match definition IDs; it never parses them for behavior.

## Files and layout

Card files live flat under `cards/`; set manifests and per-set printings
files live under `cards/sets/`:

```text
cards/
├── sets/
│   ├── set-1.ron
│   └── set-1-printings.ron
├── a-whole-new-world.ron
├── ariel-spectacular-singer.ron
├── merlins-wand.ron
├── smash.ron
└── sulley-boo-scare-buddies.ron
```

- The filename stem MUST equal the definition `id` inside the file.
- Definition IDs are the slug of the card's full printed name (name plus version for characters).
- Each set has one printings file named after its manifest (`set-1-printings.ron` pairs with `set-1.ron`); its entries reference definitions by ID and stay sorted by collector number.
- Enchanted alternate arts and reprints are additional entries in a set's printings file, never new definition files.
- A mechanical errata creates a revision-suffixed sibling file (`…-r2.ron`) with a new definition ID; the original definition keeps its identity.

### Slug algorithm

Lowercase; map Latin-1 Supplement and Latin Extended-A letters to their base letter or ligature spelling (`ā` → `a`, `æ` → `ae`, `ß` → `ss`, `ø` → `o`; uppercase forms lowercase together with them); drop apostrophes (`Merlin's Wand` → `merlins-wand`); drop `&` and join the surrounding names (`Sulley & Boo` → `sulley-boo`); en and em dashes become `-`; strip remaining non-alphanumeric characters (`I2I` stays `i2i`); collapse whitespace and hyphen runs to a single `-`.

No letter is ever dropped silently: an alphabetic character outside ASCII and the mapping table fails slug derivation with the character named (`InvalidDefinitionId.unmapped`), in `slug_from_full_name` in `crates/lorcana-core/src/schema.rs`. A new accented letter in a later set is a one-line table addition.

| Card | Slug |
| --- | --- |
| Ariel – Spectacular Singer | `ariel-spectacular-singer` |
| Merlin's Wand | `merlins-wand` |
| Sulley & Boo – Scare Buddies | `sulley-boo-scare-buddies` |
| A Whole New World | `a-whole-new-world` |
| Te Kā – The Burning One | `te-ka-the-burning-one` |

## Identity

| Field | Meaning |
| --- | --- |
| `schema_version` | Version of the RON schema and AST semantics |
| `id` | Stable gameplay definition identifier: the full-name slug, independent of printing |
| `name` | Main printed name |
| `also_named` | Additional matching names, used by dual-named characters |
| `full_name` | Derived from `name` plus character or location version |

Name matching has two modes:

- **Any-name matching** uses `name` plus `also_named`.
- **Printed-name matching** compares the main name and ignores version.

A dual-named character remains one card, one target, and one stack. `also_named` does not create multiple runtime objects.

Example:

```ron
name: "Sulley & Boo",
also_named: ["Sulley", "Boo"],
```

The full name for deck-copy limits remains `Sulley & Boo` plus the version, such as `Scare Buddies`.

Dual-named cards also surface their extra names in display text: `rules_text()` appends a reminder line — `(This character counts as being named both Flotsam and Jetsam.)`, using `both X and Y` for two names and a comma-separated list for three or more — matching the printed reminder text.

## Sets and printings

Sets are declared once in a manifest and are never duplicated as card metadata. Membership in a set is derived from printings.

```ron
// cards/sets/set-1.ron
SetDef(
    schema_version: 2,
    number: 1,
    code: Some("tfc"),
    name: "The First Chapter",
    release_date: "2023-08-18",
    expected_gameplay_cards: 204,
)
```

`code` is optional display shorthand for documentation and coverage matrices. `expected_gameplay_cards` is informational: the loader does not enforce it, content completion tests do.

Each card file holds one gameplay definition and no printings; printings
live in their set's printings file and reference the definition by ID:

```ron
// cards/smash.ron
CardFile(
    schema_version: 2,
    definition: CardDefinition(
        id: "smash",
        name: "Smash",
        also_named: [],
        inks: [Steel],
        cost: 3,
        inkable: true,
        kind: Action(song: false),
        classifications: [],
        text: "Deal 3 damage to chosen character.",
        effects: [
            DealDamage(
                target: Select(CardSelection(
                    query: AnyCharacter,
                    quantity: Exactly(1),
                )),
                amount: Exactly(Fixed(3)),
            ),
        ],
    ),
)
```

```ron
// cards/sets/set-1-printings.ron (excerpt)
PrintingsFile(
    schema_version: 2,
    printings: [
        PrintingEntry(
            definition: "smash",
            collector_number: "200",
            rarity: Uncommon,
            language: "en",
        ),
    ],
)
```

Rules:

- One printings file per set, named after its manifest: the pairing is by name (`set-1-printings.ron` pairs with `set-1.ron`), and the set number comes from that manifest, so entries carry no set field.
- A printings file whose manifest does not exist is a validation error, as is a definition with no printing in any printings file and a printing referencing a definition with no card file.
- Two printings sharing mechanics but differing in set, collector number, language, or rarity remain one definition and stay distinct as printings; reprints never modify the definition file.
- Deck-copy limits compare full printed name plus version, never definition ID or collector number.
- `(set, collector_number)` combinations are unique where required; if official data shows shared numbers across rarities, the uniqueness key extends with rarity.

## Inks

Inks are stored as a non-empty collection:

```ron
inks: [Steel],
inks: [Amber, Ruby],
```

An `InkSet` type should enforce uniqueness and support set comparisons. Deck construction checks that every ink on the card belongs to the deck’s selected inks.

Dual-ink cards were introduced officially with [Archazia’s Island](https://disneylorcana.com/en/news/2025/02/2025-2-10_dual-ink/). The Set 1 runtime will only contain one-ink cards, but the schema should already use a collection.

## Card kinds

A planned `CardKind` enum should encode required statistics:

```rust
enum CardKind {
    Character {
        version: String,
        strength: i32,
        willpower: i32,
        lore: i32,
    },
    Action {
        song: bool,
    },
    Item,
    // Locations carry a version like characters: Atlantica - Concert Hall.
    Location {
        version: String,
        move_cost: i32,
        willpower: i32,
        lore: i32,
    },
}
```

`Character`, `Action`, `Item`, and `Location` are all supported. A location
validates its `move_cost`, `willpower`, and `lore` like a character
validates its stats; validation rejects negative or malformed values.

Classifications are validated string values or a validated newtype, not a closed Rust enum. Official classifications grow over time and should not force an engine change. Values are checked against an allowed-value registry derived from the implemented sets; unknown values fail validation, and the registry grows additively as later sets are implemented.

The `Choose` operation in the example above happens during effect resolution, not when the action is announced.

## Example character ability

A triggered ability can compose selectors, values, optional effects, and result bindings:

```ron
abilities: [
    Triggered(TriggeredAbility(
        name: Some("GLEAM AND GLOW"),
        text: Some("When you play this character, remove up to 3 damage from one of your characters. Draw a card for each 1 damage removed this way."),
        trigger: ThisCardPlayed,
        effect: Sequence([
            RemoveDamage(
                target: Select(CardSelection(
                    query: YourCharacter,
                    quantity: Exactly(1),
                )),
                amount: UpTo(Fixed(3)),
                bind: Some("damage_removed"),
            ),
            Draw(
                player: You,
                count: ActualOutcome(effect: 0, metric: AmountRemoved),
            ),
        ]),
    )),
]
```

This example shows the target Rapunzel – Gifted with Healing pattern: the number drawn depends on the actual damage removed, not on the configured maximum. The removal clause binds its actual outcome, and the draw clause reads it through the earlier effect step.

## Abilities and effects

A card has:

- `keywords`: keyword instances such as Rush, Ward, Bodyguard, Support, Shift, and Singer.
- `abilities`: triggered, activated, static, and replacement abilities, plus `Unencoded` placeholders.
- `effects`: action resolution effects.

### Ability names and ids

Every card-authored ability carries its printed `name` (for example `GLEAM AND GLOW`); a missing name fails validation with `missing-ability-name`. Only engine-synthesized abilities, such as the Support trigger a keyword produces, omit it.

The ability `id` is derived from the name unless set explicitly (`AbilityId::from_name`): lowercased, apostrophes dropped, each run of other non-alphanumeric characters becomes one underscore, and leading or trailing underscores are trimmed. `YOU GOT A PROBLEM?` becomes `you_got_a_problem` and `THAT'S NO BLIZZARD` becomes `thats_no_blizzard`. Grants and references resolve either the explicit id or the derived one. Two abilities of one definition whose names derive the same id fail with `duplicate-ability-name`.

### Printed text

Printed text is stored where it is printed:

- Each ability has an optional `text` holding that ability's rules text (without the name).
- `CardDefinition.text` is only an action's effect text. The field is omitted when empty, and a non-action definition that sets it is rejected with `misplaced-card-text`.
- Keyword reminder text is generated from the typed keyword (`keyword_reminder_text`, which uses the card name to complete same-name Shift wording) and never stored.
- Every song's singing reminder is generated from the song's cost (`song_reminder_text`) and never stored.

`CardDefinition::rules_text()` assembles the full printed text, one line per block: the song reminder, each keyword with its generated reminder, each ability's printed line (name, then text), then the action's `text`. It is display and audit data; the engine never reads it.

### Triggered ability conditions and triggers

A triggered ability has one optional `condition` plus a `condition_timing`:

| `condition_timing` | The condition is checked |
| --- | --- |
| `AtTrigger` (default) | when the trigger is queued |
| `AtResolution` | when the ability resolves |
| `Intervening` | at queue time and again at resolution |

The legacy `guard` and `resolution_condition` fields are version-1 input only. A version-2 file that sets either is rejected with `legacy-ability-condition`; `lorcana-cli migrate` maps an identical pair to `Intervening` and refuses a pair whose expressions differ (`divergent-ability-condition`) or a card that sets `condition` together with the pair (`mixed-ability-condition`).

`trigger` is the primary trigger and `triggers` lists additional ones. Each occurrence is an independent trigger opportunity of the same named ability, so "when you play this character and whenever she quests" is one ability. Listing the same trigger twice fails with `duplicate-ability-trigger`.

Triggers are typed event predicates (see [expression semantics](expression-semantics.md#trigger-semantics)). A `CardPlayed` trigger's filter can also require the named play option the play used (`play: Some(Shift)` encodes "if you used Shift to play them") or exclude the watching card itself (`source: OtherThanSource` encodes "whenever you play **another** item"), and `ObjectReadied` triggers fire when the source card is readied, scoped to who readied it. Damage is watchable the same way: `CharacterDamaged { card, victim }` fires on `DamageDealt` events (the `victim` scope reads the damaged card's **owner**, because the event's controller is the damage source's controller), and `DamageRemoved { card, player }` fires on `DamageRemoved` events, whose controller is the remover. On both, `card` accepts only `Source`/`ThisCard` — anything else is rejected with `invalid-trigger-scope` because it could never match. Discards are watchable with `CardDiscarded { filter, player }`: the `player` scope reads the discarded card's **owner** (the event's controller is the discarding effect), and the filter matches printed data only.

### "Leaves play" wordings

Banishments record `EventKind::Banished` (or `CharacterBanishedInChallenge`
in a challenge), which `CardLeftPlay` deliberately does **not** match.
"When X leaves play" is therefore encoded as one ability with two
independent trigger occurrences — `CharacterBanished(source: Source)` plus
`CardLeftPlay(card: Some(Source))` — as `cards/merlin-crab.ron` does.
Folding banishment into `CardLeftPlay` is **not** wanted: existing dual
encodings would double-fire on every banishment.

### Static targets and play restrictions

A static ability's `target` is typed: `Source` ("this character"), `Query(..)` (a zone query, with `exclude: Source` for "your other characters"), or `AnyOf([query, ..])` — the modifier applies when at least one sub-query matches, so "Prince, Princess, King, or Queen characters get +1 {S}" is one named static with four single-classification sub-queries instead of four same-named statics (which would fail `duplicate-ability-name`). Each sub-query stays AND-composed internally; an empty `AnyOf` is rejected with `empty-any-of-target`.

A `PreventPlay { players, kind }` static prevents **playing** cards — the
one action the object-scoped `Prevent` cannot name, since the prevented
card is not in play yet. "While this character is exerted and you have no
cards in your hand, opponents can't play actions" (Tiana – Celebrating
Princess, CR 1.2.2's supersession example) is one static: the `condition`
carries the while-clauses, `players: Opponent` scopes the denied players
from the source's controller (`You`/`Opponent`/`Any`; the iterated player
and binding owners never resolve on a static and fail validation), and
`kind: Action` names the denied kind. Both play paths check the prevention
at declaration — a hand play is rejected with `play-prevented`, an
effect-initiated play fails as a play-restriction violation — and like
every continuous static it exists exactly while the source is in play and
the condition holds.

An effect-initiated play's `restrictions` (see [costs and payments](costs-and-payments.md#effect-initiated-plays)) compose a fixed printed-cost comparison (`printed_cost`) with a relative ceiling: `at_most_cost_of: "binding"` caps the candidate's printed cost at the bound card's printed cost, encoding "play a character with the same cost or less for free" after an earlier clause binds the reference card. `source_zone` names the zone the play comes from (default: the hand; `Deck` for deck-top plays), and the play expression's `enter_exerted: true` marks printed "they enter play exerted" wordings.

A triggered effect may **create a delayed trigger**:
`CreateTrigger { trigger, effect, duration, carry_bindings }`. The
`carry_bindings` list names bindings established earlier in the effect that
the delayed wording's pronouns refer to ("at the end of the turn, banish
**them**"); they are snapshotted at creation and the trigger resolves
against the snapshot. Naming a binding no earlier clause established fails
validation with `unresolved-binding`.

### Replacement applies_to: gating on the challenge's defender

A replacement's `applies_to` may gate on the proposed event's challenge
context. `Predicate::ProposedEventChallenge { role, other }` requires the
replacement's own source to hold `role` in the proposed challenge and the
opposite role's object to match the `other` query — `role: Challenger`
with a `Damaged` opposing-character query encodes "this character
challenges a damaged character". Compose it with
`Predicate::ProposedEvent { kind: DamageDealt, victim }` scoped to the
challenged side (`owner: You`): a challenge proposes **two** damage events
with the same challenge context — the challenger's deal (victim = the
defender) and the defender's deal (victim = the challenger) — and the
owner-scoped victim query is what picks the incoming one. A challenge-gated
rewrite without a scoped victim query (`victim: None`) would rewrite the
defender's incoming damage instead. "Takes no damage" needs no healing
clause: when a replacement applies, the proposed damage is never placed, so
an empty `effect: Sequence([])` rewrite is the honest encoding of a
prevented event.

### Enters-play-exerted markers

A character whose printed text says "This character enters play exerted"
is a **static ability** with `modifier: EntersPlayExerted`. The play paths
honor the marker when the marked card enters play — hand plays, Shift
entries, and effect-initiated plays alike — as the same enter-play state
Bodyguard's optional exerted entry uses; it is not a continuous modifier
and has no effect while the card is in play. The marker must be an
unconditional, while-source-in-play static on a character: a conditional or
time-limited form fails validation with `invalid-entry-marker`, and a
non-character carrier fails with `character-only-operation`.

### Granting complete abilities

`GrantAbility { target, ability, duration }` grants a named complete ability the granting card itself defines; the granted body resolves from the granting card's definition at grant time, so the grant keeps resolving after the granter leaves play, and naming an ability the card does not define is a loud resolution error. A granted **triggered** ability on a character triggers like a printed one with the bearer as its source; a "your characters gain … this turn" wording grants with `duration: ThisTurn`.

A **static** `GrantAbility { target, ability }` (inside `StaticAbility`) is
the continuous form: bearers may activate the named **activated** ability
while the static's source is in play and its condition holds, with the
bearer set re-evaluated from current state at every activation. The
referenced ability is a **grant payload**: written with an explicit `id`
and an empty printed `name` (`name: Some("")`), marking that the card
defines it only so grants can carry it — the empty name keeps it out of
the printed-ability surface, and activating it on an object is legal
exactly when an active static grant covers that object. The payload must
be an activated ability on the same definition, or validation fails with
`unresolved-ability-reference`.

An empty printed name alone does not make an ability a grant payload: what
marks it is the grant on the same definition that references it. An
empty-named activated ability **no** grant on its definition references is
an unnamed printed ability of the card itself — Sword in the Stone's
"{E}, 2 {I}: chosen character gets +1 {S} …" prints no ability name — and
activates directly, paying its cost like any named ability. The engine
derives the distinction at activation time, so no encoding-side marker is
needed.

A **multi-keyword** static grant, `GrantKeywords { target, keywords }`,
expresses one printed static that grants several keywords — "gains
Resist +1 and Ward" — without splitting it into same-named abilities; the
list must be non-empty (`empty-keyword-grant`).

### Named selectors and inline selections

Wherever a `CardQuery` appears, RON accepts either an explicit `CardQuery(..)` or a named selector: `AnyCharacter`, `YourCharacter`, `OpposingCharacter`, `YourHand`, `YourDeck`, `YourDiscardItems` (`NamedSelector`). The loader expands the name to the explicit query, so the engine only sees explicit queries. When a query equals a selector's expansion, serialization writes the selector name back, which keeps ownership words visible in canonical card files.

A query over in-play characters can carry a `state` filter: `Ready`,
`Exerted`, `Damaged`, `Undamaged`, or `ChallengedThisTurn` (the character
was the defender of a challenge declared this turn — "Banish chosen
character who was challenged this turn"). State filters read live object
state, so they require the queried cards to be in play.

A single-target effect may take `target: Select(CardSelection(..))` directly. The selection is its own single-use binding and cannot be referenced later; reuse across steps still goes through `Select(selection: .., bind: "name")` and `Referenced(Binding("name"))`.

### Play options

A song gets its Sing play option from the song kind (`Action(song: true)`). Listing an explicit Sing option on a song fails with `redundant-play-option`. Other play options stay explicit.

### Unencoded placeholders

`AbilityExpr::Unencoded { name, kind, text }` and `EffectExpr::Unencoded { text }` record a printed ability that is not encoded yet. `kind` is `Triggered`, `Activated`, `Static`, or `Replacement`. A placeholder loads in lenient mode so an in-progress set can be tested, and validation reports each one with `unencoded-ability`, naming the card and the ability. Strict loading fails on it.

## Deck legality

Deck construction is a separate policy, not scattered checks
([`legality.rs`](../crates/lorcana-cards/src/legality.rs)). The Constructed
defaults encode CR 1.10.1.1: at least 60 cards, no maximum, at most 4 copies
per full printed name, at most two selected inks, no banned cards. Copy
counting uses the full name, so errata siblings that share a full name share
a limit. Validation produces typed diagnostics with stable codes:
`deck-size`, `copy-limit`, `ink-color`, `not-legal-in-format`,
`banned-in-format`, `rule-modifier-cycle`.

A definition can declare a deck copy limit for itself with the additive
`deck_copy_limit` field (`CardDefinition` in
[`schema.rs`](../crates/lorcana-core/src/schema.rs)): 99 Puppies' "You may
have up to 99 copies of this card in your deck" (CR 1.10.1.3) is authored as
`deck_copy_limit: Some(99)`. An absent field keeps the format default, and a
declared limit must be at least one. Deck legality enforces the declared
limit per full printed name — errata siblings sharing the name share the
allowance — and it participates in the same modifier resolution as other
card-defined adjustments: it applies only while the card passes every check
the limit does not relax (format status and inks), so a foreign-ink carrier
grants no relaxation, and it merges with any other active override, the most
permissive winning. No `card_modifications` entry is needed for it.

Legality is format-relative. A dated, content-hashed snapshot per format
(`fixtures/formats/<format>.ron`, generated by
`scripts/gen-format-snapshots.py` from the pinned Lorcast data) assigns every
definition a status of `legal`, `not_legal` (rotated or never printed in the
format), or `banned`; the loader verifies the content hash and fails loudly
on mismatch. Every recorded game names the snapshot hash it was played under
(see [ai-arena.md](ai-arena.md)).

Cards may adjust deck-construction rules (CR 1.10.1.3); see
[future-compatibility.md](future-compatibility.md#deck-building-rule-modifiers).

## Validation

`lorcana-cards` performs structural and semantic validation across card files and set manifests.

### Structural validation

- Valid RON syntax.
- No unknown fields.
- Filename stem equals the definition `id`.
- Printings file stem equals its set manifest's stem plus `-printings`.
- Unique `id` within the registry.
- Unique set plus collector-number combinations where required.
- Every printings file pairs with a set that has a manifest.
- Every printing references a definition that has a card file.
- Every definition has a printing in some set printings file.
- Required fields present.
- Numeric bounds sensible for card characteristics and costs.
- Valid classifications and ink types.
- Valid card kind combinations.
- `song: true` only on actions.
- Version-2 authoring shape (checked on the file as written, before load-time expansion): every ability is named, no triggered ability uses the legacy condition pair, no song lists a Sing option, and only an action carries definition-level `text`.

The concrete numeric bounds are: ink cost `0..=10`, printed character
statistics `0..=99`, keyword parameters positive, a declared deck copy limit
at least one, and release dates
`YYYY-MM-DD`-shaped with month `01..=12` and day `01..=31`. Classification
values must be in the allowed-value registry, and a Shift cost must not be
free — free play is its own play option, not an empty cost expression.

### Semantic validation

- Selector references resolve to known bindings.
- Effect result references exist.
- Card kinds have only legal statistics.
- Character-only operations are not used by actions or items.
- Keyword parameters are valid.
- Costs are structurally valid.
- Trigger conditions have valid references.
- Durations have valid player, turn, and condition references.
- Unsupported card kinds or effect variants fail clearly.

Validation should produce file paths, line or column information where available, and stable machine-readable error codes.

### Diagnostics added in version 2

| Code | Meaning |
| --- | --- |
| `missing-ability-name` | A card-authored ability has no `name` |
| `legacy-ability-condition` | A version-2 triggered ability uses `guard`/`resolution_condition` |
| `redundant-play-option` | A song lists the Sing option its song kind already provides |
| `misplaced-card-text` | A non-action definition sets `text` |
| `migration-mismatch` | The migration could not rewrite a card without changing its loaded semantics or printed text |
| `unencoded-ability` | A card carries an `Unencoded` placeholder |
| `dangling-definition-reference` | A printing references a definition ID that has no card file |
| `missing-printing` | A definition has no printing in any set printings file |
| `empty-any-of-target` | A static `AnyOf` target lists no alternative queries |
| `proposed-event-outside-replacement` | A proposed-event predicate appears outside a replacement |

### Strictness and the CLI

`CardRegistry::build_with` takes a `Strictness`:

- `Strict` (what `CardRegistry::build` uses) fails on every diagnostic, placeholders included.
- `Lenient` tolerates only `unencoded-ability`; every other diagnostic stays fatal.
- `MigrationInput` is the migration's before-snapshot: version-1 files and manifests load without an unsupported-version error, and placeholders are tolerated as in `Lenient`.

`lorcana-cli validate` loads the catalog leniently and lists the placeholders; with `--strict` it exits non-zero while any exist.

## Schema evolution

- Every card file and set manifest carries `schema_version`; the current version is 2 (`SchemaVersion::CURRENT`).
- Additive fields and variants are preferred.
- Renaming or changing semantics requires a migration and a version bump.
- Unknown future variants must fail validation until their runtime is implemented.
- Do not silently reinterpret old schema versions: the loader rejects version 1 with `unsupported-schema-version` and does not read it.

Version 2 requires ability names, stores text per ability with generated reminders, replaces the `guard`/`resolution_condition` pair with `condition` plus `condition_timing`, derives the Sing option from the song kind, writes named selectors and inline single-use selections, and keeps printings in per-set printings files instead of the card files.

`lorcana-cli migrate` rewrites the pre-split top-level `cards/*.ron` (schema version 1 or 2, with embedded printings) and the set manifest into the current layout: definition files without printings plus one per-set printings file, named after its manifest and sorted by collector number. It writes nothing unless every card migrates, every card's printed text reassembles exactly through `rules_text()` (version-1 input), and the loaded registry is semantically equal before and after — the same effective conditions per timing, effects, keywords, play options, statistics and printings, with every ability id still resolving and every embedded printing reappearing unchanged in the joined per-set view. Otherwise it reports each offending card (`migration-mismatch`, `divergent-ability-condition`, `mixed-ability-condition`) and leaves every file untouched. On success it prints the condition mapping per legacy pair and the cards whose abilities were reordered into printed order.

## Errata and printings

```text
cards/smash.ron                     cards/sets/set-1-printings.ron
├── definition: CardDefinition      └── printings: [PrintingEntry]
│        ↑ referenced by                    # definition ID, collector
└── (no printings)                          # number, language, rarity;
                                            # set number joins from the
                                            # set-1.ron manifest
```

A reprint adds a `PrintingEntry` to the set's printings file and leaves the definition file byte-identical. Errata or a mechanically meaningful wording change creates a new definition file with a revision-suffixed ID while preserving the old definition's identity. Full name, not definition ID, controls deck-copy limits.

When older Set 1 text and later reprint wording differ, record the authoritative interpretation explicitly instead of silently merging them.
