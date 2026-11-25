# Proposal

## Why

The runtime cannot be built safely until the expression model is proven against the highest-risk official card interactions. `docs/index.md` identifies the golden expression matrix as the immediate design deliverable, and a wrong selection, reference, value, trigger, duration, or outcome binding would force foundational rewrites later.

## What Changes

- Add an `expression-language` capability that defines the observable behavior of selections, references, values, conditions, effects, ability kinds, trigger timing, durations, and event queries.
- Require the expression model to distinguish what was selected from what was actually affected, configured values from resolved-once values, continuous values, and historical event-derived values.
- Require explicit outcomes for optional and modal effects so later effects can depend on the exact choice outcome rather than a boolean.
- Add the twelve-case golden expression matrix as the acceptance gate for expanding runtime behavior.
- Preserve the project invariants that card definitions remain data, printed text is not runtime input, execution is deterministic and headless, and unsupported expressions fail loudly.

## Capabilities

### New Capabilities

- `expression-language`: The typed vocabulary and evaluation semantics that card definitions use to express choices, references, calculations, conditions, effects, ability categories, triggers, durations, and event history.

### Modified Capabilities

<!-- None: this is a new capability. -->

## Impact

- Primary design target: `crates/lorcana-core`, with card-definition compatibility requirements for `crates/lorcana-cards`.
- Introduces the shared semantic contract used by runtime state, payments, effect resolution, turn actions, keywords, and card content.
- Does not add a natural-language card parser or later-set runtime mechanics.
- No Rust implementation is included in this change; it establishes the proof and requirements that later implementation changes must satisfy.
