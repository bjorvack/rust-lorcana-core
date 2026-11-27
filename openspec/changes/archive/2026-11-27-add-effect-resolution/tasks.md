# Tasks

## 0. State support

- [x] 0.1 Attach resolvable payloads to queued work: bag entries and queued triggers carry the `EffectExpr` and trigger they resolve plus their creation context, instead of payload-less effect identifiers.
- [x] 0.2 Add the resolution context: bindings, a per-step actual-outcome ledger, per-player binding groups, and usage-receipt storage; evaluate `BoundValue`, `ActualOutcome`, `Sum`, and `CountDistinct` against it.
- [x] 0.3 Evaluate the full query vocabulary in game-state queries: name matching (including bound-reference any-name matching), classifications, inks, state filters, stat comparisons, group membership, exclusions, and stack positions.
- [x] 0.4 Drive the Start-of-Turn and End-of-Turn checkpoint phases so `UntilStartOfNextTurn`, `DuringNextTurn`, and `UntilEvent` durations evaluate instead of failing.
- [x] 0.5 Add the state primitives effects assume: draw from the deck top, shuffle a zone with the seeded RNG, and reveal or set visibility without moving a card.

## 1. Continuation core

- [x] 1.1 Implement explicit resolution steps for effect work, nested actions, payments, choices, bag barriers, game-state checkpoints, and duration checkpoints, and verify deep nested effects terminate deterministically.
- [x] 1.2 Implement ordered clause execution that continues independent clauses after a no-effect or failed clause, and verify dependent clauses consume actual outcomes.
- [x] 1.3 Add typed failure outcomes for unpayable costs, unavailable mandatory choices, declined options, and unsupported capabilities, and verify unsupported behavior fails loudly.

## 2. Choices and nested actions

- [x] 2.1 Implement validated card, player, name, mode, cost-branch, bag-ability, ordering, and mulligan choices, and verify only legal options are offered and illegal submissions are rejected.
- [x] 2.2 Implement nested-action timing with a parent-effect barrier, and verify a nested play waits for its parent and resolves before older bag triggers.
- [x] 2.3 Implement phased per-player execution so each phase completes for all players in turn order before any player begins the next phase, and verify phase continuations are tracked per player.

## 3. Game-state checks and bag

- [x] 3.1 Implement checkpointed game-state-check fixpoints that apply all results, queue triggers without resolving them, and repeat until stable, and verify transient lethal damage does not banish early.
- [x] 3.2 Implement per-player bag sets, active-player selection, full resolution, turn-order passing, and late trigger joining, and verify bag order matches official scenarios.
- [x] 3.3 Add regression tests for trigger guards, resolution conditions, usage receipts, floating triggers, delayed triggers, and once-per-resolution behavior.
- [x] 3.4 Implement the trigger lifecycle: evaluate guards when queueing and resolution conditions when resolving, consume usage receipts per policy, and keep floating and delayed triggers active outside their source object's presence in play.

## 4. Durations and replacements

- [x] 4.1 Implement typed duration expiry at official checkpoints, including end-of-turn ordering and expiry-trigger queueing.
  - Delivered: duration checkpoints scheduled at root-effect completion ahead of the game-state check, sweeping modifiers, generated effects, and replacements. Deferred to `add-turn-actions` (whose spec carries the end-of-turn ordering scenario): the end-of-turn interleaving of triggers and expiry, which requires the turn machine. See design.md.
- [x] 4.2 Implement pre-event replacement application with self-replacement first, affected-player choice, one application per event, duplicate non-stacking, and node-scoped partial replacement that rewrites only the targeted effect or event node, and verify no post-event undo is used.
- [x] 4.3 Add integration tests proving modified events produce correct history, triggers, and last-known information.

## 5. Determinism and quality gate

- [x] 5.1 Add property or invariant tests for fixpoint termination, bag exhaustion, replay determinism, and rollback without partial events.
- [x] 5.2 Update `docs/engine-model.md` and `docs/expression-semantics.md` only where implementation decisions refine them, and verify documented behavior matches tests.
- [x] 5.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after resolution behavior is reviewed and implemented.
- Use the resolution machine as the prerequisite for turn actions and full card behavior.
