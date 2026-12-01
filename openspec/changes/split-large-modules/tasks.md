# Tasks

## 1. Baseline

- [ ] 1.1 Capture the public API listing and a passing `./scripts/check.sh` baseline, and verify both are recorded.
- [ ] 1.2 Draft the module map for each target file in `docs/engine-model.md`, and verify every top-level item has one destination.

## 2. Split source modules

- [ ] 2.1 Split `state/eval.rs`, and verify the API listing and suite are unchanged.
- [ ] 2.2 Split `state/planner.rs`, and verify the API listing and suite are unchanged.
- [ ] 2.3 Split `state/game.rs`, and verify the API listing and suite are unchanged.
- [ ] 2.4 Split `resolution/machine.rs`, and verify the API listing and suite are unchanged.
- [ ] 2.5 Split `turn/machine.rs`, and verify the API listing and suite are unchanged.

## 3. Split tests and document

- [ ] 3.1 Split `tests/turn_actions.rs` by turn action with a shared helper module, and verify the same set of test names runs.
- [ ] 3.2 Add the file-size budget and module-layout guidance to `docs/rust-guidelines.md`.
- [ ] 3.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
