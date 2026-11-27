# Expression semantics

This document defines the AST-level vocabulary used by card definitions. It is the bridge between the [card schema](card-schema.md) and the [runtime model](engine-model.md).

The engine must be able to express the official distinction between **what a card asks for** and **what actually happened**.

## Core expression families

| Family | Purpose |
| --- | --- |
| `SelectionExpr` | Ask a player, engine, or RNG to choose cards, players, names, modes, costs, or orderings |
| `ReferenceExpr` | Refer to source, trigger, bound selections, affected objects, payments, or remaining groups |
| `ValueExpr` | Calculate constants, counts, characteristics, outcomes, and history |
| `ConditionExpr` | Evaluate current state, event history, or bound values |
| `EffectExpr` | Sequence, branch, bind, pay, replace, modify, or perform primitive operations |
| `Duration` | Define when generated effects and modifiers end |
| `TriggerExpr` | Define when abilities trigger and how occurrence limits work |
| `EventQuery` | Query past game events with provenance |

These are not interchangeable. In particular, a cost’s unordered `All` is not an effect’s ordered `Sequence`.

## Selections

A selection is more than a card query. It can select:

- cards in a zone,
- players,
- card names,
- effect modes,
- cost branches,
- stack entries,
- counters,
- orderings,
- random hidden-zone cards.

A card selection should include:

```text
CardSelection
├── query: CardQuery
├── quantity: Quantity
├── chooser: PlayerSelector
├── visibility
└── distinct_by
```

A `CardQuery` should support:

- zone,
- owner,
- card type,
- classifications,
- name matching mode,
- ink set,
- state,
- stack position,
- stat comparison,
- bound-group membership.

### Quantities

Use a shared `Quantity` type:

```text
Exactly(n)
UpTo(n)
AtLeast(n)
Between(min, max)
AnyNumber
AllMatching
```

Important distinctions:

- “Up to 2 chosen characters” selects distinct card instances.
- Two separate instances of “chosen” are independent selections and may allow the same object.
- “Any number of characters with total cost 6 or more” has an aggregate constraint.
- “Exactly 4 items named X” is equality, not “at least four”.

### Names

Name selection is not always a card selection. Some effects ask a player to name a card from the card namespace.

Name comparisons need modes:

- `PrintedName`
- `AnyName`

For example, most “a character named Sulley” checks use any-name matching. Some effects compare only the larger printed name and ignore version.

## References

References must be lexical and typed.

Useful references include:

```text
Source
Controller
TriggeringCard
TriggeringPlayer
ThisCard
Binding("chosen")
Binding("singers")
AffectedBy(previous_effect)
RemainderOf("looked_at")
PaidWith(payment)
CardsUnder(stack)
LastKnown(reference)
```

### Why selected is not affected

A selected card may not actually be affected.

For example, a card may say “exert chosen character. If you do, the exerted character cannot ready.” The later reference should be to the successfully exerted character, not merely to whatever the player selected.

Similarly, “the rest” means an earlier group minus objects removed from it.

Therefore effect outcomes must expose both:

- selected objects,
- successfully affected objects.

## Values

A shared `ValueExpr` should be usable for costs, target quantities, damage, healing, draw counts, lore changes, and stat modifiers.

Core value sources:

```text
Fixed(n)
Count(CardQuery)
CountDistinct(projection, group)
Sum(projection, group)
Stat(characteristic, reference)
BoundValue(binding)
ActualOutcome(effect, metric)
EventCount(EventQuery)
EventExists(EventQuery)
Add(a, b)
Subtract(a, b)
Max(a, b)
Min(a, b)
```

### Current, resolved-once, continuous, and historical values

There are at least four timing categories:

| Category | Example | Behavior |
| --- | --- | --- |
| Current state | Strength right now | Evaluated when queried |
| Resolved once | Support amount | Calculated when the ability resolves, then stored |
| Continuous | “+1 Strength for each card in hand” | Recalculated whenever relevant state changes |
| Historical | “If you played a song this turn” | Queried from event history |

A static ability usually remains continuous. A triggered or activated effect usually resolves its value once. The schema should not require authors to choose this manually for every simple effect, but the runtime must make the distinction explicit.

### Negative characteristics

Modifiers should preserve the raw signed value. Effective values may clamp for gameplay purposes.

Example:

```text
Printed Strength:       2
Modifiers:             -5
Raw modified Strength: -3
Effective Strength:     0

Another +2 arrives:
Raw modified Strength: -1
Effective Strength:     0

Another +2 arrives:
Raw modified Strength:  1
Effective Strength:     1
```

Clamping after each modifier would incorrectly erase the prior reduction.

## Conditions

A Boolean algebra is useful for conditions and filters:

```rust
enum ConditionExpr {
    All(Vec<ConditionExpr>),
    Any(Vec<ConditionExpr>),
    Not(Box<ConditionExpr>),
    Predicate(Predicate),
}
```

