# Design

## Context

A baseline scan was run on 2026-12-16 (`cargo llvm-cov --workspace --all-features --branch`, union across test binaries) and re-verified on the clean tree at HEAD: workspace **86.3% lines / 72.8% branches**, `lorcana-core` src **86.1% lines / 71.7% branches**. (An earlier draft of this change recorded 87.7/74.6 and 87.2/73.3; those numbers did not reproduce and were corrected by the verification step of task 1.1.) `docs/testing.md` § Coverage expectations already defines the behavior-based contract (every effect primitive, keyword interaction, timing edge, rejection path tested); the scan maps uncovered code against that contract. CI runs `cargo-llvm-cov` without `--branch`, so branches were never measured there, and `codecov.yml` is informational by its own comment. See proposal.md for motivation.

Two local-tooling quirks surfaced while reproducing the report: `/opt/homebrew/bin/cargo` (a real cargo, not the rustup shim) shadows `~/.cargo/bin`, so `llvm-cov`/`llvm-profdata` from the rustup sysroot are not found unless the shim leads PATH; and branch instrumentation passes `-Z coverage-options=branch`, which requires nightly.

## Goals / Non-Goals

**Goals:**
- Close the real behavior gaps the scan found in `lorcana-core`, as behavior tests consistent with `docs/testing.md` (semantic assertions, CR references where rules apply).
- Replace Codecov's informational mode with enforced project and patch targets, sized by re-measurement after the closures.
- Document the local coverage workflow (shim PATH quirk, nightly branch scan) and an explicit exemption list in `docs/testing.md`.

**Non-Goals:**
- Coverage work in `lorcana-cards`/`lorcana-cli` (`migrate.rs` 60.9% branches, `main.rs`, `import_set.rs` are their own follow-up).
- 100% line coverage, or testing diagnostics plumbing (`fmt`/`Display`/`From`/`Default`/error constructors) beyond what exists.
- Any engine source change: if closing a gap requires one, that is a separate change (the gap is then recorded as a documented exemption).

## Decisions

1. **Close gaps by family, not by file.** The uncovered lines group into eight behavior families (table below). Each family lands as behavior tests near its owning module (existing per-concept files where present), named after the behavior and, where rules-driven, the CR section.

   | Family | Files (branch %) | Representative untested behavior |
   |---|---|---|
   | Duration windows & expiry | `state/eval/liveness.rs` 58.9, `state/game/effects.rs` 70.0, `state/game/payment.rs`, `state/payment.rs` | `IndefiniteWhileSourceInPlay` / next-turn windows per modifier family, `UntilConsumed` rejection arms, `expire_replacements` sweep, payment-modifier liveness |
   | Command execution arms | `state/game/events.rs` 61.1 | ink-placement event recording, object move recording (stack entries, top-card extraction, controller attribution), `view_for` unknown-player rejection |
   | Query evaluation corners | `state/eval/query.rs` 82.2 | state/stat filter combinations in `matching_cards`/`card_matches_query`, `count_source` arms, `project_card`/`group_contributions` |
   | Payment planner corners | `state/planner/plan.rs` 60.2 | source-exert/source-banish plans, chooser variants, `object_matches_state_filter`, `validate_operation` rejections, quantity edges |
   | Effect primitives | `resolution/machine/effects.rs` 64.6, `machine/mod.rs` 77.9 | `grant_ability_to_objects`, `apply_modifier_to_objects`, `ready_selected_objects`, `play_cards_for_effect` restrictions, `look_at_cards`/`reveal_cards` (Set 1 content rarely exercises these arms) |
   | Choice arms | `resolution/machine/choices.rs` 75.0 | `apply_choice` kinds, `apply_immediate_selection_action`, `submit_cost_branch`, `resolve_shuffle_scope`, `pending_payment` |
   | Turn-action validation | `turn/machine/actions.rs` 72.8 | `validate_defender`/`validate_challenger` edges, `plan_failure` diagnostics |
   | Trigger predicates & references | `resolution/machine/matching.rs` 75.0, `machine/references.rs` 58.3 | `banished_filter_matches`, `trigger_player_matches`, `resolve_objects`/`resolve_reference_cards` arms, `bind_affected` |

   Alternative considered: closing strictly by lowest percentage. Rejected — percentage chases noise; the family list ties every test to a documented expectation in `docs/testing.md`.

2. **CI enforces line coverage on stable; branch stays a local advisory scan.** Branch instrumentation requires nightly (`-Z coverage-options=branch`); moving CI to nightly for one metric is not worth the toolchain cost now. `codecov.yml` gains enforced `project` and `patch` targets on the existing stable upload; `docs/testing.md` documents the nightly branch command for local audits. Alternative considered: a second nightly CI job — rejected for now, revisitable once floors stabilize.

3. **Floors are set by ratchet after closure, not guessed.** Final task re-runs the scan and sets the Codecov project target to the measured workspace line percentage minus one point (patch default 80%). Expected landing zone after core closure is ~92–93% workspace lines (cards/cli gaps remain the drag). Alternative considered: enforcing on `lorcana-core` only via Codecov flags — rejected: separate per-crate uploads double CI time for marginal precision; the workspace floor plus the behavior-expectations contract is sufficient.

4. **Exemptions are explicit, not implicit.** Diagnostics plumbing (error `Display`/`From`/`Default`, `fmt` arms like `turn/command.rs`) gets a documented exemption list in `docs/testing.md` instead of forced tests, so the remaining gap is legible.

## Risks / Trade-offs

- [Some uncovered arms are defensive and unreachable through public seams] → They become named exemptions in `docs/testing.md`; forcing synthetic tests through private seams would violate the testing doc's own rules.
- [Line-percentage floors can be gamed by trivial tests] → Mitigation: reviews assert behavior per the semantic-assertion rules in `docs/testing.md`; the behavior-expectations section stays the primary contract, the floor is the backstop.
- [New tests may expose real engine bugs] → Each finding becomes its own fix commit (engine change + regression test), kept out of this change's scope per Non-Goals; the family task waits for the fix.

## Migration Plan

Test families land as independent commits (any order; 2 first since expiry semantics underpin other families). The Codecov flip is the last commit, after re-measurement. Rollback: revert `codecov.yml` to informational; tests are additive.

## Open Questions

None — floor numbers are deliberately computed by re-measurement in the final task rather than decided now.
