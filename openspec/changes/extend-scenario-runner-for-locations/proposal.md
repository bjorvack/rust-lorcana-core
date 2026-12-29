# Proposal

## Why

19 pending locations and about 12 location-interaction characters need scenario operations the closed format lacks: placing a location in play as a location, moving a character to it, and asserting location membership. Extending the format keeps verification data-shaped instead of reverting to bespoke Rust tests and unblocks the single Encoded Set 3 card, `magic-broom-the-big-sweeper`.

## What Changes

- Setup: place a location in play with its version, willpower, and lore preserved.
- Act: move a labelled character to a labelled location through the real free or paid move flow.
- Expect: assert a labelled character's location membership and location lore outcomes.
- Keep fail-loud behavior: unknown operations refuse and every scenario retains nonempty expectations.

## Capabilities

### Modified Capabilities

- `card-behavior-testing`: location operations in the declarative scenario vocabulary.

## Impact

- `crates/lorcana-cards/src/scenario.rs` for closed setup, action, and expectation variants plus loader validation.
- `crates/lorcana-cards/tests/behavior_scenarios.rs` and shared harness support for real turn-machine movement and assertions.
- `cards/sets/set-3-behavior.ron` for `magic-broom-the-big-sweeper`, followed by the Set 3 and Set 4 location batches.
- `docs/testing.md` and `docs/set-workflow.md` for the extended scenario vocabulary.
