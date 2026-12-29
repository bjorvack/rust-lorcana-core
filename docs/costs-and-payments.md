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
    ExertSource,
    Discard(Selection),
    DiscardBound {
        selection: Selection,
        bind: BindingId,
    },
    Banish(Selection),
    BanishBound {
        selection: Selection,
        bind: BindingId,
    },
    BanishSource,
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

### Named payments

`DiscardBound` is a discard that records the cards it paid under a name: the
planner collects the discarded instances into the payment plan's
`payment_bindings`, and the activation seam seeds them into the resolving
effect context. The ability's effect then reads "the discarded character"
through `PaidWith("discarded")`. A payment reference is historical — the
paid card has usually left play — so a characteristic read on it
(`Stat { of: PaidWith(..) }`) answers from the card's printed definition,
and a binding that does not hold exactly one card, or a definition without
the requested stat, fails loudly. A `PaidWith` name the cost never declared
fails validation (`unresolved-binding`) and evaluation alike.

`BanishBound` is the banish counterpart: "Banish one of your characters with
Reckless to banish chosen character with less {S} than that character." The
planner records the banished instances under the binding together with their
**last-known characteristics** — what they were just before the payment moved
them out of play, effective values and modifiers included
([CR 6.7.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-7)) — because
a comparison against a banished card's strength must answer with the boosted
value the card had in play, not the printed one. Planning is pure, so the
snapshot reads the pre-payment state the plan is validated against
(CR 1.7.6); the seeded binding carries the card set plus that record, and the
`PaidWith` characteristic read answers from the record when one exists and
from the printed definition otherwise. A bound banish selects from the play
zone only — a card that was never in play has no last-known detail — and
shape validation rejects other zones. Where the payment's card kind carries
no characteristics at all (an item), the record holds nothing for the
missing stat and a read of it fails loudly instead of answering zero.

Both bound leaves seed the dependent effect the same way: an activated
ability's payment plan seeds the effect context at activation, and an
embedded `PayThen` clause seeds it from the completed payment record before
the dependent effect resolves. An unpayable bound banish has no payment to
seed: the dependent clause is skipped as a recorded failure while the
remaining independent clauses still resolve
([CR 6.1.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-5-1)).

The atomic variants will grow as official mechanics require them. The algebra cannot predict a wholly new atomic payment mechanic; it can only compose known payment operations.

`ExertSource` and `BanishSource` are source-referencing leaves for activated
abilities such as item exert costs and “banish this item” costs. They are not
selections: another copy of the same card can never satisfy them, and the
planner resolves them from the payment context's source object.

### Paying ink

Official rule [CR 4.3.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-4) fixes how an ink obligation is paid: exert a number of ready ink cards, remove ink drops, or a combination of the two. There are two ink payment resources:

