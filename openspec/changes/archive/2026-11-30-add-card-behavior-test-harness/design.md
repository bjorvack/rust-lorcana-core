# Design

## Context

`crates/lorcana-cards/tests/set_one_behavior.rs` already loads the real catalog and arranges state through `TurnMachine::state_mut()`, but every test repeats catalog loading, setup, mulligan skipping, card placement, bag selection, and ad hoc assertions. `docs/testing.md` requires every non-vanilla Set 1 card to have behavior coverage, while the coverage matrix currently distinguishes `Authored` from behavior-tested completion.

The engine is deterministic and headless. `TurnMachine` exposes commands, pending resolution choices, state queries, event history, and deliberate mutable-state access for test arrangement. Payment planning currently uses deterministic headless choices at the turn-command seam; interactive resolution choices are exposed as `ChoiceRequest`s.

## Goals / Non-Goals

**Goals:**

- Keep harness code in the test tree and use the real catalog data.
- Make arrangement explicit through labeled cards and objects rather than raw instance IDs wherever practical.
- Drive behavior through ordinary turn commands, the bag, and resolution choices.
- Make choice handling strict: unexpected pending choices and unused scripted answers are failures.
- Assert normalized semantic facts and selected event evidence rather than raw complete state.
- Migrate enough existing tests to prove the harness across static, triggered, activated, and action behavior families.

**Non-Goals:**

- No gameplay-rule, card-schema, or production API redesign.
- No runtime parsing of card text in tests or production.
- No snapshot-test dependency in the initial implementation.
- No attempt to flatten complex timing interactions into shallow data-driven cases.
- No blanket conversion of all 128 `Authored` cards in this change; the harness enables those batches in `add-set-one-content`.

## Decisions

### Implement a Rust test-support DSL, not a separate scenario-file format

The harness lives under `crates/lorcana-cards/tests/support/` and is imported by integration tests with `mod support;`. Scenarios are Rust builders with typed labels, card definition IDs, commands, choice scripts, and assertions.

Alternative considered: define scenarios in RON files. Rejected for the initial implementation because it would require a second schema, parser, diagnostics, and escape hatches for complex control flow. Rust already type-checks card IDs, commands, and assertions and is consistent with existing tests. If a stable simple subset emerges, a data-driven front end can later target the same harness.

### Arrange explicit state through labels over a deterministic game

A `BehaviorScenario` constructs a fixed-seed two-player game from the real registry, completes mulligans, and normalizes opening-hand noise before arrangement. Cards are placed by labels such as `"hook"` or `"ally"`; the harness records the created instance and object IDs so later commands, choices, and assertions use semantic labels rather than test-local numeric IDs.

Arrangement supports the state dimensions already needed by Set 1 tests: hand, deck, discard, inkwell, play, readiness, drying, damage, lore, controller, active player, and visibility where relevant. Arrangement happens before the behavior watermark; event assertions ignore arrangement noise.

Alternative considered: construct a `GameState` directly without setup. Rejected initially because `TurnMachine` owns setup/stage invariants and does not expose a supported constructor from arbitrary state. Normalizing setup noise inside the harness is less invasive than adding a production constructor solely for tests.

### Drive behavior through the public machine seams

Behavior drivers wrap ordinary operations rather than invoking effect internals:

- card plays use `TurnCommand::PlayCard`;
- activated abilities use `TurnCommand::ActivateAbility`;
- quests/challenges/turn transitions use their ordinary commands;
- triggered abilities are resolved through pending bag choices;
- static abilities are observed through effective state and legality after arranged state changes.

After a successful driver step, the harness may pump resolution until idle, consuming only explicitly scripted choices. Drivers that are expected to reject return the rejection for assertion without pumping.

Alternative considered: call resolution or state internals directly for convenience. Rejected because it would bypass the timing, payment, trigger, rollback, and legality behavior the tests are meant to prove.

### Use strict semantic choice scripts

