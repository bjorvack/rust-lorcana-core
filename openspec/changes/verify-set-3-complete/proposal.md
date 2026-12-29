# Proposal

## Why

Sets 1–2 are complete, and Set 3 is the sole next completion target: 111 cards are Verified, one is Encoded, and 92 remain Pending as of 2026-12-29. This change is the closure gate after all Set 3 batches finish; it must reuse generic evidence and snapshot checks rather than adding a one-off status assertion.

## What Changes

- Require `enforce-per-set-verification`, `extend-scenario-runner-for-locations`, and every `encode-set3-*` batch to be complete before closure starts.
- Confirm fresh evidence derives all 204 Set 3 cards as `Verified`, with exact matrix membership and no dangling references, then add Set 3 to the shared completed-set registry.
- Run `import-set --set 3 --check` and the offline `crosscheck --set 3`; error-level findings block closure while reminder-text findings retain warning severity.
- Regenerate `docs/set-3-status.md`, update `docs/index.md`, and run the full gate with no ignored failures. Set 4 remains queued until this change closes.

## Capabilities

None: this change applies the generic contracts delivered by `enforce-per-set-verification` to Set 3 card data, tests, and status projections. It adds no new capability requirement and retains `skip_specs`.

## Impact

- `cards/sets/set-3-coverage.ron` only if fresh evidence exposes a stale declared status; no wholesale status flips.
- The shared completed-set registry, generic catalog tests, and completed-set crosscheck mode from `enforce-per-set-verification`.
- `docs/set-3-status.md`, `docs/index.md`, and the strict-audit follow-up record in `docs/set-expansion-plan.md`.
- Downstream `verify-set-4-complete` sequencing and `train-on-fully-verified-sets` qualification.
