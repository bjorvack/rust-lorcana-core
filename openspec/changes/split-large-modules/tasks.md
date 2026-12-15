# Tasks

## 1. Baseline

- [x] 1.1 Install the API-gate tooling (nightly toolchain + `cargo-public-api`, outside the repo), capture the public API listing and a passing `./scripts/check.sh` baseline, and verify both are recorded.
- [x] 1.2 Draft the module map for each target file in `docs/engine-model.md`, and verify every top-level item has one destination.

## 2. Split source modules (verbatim moves)

- [x] 2.1 Split `state/eval.rs`, and verify the API listing is unchanged and the suite passes.
- [x] 2.2 Split `state/planner.rs`, and verify the API listing is unchanged and the suite passes.
- [x] 2.3 Split `state/game.rs`, and verify the API listing is unchanged and the suite passes.
- [ ] 2.4 Split `resolution/machine.rs`, and verify the API listing is unchanged and the suite passes.
- [ ] 2.5 Split `turn/machine.rs`, and verify the API listing is unchanged and the suite passes.

## 3. Split tests

- [ ] 3.1 Split `tests/turn_actions.rs` by turn action with a shared helper module, and verify the same set of test names runs and the API listing is unchanged.

## 4. Compose GameState internals

- [ ] 4.1 Record the public-field allowlist for the composition, then extract the component registries (final set per design decision 4) and migrate direct field access in source and tests; verify the API diff matches the allowlist and the suite passes.

## 5. Document and final gates

- [ ] 5.1 Add the file-size budget and module-layout guidance to `docs/rust-guidelines.md`.
- [ ] 5.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