A choice script is a queue of typed answers expressed semantically: accept/decline an optional, choose labeled cards, choose players, choose a mode or cost branch, submit an ordering, or choose a bag ability by source label and optional ability identity. Labels are resolved to current instance/effect candidates only when the choice is pending. A script may use cardinality constraints such as exactly-one or all candidates where that is the behavior being tested.

The pump matches the current `ChoiceRequest` kind before consuming a script. An unscripted pending choice, a script for the wrong kind, an ambiguous bag/card label match, or any unused script at the end fails the test with the pending or unconsumed script in the diagnostic.

Payment planner choices are not yet exposed as `ChoiceRequest`s at the turn-action seam. Initial tests either arrange unambiguous payments or assert the resulting payment provenance. If the engine later exposes interactive payment decisions, they join the same strict script model rather than receiving a parallel mechanism.

### Assert semantic projections and focused facts

The harness exposes focused assertions for:

- zone contents by label or definition;
- object readiness, drying, damage, controller, and stack depth;
- player lore and inkwell state;
- effective strength, willpower, lore, keywords, and prevention outcomes;
- active generated modifiers where visible;
- action rejection or acceptance at the ordinary validation seam;
- filtered event kind, order, participants, cause, and payment/banishment provenance after the arrangement watermark.

For small scenarios, these facts can be collected into a normalized expectation structure and compared as a group. Raw `GameState` equality remains available only through bespoke tests and is not a harness default.

Alternative considered: golden snapshots of complete state/event logs. Rejected as the primary mechanism because instance allocation, setup residue, hidden-information views, and unrelated ordering make snapshots brittle. Snapshot output may later be added as a diagnostic aid, not as the semantic contract.

### Migrate representatives before broadening coverage

The initial implementation migrates or rewrites representative existing tests rather than attempting every card at once:

1. one continuous numeric static test;
2. one static keyword/prevention test;
3. one triggered ability requiring a bag choice and optional answer;
4. one action-effect play with final zone/draw assertions;
5. one negative legality assertion.

Those migrations prove the API shape. Further card-by-card coverage remains in the Set 1 content change and can reuse behavior-family helpers.

### Prefer test-only code; extend core only for missing semantic reads

The first implementation should not modify production engine behavior. It may use existing public queries and deliberate mutable arrangement access. If an assertion needs a semantic fact no API exposes, prefer computing it in test support from public state/query methods. Add a small production query only when the fact is genuinely part of the engine contract, document it, and test it independently.

## Risks / Trade-offs

- Opening-hand and deck residue can leak into exact zone expectations → normalize setup before arrangement and make assertions scoped rather than whole-state equality.
- Direct arrangement can bypass event/log invariants → confine mutation to scenario setup, establish a behavior watermark afterward, and never treat arrangement events as behavior evidence.
- Label-based choice matching can become ambiguous when duplicate cards exist → require enough labels/cardinality to disambiguate and fail loudly rather than picking arbitrarily.
- Strict script consumption makes tests more verbose → provide concise helpers for common answers while preserving failure on unexpected choices.
- Payment choices are currently deterministic inside the engine → arrange unambiguous payment states or assert payment outcomes; do not pretend those choices are interactive before the engine exposes them.
- A convenient DSL can encourage shallow tests that miss timing interactions → keep bespoke tests for complex cards and require event/choice/expiry evidence where relevant.
- Loading the real catalog repeatedly can slow tests → cache immutable registry data behind shared test-support initialization and clone it per scenario.

## Migration Plan

1. Extract catalog loading and arrangement helpers into `crates/lorcana-cards/tests/support/` without changing test semantics.
2. Add the scenario builder, strict choice pump, behavior drivers, and semantic assertions with unit-style integration coverage.
3. Migrate the representative tests listed above; keep un-migrated bespoke tests compiling in the same binary.
4. Update `docs/testing.md` with harness usage and the distinction between reusable family cases and bespoke complex-card scenarios.
5. Update Set 1 coverage tracking only when card-level behavior tests actually exist; do not mark cards `Encoded` merely because a harness case is easy to write.
6. Run `./scripts/check.sh` before completion.

Rollback is ordinary git reversion of test-support and documentation changes. No external data or production migration exists.
