# Design

## Context

Five files hold most of the engine (line counts re-measured 2026-12-15): `resolution/machine.rs` 7,209, `state/game.rs` 5,151, `state/planner.rs` 3,458, `state/eval.rs` 2,952, `turn/machine.rs` 1,902 (no inline tests), plus `tests/turn_actions.rs` at 6,421 (120 tests, ~54 shared helpers). The files are densely cross-referenced (`game.rs` feeds eval, planner and both machines). `GameState`'s fields are `pub` and are read directly from eval, planner, both machines and the tests (`state.zones` alone is referenced 51 times in `resolution/machine.rs`), so field layout is part of the crate's internal contract. The existing test suite (`turn_actions`, `resolution_invariants`, Set 1 behavior tests) is the safety net.

## Goals / Non-Goals

**Goals:**
- No file over about 1,500 lines of non-test code without a documented reason.
- Public methods, types, traits and enum variants unchanged; behavior unchanged; tests pass without edits other than verbatim moves and mechanical field-path migration.
- Split along engine-model concept seams; compose components where a seam will not split cleanly by moving code.

**Non-Goals:**
- Renaming public methods/types or changing signatures; changing behavior; redesigning runtime semantics or state ownership beyond the field-grouping composition described below.

## Decisions

1. **Move commits are verbatim; composition is separate.** One module per commit, each moving code byte-for-byte with `mod`/`pub use` re-exports, so each diff is a pure move. Order: `eval.rs`, `planner.rs`, `game.rs`, `resolution/machine.rs`, `turn/machine.rs`, then the test split — then the `GameState` composition commit last, so every commit before it stays a pure move. A commit either moves code or extracts components, never both.
2. **Split by engine-model concept** (map below). Rust permits `impl` blocks split across files in-crate; submodules of the defining module keep private-field access, and eval/planner/machine code already lives outside `state::game` today, so moving code deeper neither gains nor loses visibility.
3. **Gate: `cargo-public-api` listing, normalized, two-tier.** Install a nightly toolchain and `cargo-public-api` once (outside the repo; the repo toolchain stays stable). Generate listings with `PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=nightly cargo public-api --manifest-path crates/lorcana-core/Cargo.toml` (homebrew's cargo shadows the rustup shim, hence the PATH prefix; `RUSTUP_TOOLCHAIN` overrides the repo's stable pin). `cargo public-api` prints one `impl` header per inherent impl block, so splitting an impl across files regroups headers without changing the API. The move-gate is therefore a **normalized diff**: remove `impl`-header lines, sort both listings, and require byte-identical output; header lines may only regroup (same types and traits present in both). Verified on the `state/eval` split: the 12 public eval methods keep identical signatures under 3 `impl GameState` headers instead of 1. The composition commit may change only `GameState`'s public field grouping, against an allowlist recorded in this change before that commit; methods, types and signatures must not change.
4. **Composition policy.** Default is verbatim moves. Extract a component only where a pure move would leave a seam entangled or force `pub(super)`/`pub(in …)` visibility churn. For `GameState`, compose its registries into component structs held as public fields, following the existing `zones: ZoneState` / `players: PlayerOrder` precedent. Candidate components (final set decided per extraction, each its own commit within the composition task):
   - `IdGenerators` — the nine private `IdGenerator`s (no API change; strictly internal).
   - `EventLog` — `event_log`, `event_sequence`, `event_id_gen`.
   - `ModifierRegistry` — `modifiers`, `rule_modifiers`, `keyword_grants`.
   - `DurationRegistry` — `generated_effects`, `replacements` (+ their expiry logic).
   - `PlayerResources` — `lore`, `ink_drop_counters`, `exerted_ink`.
   - `PaymentLedger` — `payment_modifiers`, `payment_history`.
   
   Direct field references migrate compiler-guided in the same commit. Churn is confined to `lorcana-core`: `lorcana-cli` and `lorcana-cards` import no `state::` paths (verified 2026-12-15).
5. **Test split keeps one helper module** to avoid copy-pasted builders.

## Module map

- `state/eval.rs` → `state/eval/`: `mod.rs` (`EvalScope`, re-exports), `characteristics.rs` (effective/raw characteristics, static modifiers, prevention), `query.rs` (`evaluate_value/_condition/_predicate`, count queries, `matching_cards`, reference resolution), liveness (modifier/keyword expiry checks) in `mod.rs` or its own file by size; `tests.rs` holds the four test mods verbatim.
- `state/planner.rs` → `state/planner/`: `mod.rs` (plan/record types, `PaymentChoices`), `plan.rs` (`plan_payment`, node planners, validation, candidates, `reserve_ink`), `commit.rs` (`commit_payment`, `apply_operations`, `pay_cost`, `PayGate`/`pay_then`), `play.rs` (`play_options`, `plan_card_play`, `plan_turn_action_payment`), `sing.rs`, `shift.rs`; `tests.rs` verbatim.
- `state/game.rs` → `state/game/`: `mod.rs` (all public types, constructor, definitions registry), `zones.rs` (movement + `ZoneTransition`, deck ops, visibility/reveal), `objects.rs` (instance/object/ability lifecycle, exert/ready), `effects.rs` (generated effects, replacements, modifier/keyword-grant lifecycle, `expire_*`), `events.rs` (id allocation, `record_event*`, `apply_command`), `resources.rs` (lore, ink counters), `payment.rs` (payment modifiers, `quoted_cost`), `turn.rs` (phases, `advance_turn`, usage tracking); `tests.rs` verbatim.
- `resolution/machine.rs` → `resolution/machine/`: `mod.rs` (`Resolver`, `ResolutionLimits`, run loop, cursor work, per-player iteration), `choices.rs` (`submit_*`, `apply_choice`, selection steps, optional/modal), `effects.rs` (effect primitives: damage, movement, exert/ready/banish, reveal, play-for-effect, grants), `references.rs` (reference resolution, value/condition evaluation, bind/record helpers), `triggers.rs` (`TriggerWatcher`, queueing, bag barrier/resolution/finish), `replacements.rs` (duration checkpoints, `applicable_replacements`, game-state checks, guards), `matching.rs` (free predicate fns); `tests.rs` holds the four test mods verbatim as one file — distributing them into subject files would break `use super::*`, and test code is budget-exempt.
- `turn/machine.rs` → `turn/machine/`: `mod.rs` (`TurnError`, stage/flow enums, `TurnMachine`, setup/mulligan, submit API, `drive`), `steps.rs` (start/end-of-turn steps, checkpoint seeding), `actions.rs` (ink, play, ability, quest, challenge + validators).
- `tests/turn_actions.rs` → `tests/turn_actions/`: `main.rs` (mod declarations), `support/mod.rs` (all shared helpers, single copy), and ~10–12 test files grouped by action/theme (setup, turn structure, ink, play, abilities, shift, quest, challenge, triggers, statics/keywords, payment, durations, replay).

## Risks / Trade-offs

- **Composition churn**: ~150 direct `GameState` field references across eval, planner, both machines and the tests. Mitigation: compiler-guided migration in one isolated commit; suite green and API diff matching the allowlist are the exit criteria.
- **Public-field regrouping is a breaking change** for out-of-crate consumers of `GameState` fields. Verified none exist in the workspace; if external consumers appear, the allowlist documents exactly what moved.
- **Nightly toolchain** is needed for the gate only; the repo toolchain remains stable and no nightly code is introduced.
- Churn conflicts with any in-flight work; schedule after schema changes.
