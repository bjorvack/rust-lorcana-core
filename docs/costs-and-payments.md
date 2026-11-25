# Costs and payments

Costs are a small algebra, not a list of side effects. The same representation should describe activated abilities, alternate play costs, embedded effect costs, additional turn-action costs, and keyword costs.

## Cost algebra

Use two combinators and atomic payment leaves:

```rust
enum CostExpr {
    None,
    All(Vec<CostExpr>),
    OneOf(Vec<CostExpr>),

    Ink(ValueExpr),
    Exert(Selection),
    Discard(Selection),
    Banish(Selection),
    MoveCards {
        cards: Selection,
        destination: Zone,
        placement: Placement,
    },
    RemoveCounters(CounterSelection),
    LoseLore {
        player: PlayerSelector,
        amount: ValueExpr,
    },
}
```

The atomic variants will grow as official mechanics require them. The algebra cannot predict a wholly new atomic payment mechanic; it can only compose known payment operations.

### `All`

`All` means every child obligation must be paid. Payment order is irrelevant.

For example:

```ron
cost: All([
    Ink(Fixed(1)),
    Exert(ThisCard),
    Banish(ThisCard),
])
```

This can succeed by exerting first and then banishing. It cannot use one exertion to satisfy two separate exert obligations.

Official rule [CR 4.3.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-4) allows costs to be paid in any order but requires them to be paid in full. Official rule [CR 1.5.3](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-3) states that each payment applies to only one cost.

### `OneOf`

`OneOf` chooses one complete branch. It is useful inside an ability whose text explicitly offers alternative payments.

```ron
cost: OneOf([
    All([
        Ink(Fixed(2)),
        Exert(ThisCard),
    ]),
    Discard(Cards(
        query: CardQuery(
            zone: Hand,
            owner: You,
            card_type: Character,
        ),
        quantity: Exactly(1),
    )),
])
```

Alternate play costs such as normal cost, Shift, singing, and free play should usually be separate `PlayOption`s rather than one giant `OneOf`.

## Separate declaration, quote, and plan

Keep these concepts distinct:

```text
CostExpr        What the card declares
PaymentQuote    Cost after applicable payment modifiers or waivers
PaymentPlan     Concrete cards and resources selected to satisfy the quote
```

Payment modifiers must not rewrite the configured `CostExpr`. A Lantern reducing the amount paid does not change the character’s printed ink cost.

## Payment planner

The planner should:

1. Select a `OneOf` branch where required.
2. Flatten nested `All` nodes.
3. Request required selections.
4. Determine a valid payment order.
5. Reserve resources and selected cards.
6. Apply the payment atomically.
7. Emit payment events and bindings only after the whole payment succeeds.

If any obligation fails, the attempted payment rolls back. A failed payment must not leave partial exertions, discards, banishes, or counter removals behind.

### Cost-produced context

A completed `PaymentPlan` must be available to the effect that follows it. Costs can produce references and history used later.

Examples:

- **I2I** refers to “2 or more characters sang this song.”
- **Merlin’s Wand** reveals two same-named cards as a cost, then reduces the next card with that name.
- **Mother Gothel – Knows What’s Best** deals damage as a cost, then gives that character Challenger.
- **Intense Research** checks whether an ink drop was used to play the action.
- **Baymax – Amped Up** removes ink drops as a Shift cost, explicitly not as paying ink.

A payment record should include:

```text
PaymentRecord
├── selected cards and players
├── atomic payment operations
├── payment purpose
├── resources consumed
├── counters removed
├── source play/ability context
└── generated bindings
```

## Alternate costs

Normal play, Shift, singing, and free play are separate play options:

```text
PlayOption
├── kind: Normal | Shift(...) | Sing | Free | ...
├── cost: CostExpr
└── requirements
```

A player chooses one alternate cost and ignores the others.

### Free play

“Free” is not merely `CostExpr::None`. Under current Comprehensive Rules 2.3.0, playing a card for free ignores all costs and cannot be combined with another alternate cost. See [CR 1.5.5.3](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-5-3) and [CR 6.1.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-7).

Older release notes may describe different free-play behavior. Always check against the current rules baseline.

### Shift

Shift should not be encoded as a simple integer. The conceptual model is:

```text
ShiftAbility
├── cost: CostExpr
├── target_requirement: ShiftTargetRequirement
└── additional_behavior
```

Set 1 uses ink costs and same-name targets. Later cards use discard costs, classification targets, universal targets, duo targets, temporary return behavior, and non-character targets. The model should not assume all Shift costs are ink.

### Singing

Singing is an alternate cost that exerts an eligible character. Singer modifies that character’s effective singing cost. Sing Together later extends this to multiple characters and teammates. The first runtime only implements Set 1 singing behavior.

## Costs inside effects

Use the same `CostExpr` inside effects:

```rust
EffectExpr::PayThen {
    cost: CostExpr,
    effect: Box<EffectExpr>,
}
```

Timing differs by context:

| Context | When paid | If it cannot be paid |
| --- | --- | --- |
| Activated ability | Before its effect | Ability cannot be activated |
| Playing a card | During the play process | Card cannot be played that way |
| `PayThen` effect | During effect resolution | Dependent effect does not happen |
| Optional `PayThen` | During effect resolution | Treated like declining the option |

Official rules [CR 6.1.5](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-5) define sequential effects such as “A to B” and “A. If you do, B.”

A failed `PayThen` must not execute its dependent effect, but other independent clauses in the same ability still resolve where the rules allow.

## Turn-action costs

The same cost algebra can represent additional costs attached to:

- quest,
- challenge,
- moving a character,
- playing a card,
- using an activated ability,
- keyword-driven actions.

The relevant turn-action rule collects and validates these costs. There should be no card-specific cost checks.

## Test matrix

The payment implementation must cover at least:

- single ink costs,
- ink plus exert,
- ink plus discard,
- ink plus banish,
- multiple banishes,
- nested `All`,
- nested `OneOf`,
- invalid duplicate payment obligations,
- payment-order independence,
- full rollback on failure,
- `PayThen` failure semantics,
- cost reductions versus printed cost,
- Shift costs that are not ink,
- singing costs,
- free play,
- cost-produced bindings,
- payment-purpose history.

Each test should use representative official cards where possible and cite the relevant rule or card example.