- **Ready ink cards.** Cards enter the inkwell facedown and ready ([CR 7.5.2](https://lorcana.gg/rules/comprehensive-rules/#r-7-5-2)), and the Ready step readies all of a player's ink again ([CR 3.2.1.1](https://lorcana.gg/rules/comprehensive-rules/#r-3-2-1-1)). Exerting an ink card keeps it in the inkwell, exerted, until it is readied again. There is no separate spent-ink ledger.
- **Ink drop counters.** Counters held in the Inkwell and removed to pay ink. They are a distinct resource and do not count as ink ([CR 1.13.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-1-13-1-2)), which is what lets card text distinguish paying ink from removing ink drops for another purpose.

Available ink is therefore the number of ready ink cards plus the removable ink drop counters.

### Drying an ink

Putting a card into the inkwell is the ink turn action (CR 4.2), not a cost payment. The card must be inkable ([CR 4.2.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-2-2)), and the ink action's legality check reads hand-inkability statics: `StaticModifier::HandInkable` grants the property to a scoped player's whole hand, and `StaticModifier::Characteristic` carrying `ModifierCharacteristic::Inkable` over a hand-zone query grants it to every matching hand card ("all cards in your hand count as having ◉"). Both are evaluated per ink action from the in-play statics, so the grant holds exactly while its source is in play and its condition holds.

Ink-cost planning needs no separate inkability read: an ink obligation is paid by exerting ready ink cards already in the inkwell (or removing ink drop counters), and inkwell cards are inkable by construction. The once-per-turn limit and additional allowances (`StaticModifier::AdditionalInk`) live on the turn action, outside the payment algebra.

### Counters

Official rule [CR 1.13.1](https://lorcana.gg/rules/comprehensive-rules/#r-1-13-1) defines exactly two counter kinds: damage counters on characters and locations, and ink drop counters in the Inkwell. `RemoveCounters` validates against these kinds; an unsupported counter kind fails loudly instead of degrading to a no-op.

### `All`

`All` means every child obligation must be paid. Payment order is irrelevant.

For example:

```ron
cost: All([
    Ink(Fixed(1)),
    ExertSource,
    BanishSource,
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
        ExertSource,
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

Payment modifiers must not rewrite the configured `CostExpr`. A Lantern reducing the amount paid does not change the character’s printed ink cost. This mirrors the official model: a cost can't be changed, and adjustments to the total amount paid are payment modifiers ([CR 1.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-4)); the total cost is the ink cost or alternate cost plus any payment modifiers ([CR 4.3.2.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-3)).

Payment modifiers are floating, duration-bound state ("the next character you play this turn"), not card characteristics:

- They apply to alternate-cost plays, including free plays, and are consumed by that play even when the reduced amount is never paid ([CR 4.3.6](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-6)).
- A modifier is self-referential when it applies to playing its own card from any zone; otherwise it functions only while its source is in play ([CR 4.3.6](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-6)).
- Effects that change how a cost is paid, such as Singer, do not change the ink cost ([CR 4.3.5](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-5)); Singer N counts as cost N only while singing, and "counts as having +N cost to sing songs" effects combine with Singer ([CR 8.11.1](https://lorcana.gg/rules/comprehensive-rules/#r-8-11-1)–[CR 8.11.3](https://lorcana.gg/rules/comprehensive-rules/#r-8-11-3)).

Three modifier origins are implemented:

- **Runtime-created** (`CreatePaymentReduction`): a floating, duration-bound state entry. It waits for the next matching play — including an effect-initiated one — is consumed by that play even when free, and is removed at its duration boundary otherwise. An optional activation condition is re-evaluated while the reduction is pending, state-only against the object that created it: the reduction applies only while the condition holds; otherwise it applies no discount and is not consumed, and expires without effect at its duration boundary if the condition never holds again. The condition's source-scoped reads ("a character here") resolve against the creating object, and semantic validation rejects conditions whose scopes cannot resolve at quotation time.
- **Continuous static** (`StaticModifier::PaymentReduction` targeting `Cards`): evaluated at quotation time while its source is in play and its condition holds. It is never stored and never consumed; it exists exactly while its qualification holds.
- **Self-referential static** (`PaymentReductionTarget::ThisCard`): printed on the candidate itself and functional while that card sits in the non-Play zone it is played from ([CR 4.3.6](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-6)).

All three adjust the quoted amount paid only; the card definition's printed cost stays untouched, so cost filters and cost-bounded legality keep reading the printed value.

## Payment planner

The planner should:

1. Select a `OneOf` branch where required.
2. Flatten nested `All` nodes.
3. Request required selections.
4. Determine a valid payment order.
5. Reserve resources and selected cards.
6. Apply the payment atomically.
7. Emit payment events and bindings only after the whole payment succeeds.

Ordering differs by context. Costs attached to a turn action can be paid in any order but must be paid in full ([CR 4.3.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-4)). Inside a resolving effect, requirement ink is paid first, then selections are made, then limiters are checked ([CR 6.7.3.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-3-1)–[CR 6.7.3.3](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-3-3)), and effect instructions run in the order written ([CR 6.7.2.3](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-2-3)).

If any obligation fails, the attempted payment rolls back, mirroring the official undo rules: an illegal action is undone and all payments are undone ([CR 1.7.6](https://lorcana.gg/rules/comprehensive-rules/#r-1-7-6)), and a failed ink payment readies the ink that was exerted ([CR 1.7.7](https://lorcana.gg/rules/comprehensive-rules/#r-1-7-7)). Because some actions cannot be undone, such as shuffling or revealing, irreversible operations are committed only after the whole plan succeeds ([CR 1.7.6.2](https://lorcana.gg/rules/comprehensive-rules/#r-1-7-6-2)). A failed payment must not leave partial exertions, discards, banishes, or counter removals behind.

Exert eligibility comes from the paying context: exerting always requires a ready card, and activating an ability or singing additionally requires a dry character ([CR 1.7.5](https://lorcana.gg/rules/comprehensive-rules/#r-1-7-5), [CR 3.2.2.1](https://lorcana.gg/rules/comprehensive-rules/#r-3-2-2-1), [CR 4.4.2.1](https://lorcana.gg/rules/comprehensive-rules/#r-4-4-2-1)).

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

A player announces how they intend to play the card and, if multiple alternate costs could apply, chooses one and ignores the others ([CR 4.3.2.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-2)).

### Free play

“Free” is not merely `CostExpr::None`. Under current Comprehensive Rules 2.3.0, playing a card for free ignores all costs and cannot be combined with another alternate cost. See [CR 1.5.5.3](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-5-3) and [CR 6.1.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-7).

Older release notes may describe different free-play behavior. Always check against the current rules baseline.

Free ability use is narrower: using an activated ability "for free" ignores all costs except the exert symbol ([CR 1.5.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-5-4), [CR 6.1.7.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-7-1)). The payment model therefore distinguishes free card play from free ability use.

### Effect-initiated plays

`EffectExpr::PlayCards` plays bound cards through the same payment algebra and entered-play event shape as turn-action plays (CR 1.5.5.3):

- **Cost modes.** `Normal` pays the printed cost with `PaymentPurpose::PlayCard`; `Free` records an alternate-cost payment of zero; `AlternateCost` pays a configured expression. Applicable payment modifiers are consumed by a normal nested play exactly as by a turn-action play. The play event's cause is the ability, so play triggers queue from an effect-initiated play exactly as from a turn action.
- **Typed restrictions.** A kind filter, required classifications, a printed-cost bound, and a bound printed-cost ceiling (`at_most_cost_of`: the candidate's printed cost must not exceed a single bound card's printed cost) travel on the effect as `EffectPlayRestrictions`, and the source zone is typed (Set 1 plays from the hand; other zones are a loud engine error). The play seam validates every candidate against the restrictions before any candidate pays or moves, so an illegal candidate is a typed refusal with no partial state. A missing or multi-card ceiling binding is a loud error, never a widened bound. Legality reads the printed cost, never the amount paid ([CR 1.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-4), [CR 4.3.5](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-5)).
- **No partial state.** An unpayable nested play fails the resolution loudly before the card moves; declining a wrapping optional clause records no payment and no zone change.

### Shift

Shift should not be encoded as a simple integer. The conceptual model is:

```text
ShiftAbility
├── cost: CostExpr
├── target_requirement: ShiftTargetRequirement
└── additional_behavior
```

Set 1 uses ink costs and same-name targets. Set 4 adds discard costs (`Shift: Discard a song card`), alternative ink-drop-removal costs (`Shift Remove 2 ink drops`, explicitly not paying ink), and either-name targets (`"named Flotsam or Jetsam"` via `ShiftTargetRequirement::Named`, including dual-named `also_named` matches). The importer checks the generated keyword reminder against the printed Shift line verbatim so a cost qualifier or target word can never be silently dropped. Later cards use classification targets, universal targets, duo targets, temporary return behavior, and non-character targets; those variants remain loud import blockers until their runtime prerequisites exist. The model should not assume all Shift costs are ink.

The additional behavior is concrete: a shifted character enters play exerted, dry, or drying according to the card it covers ([CR 8.10.2](https://lorcana.gg/rules/comprehensive-rules/#r-8-10-2)–[CR 8.10.4](https://lorcana.gg/rules/comprehensive-rules/#r-8-10-4)) and retains the target's damage ([CR 8.10.6](https://lorcana.gg/rules/comprehensive-rules/#r-8-10-6)). Duo Shift and Combo Shift later require two targets ([CR 8.10.8.3](https://lorcana.gg/rules/comprehensive-rules/#r-8-10-8-3)), so the target requirement must stay extensible beyond a single card.

### Singing

A song's special rule is "exert a character with ink cost N or greater", where N is the song's ink cost ([CR 5.4.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-5-4-4-2)). The singer must be ready and dry ([CR 3.2.2.1](https://lorcana.gg/rules/comprehensive-rules/#r-3-2-2-1)). Singer N means the character counts as cost N only while singing ([CR 8.11.1](https://lorcana.gg/rules/comprehensive-rules/#r-8-11-1)), and "counts as having +N cost to sing songs" effects combine with Singer to form the effective singing cost ([CR 8.11.3](https://lorcana.gg/rules/comprehensive-rules/#r-8-11-3)). Sing Together later extends this to multiple characters and teammates. The first runtime only implements Set 1 singing behavior.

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

Official rules [CR 6.1.5](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-5) define sequential effects such as “A to B” and “A. If you do, B.” If part [A] cannot be completely performed, the effect cannot continue in sequence ([CR 6.1.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-5-1)).

A failed `PayThen` must not execute its dependent effect, but other independent clauses in the same ability still resolve where the rules allow. When a requirement combines an ink cost with a selection, the ink is paid first and the selection is checked against its limiters afterward ([CR 6.7.3.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-3-1)–[CR 6.7.3.3](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-3-3)).

## Turn-action costs

The same cost algebra can represent additional costs attached to:

- quest,
- challenge,
- moving a character,
- playing a card,
- using an activated ability,
- keyword-driven actions.

The relevant turn-action rule collects and validates these costs. There should be no card-specific cost checks. The quest and challenge processes officially pay "any costs required" during their steps ([CR 4.5.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-5-1-2), [CR 4.6.4.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-4-3)), confirming collection is generic.

## Test matrix

The payment implementation must cover at least:

- single ink costs,
- ink paid by exerting ready ink cards,
- ink paid by removing ink drop counters,
- ink paid by a combination of both,
- ink plus exert,
- ink plus discard,
- ink plus banish,
- multiple banishes,
- nested `All`,
- nested `OneOf`,
- invalid duplicate payment obligations,
- payment-order independence,
- full rollback on failure,
- failed payment un-exerts tentatively spent ink,
- `PayThen` failure semantics,
- requirement ink paid before dependent selections,
- cost reductions versus printed cost,
- a payment modifier applied to an alternate-cost or free play,
- Shift costs that are not ink,
- singing costs,
- exert eligibility for ready and dry characters,
- free play,
- free ability use that still pays exert,
- cost-produced bindings,
- payment-purpose history distinguishing ink cards from ink drop counters.

Each test should use representative official cards where possible and cite the relevant rule or card example.

## Implemented planner

The planner lives in `crates/lorcana-core/src/state/planner.rs`. The test names below map one-to-one onto the matrix entries above.

### Pipeline

`plan_payment` quotes the cost twice — once with modifiers (`quote_cost`) and once without (`quote_declared_cost`) — selects a `OneOf` branch, flattens nested `All` nodes, resolves selections, reserves resources, and returns an ordered [`PaymentPlan`]. `commit_payment` clones the state, applies the plan, emits one `PaymentApplied` event, appends a [`PaymentRecord`] to `GameState::payments.history`, and swaps the state in only on success. Any failure drops the candidate clone, which is what makes rollback total, including un-exerting tentatively spent ink.

Operation order is deterministic: ink obligations first, then identity-claiming actions in leaf order. This encodes requirement ink being paid before dependent selections are checked (CR 6.7.3.1–6.7.3.3) inside an otherwise unordered set.

### Choice seam

The planner requests player decisions through the `PaymentChoices` trait; `DeterministicChoices` is the headless default:

- **Branches**: `None` means the planner tries `OneOf` branches in order and pays the first payable one; an explicit index must plan or the payment fails.
- **Selections**: the minimal legal quantity in candidate order.
- **Ink**: `choose_ink_payment` receives the ready ink cards (inkwell order) and the removable ink drop counters, and returns which cards to exert and how many counters to remove. The planner verifies the answer covers the obligation exactly and that exerted cards are distinct and ready.

### Reservations

One payment cannot satisfy two obligations (CR 1.5.3): planning tracks reserved ink cards, reserved ink drop counters, and identity-claimed card instances. Two exert leaves with different queries but overlapping candidates therefore fail at plan time even when the static shape check passes, and two ink leaves cannot share one ink card.

### Scope limits that fail loudly

- **Counter costs** support only ink drop counters. Damage counters are an official kind, but the cost shape (`CounterSelection`) carries no target object, so a damage-counter cost is rejected instead of guessing a target (CR 1.13.1).
- **Query filters** beyond zone, owner, kind, and (in play) state are rejected: name, classifications, inks, stat, group, and stack-position filters are not yet resolvable by the planner.
- **`Placement::Bottom`** card moves are rejected; the state mover only places on top today.

### Payment purposes

`PaymentPurpose` gained two variants: `TurnAction` for additional costs attached to core turn actions, and `EffectCost` for `PayThen` clauses during resolution. Play purposes (`PlayCard`, `PlayAction`, `AlternateCost`) consume applicable payment modifiers on commit — including free plays, where the reduced amount is never paid (CR 4.3.6); effect and turn-action payments do not consume play modifiers.

### Player lore

Lore totals now live on `GameState` (`lore`, `lore_of`, `gain_lore`), so a `LoseLore` obligation is a real state change floored at zero, recorded in the payment record.

### Singing and Shift

`singing_candidates` returns the controller's ready, dry characters whose effective singing cost meets the song's cost; `effective_singing_cost` implements Singer N counting as cost N only while singing (CR 8.11.1), and the state-aware `effective_singing_cost_of` prefers a printed Singer over an active granted Singer before falling back to the printed ink cost. "Counts as +N to sing songs" effects are not modeled yet. `shift_targets` enforces the keyword's target requirement (same-name for Set 1, either-name `Named` and classification/any for later sets), and the Shift cost — ink, discard, or ink-drop removal — is planned through the shared algebra. Free ability use strips every obligation except exert from the ability cost (CR 1.5.5.4); both selected exerts and `ExertSource` are retained.
