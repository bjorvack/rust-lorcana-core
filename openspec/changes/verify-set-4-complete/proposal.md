# Proposal

## Why

Set 4 follows Set 3 in the one-set-at-a-time campaign: 102 cards are Verified and 102 remain Pending as of 2026-12-29. This change is the closure gate after Set 3 and every Set 4 batch finish; it must reuse generic evidence and snapshot checks rather than duplicating the Set-1-only assertion.

## What Changes

- Require `verify-set-3-complete`, `enforce-per-set-verification`, `extend-scenario-runner-for-locations`, and every `encode-set4-*` batch to be complete before closure starts.
- Confirm fresh evidence derives all 204 Set 4 cards as `Verified`, with exact matrix membership and no dangling references, then add Set 4 to the shared completed-set registry after Set 3.
- Run `import-set --set 4 --check` and the offline `crosscheck --set 4`; resolve or officially justify the current `we-dont-talk-about-bruno` identity finding before registration. Reminder-text findings retain warning severity.
- Regenerate `docs/set-4-status.md`, update `docs/index.md`, and run the full gate with no ignored failures.

## Capabilities

None: this change applies the generic contracts delivered by `enforce-per-set-verification` to Set 4 card data, tests, and status projections. It adds no new capability requirement and retains `skip_specs`.

## Impact

- `cards/sets/set-4-coverage.ron` only if fresh evidence exposes a stale declared status; no wholesale status flips.
- `cards/we-dont-talk-about-bruno.ron` or the importer's official-name normalization, as required by the existing identity crosscheck finding.
- The shared completed-set registry, generic catalog tests, and completed-set crosscheck mode from `enforce-per-set-verification`.
- `docs/set-4-status.md`, `docs/index.md`, and the strict-audit follow-up record in `docs/set-expansion-plan.md`.
- Downstream `train-on-fully-verified-sets` qualification after Set 3 is already seated.
