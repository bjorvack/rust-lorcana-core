# Card schema

Card definitions are authored in RON and loaded into a validated registry. The schema is versioned, strongly typed, and composable.

The examples below are target syntax for schema version 1. Exact field names may be refined before implementation, but the structural principles are stable.

## Principles

1. **One card, one definition.** The card’s mechanics are represented once, not split across special cases.
2. **Names and inks are collections.** This future-proofs dual-named and dual-ink cards.
3. **Kind determines required statistics.** A character must have strength, willpower, and lore; an action must not.
4. **Rules text is not behavior.** The `text` field is for display and audit.
5. **Unknown fields fail.** Typos must be caught during validation.
6. **All effects are typed AST nodes.** The engine does not interpret prose.

## Identity

| Field | Meaning |
| --- | --- |
| `schema_version` | Version of the RON schema and AST semantics |
| `id` | Stable gameplay definition identifier, independent of printing |
| `set` | Initial release set |
| `collector_number` | Printing metadata |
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
    Location {
        move_cost: i32,
        willpower: i32,
        lore: i32,
    },
}
```

The first runtime only supports `Character`, `Action`, and `Item`. The `Location` variant is a future-compatibility placeholder and must fail validation until location behavior is implemented.

Classifications are validated string values or a validated newtype, not a closed Rust enum. Official classifications grow over time and should not force an engine change.

## Example action

A target syntax for Smash is:

```ron
CardDef(
    schema_version: 1,
    id: "tfc-200",
    set: 1,
    collector_number: 200,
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
            amount: Fixed(3),
            target: Choose(
                query: CardQuery(
                    zone: Play,
                    owner: Any,
                    card_type: Character,
                ),
                count: Exactly(1),
            ),
        ),
    ],
)
```

The `Choose` operation happens during effect resolution, not when the action is announced.

## Example character ability

A triggered ability can compose selectors, values, optional effects, and result bindings:

```ron
abilities: [
    Triggered(
        name: Some("Gleam and Glow"),
        on: ThisCardPlayed,
        condition: None,
        effect: Sequence([
            Optional(
                RemoveDamage(
                    target: Choose(
                        query: CardQuery(
                            zone: Play,
                            owner: You,
                            card_type: Character,
                        ),
                        count: Exactly(1),
                    ),
                    amount: UpTo(Fixed(3)),
                    bind_result: "damage_removed",
                ),
            ),
            Draw(
                count: ActualOutcome(
                    binding: "damage_removed",
                    metric: AmountRemoved,
                ),
            ),
        ]),
    ),
]
```

This example shows the target Rapunzel – Gifted with Healing pattern: the number drawn depends on the actual damage removed, not on the configured maximum.

## Abilities and effects

A card has:

- `keywords`: keyword instances such as Rush, Ward, Bodyguard, Support, Shift, and Singer.
- `abilities`: triggered, activated, and static abilities.
- `effects`: action resolution effects.

Keyword and story ability names should be represented as metadata or stable local IDs. Some later cards reference a named ability, so a named ability should not be treated as pure display metadata forever.

## Validation

`lorcana-cards` must perform both structural and semantic validation.

### Structural validation

- Valid RON syntax.
- No unknown fields.
- Unique `id` within the registry.
- Unique set plus collector-number combinations where required.
- Required fields present.
- Numeric bounds sensible for card characteristics and costs.
- Valid classifications and ink types.
- Valid card kind combinations.
- `song: true` only on actions.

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

- Every card file carries `schema_version`.
- Additive fields and variants are preferred.
- Renaming or changing semantics requires a migration and a version bump.
- Unknown future variants must fail validation until their runtime is implemented.
- Do not silently reinterpret old schema versions.

## Errata and printings

The initial schema can treat the collector number as printing metadata, but gameplay definitions must be separable from physical printings.

Longer term:

```text
CardDefinition
├── gameplay mechanics
└── referenced by one or more Printings
Printing
├── set
├── collector number
├── language
├── rarity
└── source text revision
```

A reprint usually points to the same gameplay definition, but errata or a mechanically meaningful wording change can point to a new definition. Deck-copy rules use full name, not gameplay definition identity.
