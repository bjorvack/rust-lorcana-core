# Tasks

## 1. Baseline and docs

- [x] 1.1 Record the coverage baseline (2026-12-16: workspace 87.7% lines / 74.6% branches, `lorcana-core` 87.2% / 73.3%) and the local invocation quirks (rustup-shim PATH prefix, nightly requirement for `--branch`) in `docs/testing.md` § Coverage, and verify the documented commands reproduce the numbers on a clean tree.

## 2. Duration windows and expiry sweeps

- [x] 2.1 Add duration-window tests per modifier family in `state/eval/liveness.rs`'s test module — `IndefiniteWhileSourceInPlay`, next-turn windows via `next_turn_of`, and the `UntilConsumed` rejection arms for rule modifiers, keyword grants, and characteristic modifiers — and verify the new tests pass.
- [x] 2.2 Add tests for replacement expiry (`expire_replacements`, `is_generated_effect_expired` in `state/game/effects.rs`) covering leave-play and generation-turn expiry, and verify they pass.
- [x] 2.3 Add payment-modifier liveness tests (`is_payment_modifier_active`/`is_payment_modifier_expired` and the static adjustment paths in `state/payment.rs`) and verify they pass.

## 3. Command execution arms

- [x] 3.1 Add tests for untested `execute_command` arms in `state/game/events.rs` — ink-placement event recording, object move recording (stack-entry moves, top-card extraction, controller attribution) — asserting the emitted `EventRecord`s, and verify they pass.
- [x] 3.2 Add a `view_for` unknown-player rejection test and verify it passes.

## 4. Query evaluation corners

- [x] 4.1 Add query tests in `state/eval/query.rs`'s test module for the uncovered filter combinations in `matching_cards`/`card_matches_query`, the `count_source` arms, and `project_card`/`group_contributions`, and verify they pass.

## 5. Payment planner corners

- [x] 5.1 Add planner tests in `state/planner/` for source-exert and source-banish plans, chooser variants, `object_matches_state_filter` combinations, `validate_operation` rejections, and quantity edges, and verify they pass.

## 6. Effect primitives

- [x] 6.1 Add resolution tests for `grant_ability_to_objects`, `apply_modifier_to_objects`, `ready_selected_objects`, `look_at_cards`, and `reveal_cards` (with the `execute_clause` paths that drive them), using synthetic effects per `docs/testing.md` fixture rules, and verify they pass.
- [x] 6.2 Add tests for `play_cards_for_effect` restriction checking (typed effect-play restrictions) and verify they pass.

## 7. Choice arms

- [x] 7.1 Add resolution-choice tests in `resolution/machine/` for the uncovered `apply_choice` kinds, `apply_immediate_selection_action`, `submit_cost_branch`, `resolve_shuffle_scope`, and `pending_payment`, and verify they pass.

## 8. Turn-action validation

- [x] 8.1 Add challenge-legality tests in `turn/machine/` for the uncovered `validate_defender`/`validate_challenger` edges and the `plan_failure` diagnostics, and verify they pass.

## 9. Trigger predicates and references

- [x] 9.1 Add tests for the uncovered predicate arms in `resolution/machine/matching.rs` (`banished_filter_matches`, `trigger_player_matches`, `played_card_matches`) and verify they pass.
- [x] 9.2 Add tests for the uncovered reference-resolution arms in `resolution/machine/references.rs` (`resolve_objects`, `resolve_reference_cards`, `bind_affected`) and verify they pass.

## 10. Exemptions and enforcement

- [x] 10.1 Add the diagnostics-plumbing exemption list (error `Display`/`From`/`Default`, `fmt` arms) to `docs/testing.md` § Coverage expectations, and verify every remaining uncovered region is either a closed family or listed there.
- [x] 10.2 Re-run the coverage scan, set enforced `project` and `patch` targets in `codecov.yml` (project = measured workspace line percentage minus one point, patch 80%), replace the informational comment, and update `docs/testing.md` § Coverage to describe the enforced gate.
- [x] 10.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Open the follow-up change for `lorcana-cards`/`lorcana-cli` coverage (`migrate.rs`, `main.rs`, `import_set.rs`) after this change ships.
- Revisit a nightly branch-coverage CI job once the line floor has held for a few merges.
