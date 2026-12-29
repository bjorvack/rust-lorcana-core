# Proposal

## Why

Only Set 1's coverage matrix is checked against fresh behavior evidence by the quality gate; Sets 2–4 can carry stale or over-claimed `Verified` labels without failing CI. Set 3 is the next completion target, Set 4 is queued behind it, and training will soon consume this signal, so the completion contract must become generic and trustworthy before another set closes.

## What Changes

- Introduce one shared evidence-discovery and status-evaluation path for catalog tests and development tooling. Validate every manifested set's matrix on every gate run: exact definition membership, unique entries, resolvable evidence references, and declared status equal to evidence-derived status. A quoted definition ID appearing only in a comment is not behavior evidence.
- Keep completion separate from in-progress encoding. Sets 1 and 2 receive enforced completed-set regression gates now; `verify-set-3-complete` and `verify-set-4-complete` reuse the same mechanism when their turn arrives. Set 3 closes before Set 4.
- Require an offline snapshot crosscheck at set closure. Existing error-level findings block completion; reminder-text differences retain their current warning semantics unless `--strict` is explicitly requested. This does not redefine current `Verified` status as a new strict rendered-text audit.
- Restore the archived declarative-scenario and scenario-evidence requirements that are implemented but absent from the durable specs.
- Align the testing/workflow documents and agent guidance with the generic one-set-at-a-time process, including a reusable set-completion skill and the current fully green gate baseline.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `card-catalog`: generic per-set matrix validation, completed-set regression gates, comment-only evidence rejection, the restored scenario-evidence contract, and removal of the obsolete pre-location rejection scenario.
- `card-behavior-testing`: restore the implemented declarative scenario catalog, closed-format, and per-card evidence requirements.
- `catalog-crosscheck`: completed sets must pass the offline error-level snapshot crosscheck without making reminder-text warnings newly fatal.

## Impact

- `crates/lorcana-cards/src/coverage.rs`, the coverage/scenario loaders, and the shared catalog-test support.
- `crates/lorcana-cards/tests/set_one_catalog.rs`, the CLI evidence reader in `crates/lorcana-cli/src/main.rs`, and generalized catalog/completion tests.
- `scripts/check.sh` and `.github/workflows/ci.yml` for completed-set snapshot checks.
- `docs/testing.md`, `docs/set-workflow.md`, `docs/index.md`, and the generated set-status projections.
- `AGENTS.md`, `.opencode/skills/verify-set-complete/SKILL.md`, and the existing encoding/delegation/training skills whose gate or sequencing guidance is affected.
- Downstream consumers: `verify-set-3-complete`, `verify-set-4-complete`, and `train-on-fully-verified-sets` must use evidence-derived qualification rather than trusting labels alone.
