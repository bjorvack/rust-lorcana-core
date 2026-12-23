# Design overview

This document defines the project’s goals, layering, and non-negotiable invariants. Detailed timing and expression semantics live in [`expression-semantics.md`](expression-semantics.md) and [`engine-model.md`](engine-model.md).

## Goals

- Implement Disney Lorcana rules as a deterministic, headless Rust engine.
- Define cards through a typed, composable RON schema rather than card-specific code.
- Start with The First Chapter while preserving compatibility with later official mechanics.
- Make every timing rule, choice, payment, trigger, duration, and zone change explicit.
- Produce a test suite and rule coverage matrix that can be extended set by set.

## Non-goals for the first milestone

- No UI, networking, AI, or online matchmaking.
- No multiplayer in the runtime milestone; locations landed later and are implemented (see [`engine-model.md`](engine-model.md)).
- No later-set mechanics such as Boost, Sing Together, or multi-ink cards until their architecture is reached. Ink drop counters are represented as payment resources (see [`costs-and-payments.md`](costs-and-payments.md)); card effects that generate them wait for the effect layer.
- No natural-language card parser.

## Architecture

The workspace has three crates:

| Crate | Responsibility |
| --- | --- |
| `lorcana-core` | Deterministic engine, typed schema concepts, rules, state, and effect interpretation |
| `lorcana-cards` | Filesystem loading, card registry construction, validation, and diagnostics |
| `lorcana-cli` | Development commands such as validation and inspection |

Card definitions and set manifests live outside Rust under `cards/`. They are authored in RON and loaded into a validated registry. The schema and AST types are pure serde-native data owned by `lorcana-core`; `lorcana-cards` depends on it and owns only filesystem loading, validation, and registry construction.

The runtime is command-driven:

```text
Input command / player choice
    ↓
Validate legality
    ↓
Create play/effect/resolution context
    ↓
Pay costs and execute configured effects
    ↓
Record events and queue triggered abilities
    ↓
Run game-state checks
    ↓
Resolve the bag using official ordering
    ↓
Expire durations at their defined checkpoints
```

The engine must be usable without a UI and must expose a deterministic event log suitable for tests and replays.

## Foundational invariants

### Cards are data

A card definition may contain abilities, effects, selectors, values, costs, durations, and trigger conditions. It must not encode a call to card-specific Rust logic.

If a card requires behavior not yet expressible by the AST, the design must be extended with a general primitive. A card-specific `match` on a card ID is forbidden.

### No runtime text parsing

Printed text (per-ability `text`, an action's `text`, and the generated reminder text assembled by `rules_text()`) is used for display, review, and audit. It is not parsed to determine behavior. A card’s semantic definition and its printed text may drift if official errata are discovered; the current official interpretation is authoritative, not the string.

### Deterministic execution

All randomness comes from an injected, seedable RNG. All player-visible randomness, hidden-zone selection, and deck ordering must be reproducible from a seed and event log.

### Typed identities

Lorcana’s “same card”, “that card”, “new card”, and “ability instance” concepts require distinct identifiers:

| Identifier | Lifetime |
| --- | --- |
| `CardDefinitionId` | A configured card’s mechanics |
| `CardInstanceId` | A physical card in a deck; persists across zones |
| `ObjectInstanceId` | One lifetime in play; reset after leaving play |
| `AbilityInstanceId` | A specific ability on an object or generated effect |
| `EffectInstanceId` | A generated modifier, floating trigger, or delayed trigger |
| `EventId` | One recorded game occurrence |

See [`engine-model.md`](engine-model.md#identifiers-and-object-lifetimes) for details.

### Explicit game boundaries

The engine must model explicit checkpoints, not implicit recursion. Examples include:

- end of a turn action
- end of an effect
- after challenge declaration
- after challenge damage
- end of turn
- before and after bag resolution
- before readying cards
- after duration expiry

See [CR 1.8.1](https://lorcana.gg/rules/comprehensive-rules/#r-1-8-1) for the official game-state-check checkpoints.

### Modifier and permission architecture

Numeric characteristic modifiers, generated rule preventions, continuous static abilities, relational challenge limiters, and normal-ink allowances are distinct typed mechanisms. Continuous statics are query-evaluated from current state and end when their source leaves play; applied modifiers capture their targets when an effect resolves. Prevention is monotonic and supersedes permission. Normal inking uses a per-turn allowance counted from command-caused ink events, while direct effect movement into the inkwell is zone movement rather than the ink turn action.

### Loud unsupported behavior

A configured effect that reaches an unsupported runtime capability must fail clearly. It must not be treated as “no effect” merely because it was optional or otherwise seemed safe.

## Crate flow

```text
cards/  (flat definitions + cards/sets/ manifests)
    ↓ lorcana-cards loader / validator
CardRegistry
    ↓ lorcana-core engine
GameState + ResolutionContext
    ↓ commands and choices
Deterministic event log
```

`lorcana-core` should not depend on the filesystem. `lorcana-cards` performs I/O and registry construction. `lorcana-cli` is a thin development interface.

## Implementation philosophy

Implement behavior in layers:

1. Foundational state, identifiers, zones, modifiers, and events.
2. Core turn actions and game-state checks.
3. Effect interpretation and choice handling.
4. Costs, alternate costs, and payment planning.
5. Triggered abilities and the bag.
6. Keywords and card-family-specific behaviors.
7. Full Set 1 card content and regression coverage.

Later mechanics may extend the schema and runtime capabilities, but should not require rewriting foundational assumptions. See [`future-compatibility.md`](future-compatibility.md).
