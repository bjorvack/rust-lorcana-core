# Tasks

## 1. Confirm

- [x] 1.1 Confirm the gap against C1's triage report; discard this change if the vocabulary already exists.
  - Confirmed: the final triage (`report-pending-ability-triage` 2.4, after the dedicated `StaticModifier::HandInkable` static landed) still owns 3 "count as having" findings under this change. The inkable property existed only as a static-only special case; the characteristic-level vocabulary (`ModifierCharacteristic`) had no variant, so the generic `StaticModifier::Characteristic` static-grant path and `EffectExpr::ApplyModifier` could not name it.
  - Measured (2026-12-28 all-sets triage, `probe/report.md`): 3
    additional "count as having" findings in sets 5–14 (set 6 ×1,
    set 9 ×1, set 14 ×1).

## 2. Vocabulary

- [x] 2.1 Add the modifier characteristic; wire semantic validation (hand scope only).
  - `ModifierCharacteristic::Inkable`; semantic validation requires a hand-zone query target (and a resolvable owner) on the static-characteristic path, and rejects effect-created inkable modifiers outright.

## 3. Payments

- [x] 3.1 Read the modifier in ink legality and planner candidate selection.
  - The ink action's inkable check reads both static shapes per card (`hand_card_counts_as_inkable`). Ink-cost planning needs no separate read: ink obligations exert ready inkwell cards, which are inkable by construction (recorded in docs/costs-and-payments.md).

## 4. Tests and gate

- [x] 4.1 Unit and machine-level tests per scenario, then `scripts/docker-run.sh ./scripts/check.sh` green.
  - Machine: dedicated `HandInkable` scope-end and opponent-scope reads, plus the ink-obligation interplay (`an_ink_obligation_is_paid_from_the_inkwell_while_a_hand_inkable_static_holds`, `an_ink_obligation_ignores_hand_cards_even_under_a_hand_inkable_static`) in `tests/turn_actions/ink.rs`; runtime effect-created rejection `an_effect_created_inkable_modifier_fails_loudly` in `src/resolution/machine/tests.rs`. Unit: `hand_card_counts_as_inkable` per-player scope, per-card query matching, and the two loud-failure guards in `src/state/eval/tests.rs`.
  - Gate (2026-12-28): openspec 101/101, fmt, clippy -D warnings, card fmt, vocab, rustdoc -D warnings green; `cargo test --workspace` green except the known-red stale-artifact `lorcana-nn trained_agent` VocabHash failures (`the_trained_agent_loads_and_decides_deterministically`, `two_trained_agents_drive_a_deterministic_episode`), which are outside this change.
