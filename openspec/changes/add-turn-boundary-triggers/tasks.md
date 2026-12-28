# Tasks

## 1. Vocabulary

- [x] 1.1 Player scoping for `StartOfTurn`/`EndOfTurn` (your turn, each opponent's turn, any turn). Step 0 probe (before any production code) passed: the existing vocabulary already expresses all three scopes via the documented `ControllerIsActive` composition on the trigger's queue condition — `ControllerIsActive` for your turn (the encoded Beast – Tragic Hero pattern), `Not(ControllerIsActive)` for each opponent's turn, no condition for any turn. No new trigger field was added (a struct-variant scope would duplicate one behavior with two encodings), so there is no new scope to validate at load time. Pinned by `crates/lorcana-core/tests/turn_actions/turn_boundary.rs` per spec scenario; convention documented in `docs/expression-semantics.md` ("Player-scoped turn boundaries").
- [x] 1.2 "During an opponent's turn" window wordings route to the existing window flag: the wording's trigger is the inner event, not a boundary, so the qualifier becomes `Not(ControllerIsActive)` on the inner trigger's condition (and `ControllerIsActive` for "during your turn"). No new vocabulary; the triage keeps those wordings out of the boundary family and pinned by `your_turn_window_wordings_stay_out_of_the_turn_boundary_family`.

## 2. Templates

- [ ] 2.1 Turn-boundary trigger templates: prefix + condition (exerted state, board-state thresholds, per-turn event counts and negated counts) + clause families from the existing vocabulary. (Owned by the `draft_templates.rs` owner; all condition pieces it needs exist — `StateFilter::Exerted`, `CountKindPlayedThisTurn`, `EventCount { this_turn: true, owner }`, `ConditionExpr::Not` — and are pinned by the `turn_boundary.rs` tests.)
- [x] 2.2 Triage classifier routes the prefixes to this family, out of the unowned bucket: `turn-boundary` family owned by `add-turn-boundary-triggers` in `crates/lorcana-cli/src/triage_abilities.rs` (7 real placeholders re-routed; unit tests cover the positive prefixes and the "during your turn" exclusion).

## 3. Verification

- [x] 3.1 Tests per scenario; determinism of trigger ordering at the boundaries asserted; `scripts/docker-run.sh ./scripts/check.sh` green. Scenario tests, the "condition fails" test, and the ordering-determinism test live in `crates/lorcana-core/tests/turn_actions/turn_boundary.rs` (6 tests, all green in the gate). Gate status: openspec 100/100, fmt, clippy `-D warnings`, `lorcana-cli fmt --check`, `vocab --check`, and rustdoc `-D warnings --document-private-items` all green; workspace tests green except the two known pre-existing `lorcana-nn` `trained_agent` VocabHash failures (stale committed artifact, untouched per scope).