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
   
   Direct field references migrate compiler-guided in the same commit. Churn reaches the workspace tests: `lorcana-cards` tests read `event_log`, `exerted_ink` and `payment_history` through the public API (19 sites, migrated in task 4.1); `lorcana-cli` sources touch no GameState fields.
5. **Test split keeps one helper module** to avoid copy-pasted builders.

## Module map

- `state/eval.rs` → `state/eval/`: `mod.rs` (`EvalScope`, re-exports), `characteristics.rs` (effective/raw characteristics, static modifiers, prevention), `query.rs` (`evaluate_value/_condition/_predicate`, count queries, `matching_cards`, reference resolution), liveness (modifier/keyword expiry checks) in `mod.rs` or its own file by size; `tests.rs` holds the four test mods verbatim.
- `state/planner.rs` → `state/planner/`: `mod.rs` (plan/record types, `PaymentChoices`), `plan.rs` (`plan_payment`, node planners, validation, candidates, `reserve_ink`), `commit.rs` (`commit_payment`, `apply_operations`, `pay_cost`, `PayGate`/`pay_then`), `play.rs` (`play_options`, `plan_card_play`, `plan_turn_action_payment`), `sing.rs`, `shift.rs`; `tests.rs` verbatim.
- `state/game.rs` → `state/game/`: `mod.rs` (all public types, constructor, definitions registry), `zones.rs` (movement + `ZoneTransition`, deck ops, visibility/reveal), `objects.rs` (instance/object/ability lifecycle, exert/ready), `effects.rs` (generated effects, replacements, modifier/keyword-grant lifecycle, `expire_*`), `events.rs` (id allocation, `record_event*`, `apply_command`), `resources.rs` (lore, ink counters), `payment.rs` (payment modifiers, `quoted_cost`), `turn.rs` (phases, `advance_turn`, usage tracking); `tests.rs` verbatim.
- `resolution/machine.rs` → `resolution/machine/`: `mod.rs` (`Resolver`, `ResolutionLimits`, run loop, cursor work, per-player iteration), `choices.rs` (`submit_*`, `apply_choice`, selection steps, optional/modal), `effects.rs` (effect primitives: damage, movement, exert/ready/banish, reveal, play-for-effect, grants), `references.rs` (reference resolution, value/condition evaluation, bind/record helpers), `triggers.rs` (`TriggerWatcher`, queueing, bag barrier/resolution/finish), `replacements.rs` (duration checkpoints, `applicable_replacements`, game-state checks, guards), `matching.rs` (free predicate fns); `tests.rs` holds the four test mods verbatim as one file — distributing them into subject files would break `use super::*`, and test code is budget-exempt.
- `turn/machine.rs` → `turn/machine/`: `mod.rs` (`TurnError`, stage/flow enums, `TurnMachine`, setup/mulligan, submit API, `drive`), `steps.rs` (start/end-of-turn steps, checkpoint seeding), `actions.rs` (ink, play, ability, quest, challenge + validators).
- `tests/turn_actions.rs` → `tests/turn_actions/`: `main.rs` (mod declarations), `support/mod.rs` (all shared helpers, single copy), and ~10–12 test files grouped by action/theme (setup, turn structure, ink, play, abilities, shift, quest, challenge, triggers, statics/keywords, payment, durations, replay).

## Composition allowlist (task 4.1)

Recorded 2026-12-15, before the composition commit, per decision 3. The
composition commit may change only the items in this section; every other
public item, method, trait, variant, and signature must stay byte-identical
under the normalized listing diff.

Final component set (decision 4's candidate list, names as below; six new
types, five public and one private). One recorded deviation from the
candidate sketch: all nine private `*_id_gen` fields — including
`event_id_gen` — are grouped into `IdGenerators` instead of placing
`event_id_gen` on `EventLog`, so every generator lives in one private group;
`event_id_gen` was private either way, so the public listing is unaffected.

New component structs, all defined in `state/game/mod.rs` so their canonical
rustdoc paths are `lorcana_core::state::game::*`. The five public components
derive `Clone, Debug, Eq, PartialEq` (the same derives `GameState` and its
other public types use). `IdGenerators` is private with private fields and
derives `Clone, Copy, Debug, Default, Eq, PartialEq`; it does not appear in
the public listing.