The same idea supports card queries, static-ability conditions, target restrictions, duration conditions, and deck-building exceptions.

However, not every “and” is a Boolean conjunction. Multiple trigger conditions can mean independent triggers rather than one compound event. See [`Trigger semantics`](#trigger-semantics).

## Effects

The effect AST should include, at minimum:

```text
Sequence
Optional
If
ChooseOne
ChooseModes
PayThen
Bind
ForEachPlayer
ApplyModifier
GrantAbility
CreateTrigger
CreateReplacement
MoveCards
Exert
Ready
DealDamage
PutDamage
RemoveDamage
MoveDamage
GainLore
LoseLore
Draw
Discard
Banish
Reveal
LookAt
Search
Shuffle
```

The exact primitive list will grow. Card-specific variants are not allowed.

### Sequencing

Effects resolve in written order, doing as much as possible. Official rule [CR 6.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-2) treats sentences and clauses as ordered effects.

Sequential effects with costs require `PayThen`, not merely `Sequence`. If the cost cannot be paid, the dependent effect does not happen, while other independent clauses still resolve.

### Optional effects

An optional effect must expose its outcome:

```text
Declined
ChosenButNoEffect
Resolved
```

Some later effects depend on whether any optional clause was chosen, even if it had no game effect. A simple boolean is insufficient.

### Modals

Modal effects need explicit mode selection:

```text
ChooseModes {
    modes: [EffectExpr],
    quantity: Quantity,
}
```

This supports “choose one” and “choose both” without forcing optional effects to simulate modes.

## Ability kinds

The four core ability kinds are:

1. Triggered
2. Activated
3. Static
4. Replacement

Official rule [CR 1.6](https://lorcana.gg/rules/comprehensive-rules/#r-1-6) defines these categories.

A triggered ability should be represented as:

```text
TriggeredAbility
├── trigger: TriggerExpr
├── guard: ConditionExpr
├── resolution_condition: ConditionExpr
├── effect: EffectExpr
└── usage_policy: UsagePolicy
```

An activated ability should be represented as:

```text
ActivatedAbility
├── id: AbilityId
├── cost: CostExpr
├── usage_policy: UsagePolicy
└── effect: EffectExpr
```

A static ability should be represented as:

```text
StaticAbility
├── condition: ConditionExpr
├── duration: Duration
└── effect: RuleModifier
```

## Trigger semantics

Do not conflate the following:

| Concept | Meaning |
| --- | --- |
| Trigger guard | Whether the ability is currently allowed to trigger |
| Resolution condition | Whether its condition is true when it resolves |
| Usage receipt | Whether this particular ability instance fully resolved already |
| Alternative triggers | Each condition independently creates a trigger |
| Compound trigger | One event predicate must be satisfied |
| Floating trigger | Exists outside the bag until its condition occurs |
| Delayed trigger | Exists outside the bag until its specified moment |

Official rules [CR 6.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-2) cover these distinctions.

“Once per turn” checks successful full resolution, not merely whether the trigger entered the bag. See the Port Authority discussion in the [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).

The implementation evaluates guards when the trigger is queued and
resolution conditions when it resolves, and never consumes a receipt by
queueing. Once-per-turn receipts live on game state (keyed per ability
instance or per generated trigger, observable by state checks); once-per-
resolution receipts live in the resolution context. An exhausted receipt
resolves as an explicit, observable no-effect outcome, distinct from not
triggering and from a declined option.

## Durations

Use typed durations:

```text
IndefiniteWhileSourceInPlay
ThisTurn
UntilStartOfNextTurn(player)
DuringNextTurn(player)
While(condition)
UntilConsumed
UntilEvent(event)
```

Duration expiry has official ordering. See [CR 3.4](https://lorcana.gg/rules/comprehensive-rules/#r-3-4) and [CR 6.1.13](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13).

An `UntilEvent` duration watermarks at the generating event when one is recorded, and at creation otherwise — consistently for modifiers and generated effects. Only events strictly after the watermark end the duration, so the generating event itself never ends the effect it created.

A generated effect may outlive the card that generated it. For example, a floating trigger or duration modifier is an `EffectInstance`, not merely a field on the source card.

## Keywords and granted abilities

Keywords are typed instances, not strings:

```text
Bodyguard
Challenger(n)
Evasive
Reckless
Rush
Shift(...)
Singer(n)
Support
Ward
```

Set 1 only implements its own keywords, but later keywords should be additive.

Some cards grant complete quoted abilities, not just keywords. That requires an `AbilityExpr` and a stable local ability ID. Payment modifiers, play permissions, and prevention effects are also typed rule modifiers.

Non-`+N` keywords do not stack. If a duplicate keyword effect applies, the longer-duration instance applies and the other does not. See [CR 8.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-8-1-2).

Implementation decisions that refine the semantics above:

- Runtime keyword grants are `KeywordGrant` records with a typed instance,
  source object, duration, controller, and creation watermark, held on game
  state next to modifiers. Keyword queries (`has_keyword`,
  `challenger_bonus`) derive the effective keyword set from the top card's
  configured keywords plus active grants, so a card leaving play ends its
  grants through the same gained-effects cleanup as modifiers.
- Duplicate non-valued grants deduplicate at grant time: the instance with
  the statically longer duration applies and the other ceases to exist
  (CR 8.1.2). Duration comparison is a documented partial order —
  indefinite outlasts finite, "during next turn" outlasts "until start of
  next turn" and "this turn", "until start of next turn" outlasts "this
  turn" — and equal or incomparable durations keep the incumbent grant.
  Valued keywords such as Challenger keep every instance, each contributing
  its parameter.
- A printed keyword outlasts any finite grant of the same non-valued
  keyword, so queries prefer the configured instance (for example, a
  printed Singer over a granted Singer).
- Ward filters only the target-choice seam of effect resolution: candidates
  controlled by an opponent of the chooser are removed when they carry
  Ward. Effects that do not choose still affect a Ward character
  (CR 8.15.2).
- Support is a triggered ability synthesized when its character quests:
  an optional clause selects another character and applies the questing
  character's current strength as a resolved-once `ThisTurn` modifier.
- Challenge legality consults keywords at the turn-action seam: Evasive
  and the Bodyguard must-challenge limiter validate the declared pair
  (CR 8.6.1, CR 8.3.3), Rush overrides only the drying restriction
  (CR 8.9.1), Challenger adds its bonus in the challenge damage
  calculation only (CR 8.5.1), and Reckless blocks questing and blocks
  declaring the end of the turn while a legal target exists (CR 8.7).

## Event queries

Historical effects need `EventQuery`, for example:

```text
DidControllerPlayKindThisTurn(Action { song: true })
CountEvents {
    kind: CharacterBanishedInChallenge,
    owner: Opponent,
    this_turn: true,
}
WasPaymentUsed {
    payment: InkDrop,
    purpose: PlayAction,
}
```

An event record must include provenance. See [`engine-model.md`](engine-model.md#event-record).

## Golden expression matrix

Before expanding the runtime, validate the AST against high-risk official interactions. Each golden case should include official text, AST sketch, event trace, expected result, and rules reference. The completed proof lives in [`golden-expression-matrix.md`](golden-expression-matrix.md).

Priority cases include:

| Case | Why it matters |
| --- | --- |
| Support target eligibility | Uses current modified Strength at choice time |
| Rapunzel – Gifted with Healing | Actual damage removed drives draw count |
| Ursula – Power Hungry | Actual lore lost respects zero floor |
| Ariel – Spectacular Singer | “The rest” is an earlier group minus selected cards |
| I2I | Singers selected as payment become references for effects |
| Merlin’s Wand | A cost-produced name becomes a later query |
| Thomas O’Malley – Savvy Vagabond | Highest-cost ties and per-clause player resolution |
| The Black Cauldron + Belle | Card can change zones during its own play process |
| Intense Research | Partial replacement plus payment history |
| Port Authority – Center Hub | “Once” is checked at resolution, not queue time |
| Minnie Mouse – Urban Visionary | Independent optional choices and dependent outcomes |
| Moana – Of Motunui | Printing and wording-version interpretation must be explicit |

If a case requires card-specific Rust logic, the expression model is not ready.

## Proven vocabulary extensions

Writing the golden cases surfaced eight general primitive extensions that the vocabulary needs before implementation: phased per-player resolution, reference-derived name matching, conditional value sources, node-scoped partial replacement, observable usage exhaustion, per-player binding groups, private-zone look events, and announced-card zone re-derivation. Each is specified in [Vocabulary gaps and required primitive extensions](golden-expression-matrix.md#vocabulary-gaps-and-required-primitive-extensions) and carried as a normative requirement of its owning capability spec — `expression-language` for G1, G2, G4, G5, and G8, `effect-resolution` for G1 execution and G3, `runtime-state` for G6, and `turn-actions` for G7.

Implementation decisions that refine the semantics above:

- `EffectStepId` counts clauses in execution order (depth-first, written
  order); a root-level sequence is flattened so written positions match.
- Per-player binding groups collect one part per player whose value is what
  that player's clauses recorded; a player affected by zero contributes
  zero, not an absence. `Sum` and `CountDistinct` aggregate per player: the
  projection over the player's affected cards, or the player's bound scalar
  when they affected none.
- An optional clause's outcome binds as a value: declined is `0`, chosen
  with no effect is `1`, resolved is `2`, so later clauses can read the
  outcome through a value comparison.
- Reference-derived name matching covers `AnyNameOf` (a bound card's
  any-name set), evaluated against the any-name sets of loaded definitions.
