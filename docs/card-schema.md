# Card schema

Card definitions are authored in RON and loaded into a validated registry. The schema is versioned, strongly typed, and composable.

The examples below are target syntax for schema version 1. Exact field names may be refined before implementation, but the structural principles are stable.

## Principles

1. **One card, one definition.** The card's mechanics are represented once, not split across special cases.
2. **Names and inks are collections.** This future-proofs dual-named and dual-ink cards.
3. **Kind determines required statistics.** A character must have strength, willpower, and lore; an action must not.
4. **Rules text is not behavior.** The `text` field is for display and audit.
5. **Unknown fields fail.** Typos must be caught during validation.
6. **All effects are typed AST nodes.** The engine does not interpret prose.
7. **Identity is set-free.** A definition is identified by its full name, never by set or collector number; sets belong to printings.
8. **Filenames are navigational.** The loader validates that filenames match definition IDs; it never parses them for behavior.

## Files and layout

Card files live flat under `cards/`; set manifests live under `cards/sets/`:

```text
cards/
├── sets/
│   └── set-1.ron
├── a-whole-new-world.ron
├── ariel-spectacular-singer.ron
├── merlins-wand.ron
├── smash.ron
└── sulley-boo-scare-buddies.ron
```

- The filename stem MUST equal the definition `id` inside the file.
- Definition IDs are the slug of the card's full printed name (name plus version for characters).
- Enchanted alternate arts and reprints are printing entries inside the same file, never new files.
- A mechanical errata creates a revision-suffixed sibling file (`…-r2.ron`) with a new definition ID; the original definition keeps its identity.

### Slug algorithm

Lowercase; map Latin-1 Supplement and Latin Extended-A letters to their base letter or ligature spelling (`ā` → `a`, `æ` → `ae`, `ß` → `ss`, `ø` → `o`; uppercase forms lowercase together with them); drop apostrophes (`Merlin's Wand` → `merlins-wand`); drop `&` and join the surrounding names (`Sulley & Boo` → `sulley-boo`); en and em dashes become `-`; strip remaining non-alphanumeric characters (`I2I` stays `i2i`); collapse whitespace and hyphen runs to a single `-`.

No letter is ever dropped silently: an alphabetic character outside ASCII and the mapping table fails slug derivation with the character named (`InvalidDefinitionId.unmapped`), both in Rust (`slug_from_full_name` in `crates/lorcana-core/src/schema.rs`) and in the Python mirror (`slug()` in `scripts/generate-set-one-catalog.py`). A new accented letter in a later set is a one-line table addition.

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

## Sets and printings

Sets are declared once in a manifest and are never duplicated as card metadata. Membership in a set is derived from printings.

```ron
// cards/sets/set-1.ron
SetDef(
    schema_version: 1,
    number: 1,
    code: Some("tfc"),
    name: "The First Chapter",
    release_date: "2023-08-18",
    expected_gameplay_cards: 204,
)
```

`code` is optional display shorthand for documentation and coverage matrices. `expected_gameplay_cards` is informational: the loader does not enforce it, content completion tests do.

Each card file holds one gameplay definition and all of its printings:

```ron
CardFile(
    schema_version: 1,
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
        keywords: [],
        abilities: [],
        effects: [
            DealDamage(
                target: Select(CardSelection(
                    query: CardQuery(zone: Play, owner: Any, card_type: Character),
                    quantity: Exactly(1),
                )),
                amount: Exactly(Fixed(3)),
            ),
        ],
    ),
    printings: [
        Printing(
            set: 1,
            collector_number: 200,
            rarity: Uncommon,
            language: "en",
        ),
    ],
)
```

Rules:

- Every printing carries its set number; a printing referencing a set without a manifest is a validation error.
- Two printings sharing mechanics but differing in set, collector number, language, or rarity remain one definition and stay distinct as printings.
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
    // Reserved for future compatibility; rejected by the first runtime.
    // Locations carry a version like characters: Atlantica - Concert Hall.
    Location {
        version: String,
        move_cost: i32,
        willpower: i32,
        lore: i32,
    },
}
```

The first runtime only supports `Character`, `Action`, and `Item`. The `Location` variant is a future-compatibility placeholder and must fail validation until location behavior is implemented.

Classifications are validated string values or a validated newtype, not a closed Rust enum. Official classifications grow over time and should not force an engine change. Values are checked against an allowed-value registry derived from the implemented sets; unknown values fail validation, and the registry grows additively as later sets are implemented.

The `Choose` operation in the example above happens during effect resolution, not when the action is announced.

## Example character ability

A triggered ability can compose selectors, values, optional effects, and result bindings:

```ron
abilities: [
    Triggered(TriggeredAbility(
        trigger: ThisCardPlayed,
        effect: Sequence([
            RemoveDamage(
                target: Select(CardSelection(
                    query: CardQuery(
                        zone: Play,
                        owner: You,
                        card_type: Character,
                    ),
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
- `abilities`: triggered, activated, and static abilities.
- `effects`: action resolution effects.

Keyword and story ability names should be represented as metadata or stable local IDs. Some later cards reference a named ability, so a named ability should not be treated as pure display metadata forever.

## Validation

`lorcana-cards` performs structural and semantic validation across card files and set manifests.

### Structural validation

- Valid RON syntax.
- No unknown fields.
- Filename stem equals the definition `id`.
- Unique `id` within the registry.
- Unique set plus collector-number combinations where required.
- Every printing references a set that has a manifest.
- Required fields present.
- Numeric bounds sensible for card characteristics and costs.
- Valid classifications and ink types.
- Valid card kind combinations.
- `song: true` only on actions.

The concrete numeric bounds are: ink cost `0..=10`, printed character
statistics `0..=99`, keyword parameters positive, and release dates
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

## Schema evolution

- Every card file and set manifest carries `schema_version`.
- Additive fields and variants are preferred.
- Renaming or changing semantics requires a migration and a version bump.
- Unknown future variants must fail validation until their runtime is implemented.
- Do not silently reinterpret old schema versions.

## Errata and printings

```text
CardFile
├── definition: CardDefinition   # mechanics, identified by full-name slug
│        ↑ referenced by
└── printings: [Printing]        # set, collector number, language, rarity,
                                 # later: source text revision
```

A reprint adds a printing entry to the existing card file. Errata or a mechanically meaningful wording change creates a new definition file with a revision-suffixed ID while preserving the old definition's identity. Full name, not definition ID, controls deck-copy limits.

When older Set 1 text and later reprint wording differ, record the authoritative interpretation explicitly instead of silently merging them.