| Component | GameState field (new) | Fields moved in (old GameState field → new path) |
| --- | --- | --- |
| `EventLog` | `pub events: EventLog` | `event_log` → `events.log`; `event_sequence` → `events.sequence` |
| `ModifierRegistry` | `pub modifier_registry: ModifierRegistry` | `modifiers` → `modifier_registry.characteristic` (type changes `BTreeMap<ModifierId, Modifier>` → `ModifierRegistry`; renamed from `modifiers` to `modifier_registry` in the 2026-12-16 amendment below so the registry's type change from the original `BTreeMap` field is visible at every use site); `rule_modifiers` → `modifier_registry.rule`; `keyword_grants` → `modifier_registry.keyword_grants` |
| `DurationRegistry` | `pub durations: DurationRegistry` | `generated_effects` → `durations.generated`; `replacements` → `durations.replacements` |
| `PlayerResources` | `pub resources: PlayerResources` | `lore` → `resources.lore`; `ink_drop_counters` → `resources.ink_drop_counters`; `exerted_ink` → `resources.exerted_ink` |
| `PaymentLedger` | `pub payments: PaymentLedger` | `payment_modifiers` → `payments.modifiers`; `payment_history` → `payments.history` |
| `IdGenerators` (private) | private `id_gens: IdGenerators` | `card_id_gen`, `object_id_gen`, `ability_id_gen`, `effect_id_gen`, `event_id_gen`, `modifier_id_gen`, `keyword_grant_id_gen`, `payment_id_gen`, `payment_modifier_id_gen` → `id_gens.<name minus the redundant `_id_gen` postfix>` (e.g. `card_id_gen` → `id_gens.card`). Recorded reason: clippy `struct_field_names` is denied workspace-wide, and inside a struct named `IdGenerators` the postfix is redundant. The fields are private, so the public listing is unaffected. |

GameState fields that stay directly on `GameState` (unchanged): `players`,
`turn`, `seed`, `definitions`, `instances`, `objects`, `zones`,
`ability_instances`, `usage_receipts`, `result`, `rng`.

Expected public-api listing delta, and nothing else:

- Removed: the 12 `pub lorcana_core::state::game::GameState::<field>: …`
  lines for `event_log`, `event_sequence`, `exerted_ink`,
  `generated_effects`, `ink_drop_counters`, `keyword_grants`, `lore`,
  `modifiers`, `payment_history`, `payment_modifiers`, `replacements`,
  `rule_modifiers`.
- Added: the 5 new `GameState` field lines (`durations`, `events`,
  `modifiers`, `payments`, `resources`).
- Added: `pub struct lorcana_core::state::game::{DurationRegistry, EventLog,
  ModifierRegistry, PaymentLedger, PlayerResources}` with their public field
  lines and every derived/auto impl line the derives produce (`Clone`, `Eq`,
  `PartialEq`, `Debug`, `StructuralPartialEq`, plus the blanket conversion
  and auto-trait markers cargo-public-api emits for any public struct).
- No method, trait, variant, or signature lines change.

Amendment 2026-12-16 (pre-merge review): the `GameState` registry field was
renamed `modifiers` → `modifier_registry` so its type change from the
original `BTreeMap` field is loud at every use site (`payments.modifiers`,
the `PaymentLedger` subfield, keeps its name). The only listing delta beyond
the table above is the field-name line itself.

## Risks / Trade-offs

- **Composition churn**: ~250 direct `GameState` field references across eval, planner, both machines, the workspace tests and `lorcana-cards` tests. Mitigation: compiler-guided migration in one isolated commit; suite green and API diff matching the allowlist are the exit criteria.
- **Public-field regrouping is a breaking change** for out-of-crate consumers of `GameState` fields. Verified none exist in the workspace; if external consumers appear, the allowlist documents exactly what moved.
- **Nightly toolchain** is needed for the gate only; the repo toolchain remains stable and no nightly code is introduced.
- Churn conflicts with any in-flight work; schedule after schema changes.
