# Tasks

## 1. Confirm

- [x] 1.1 Re-verify the probe: the existing surface cannot bind a banish
  cost's paid card for a later characteristic read. Discard this change if
  the vocabulary already exists.
  - Re-verified 2026-12-29 at e856a65: `CostExpr::Banish` records no payment
    binding; `PaymentRecord` drops the bindings the plan collected, so the
    resolution machine's PayThen step cannot seed them; a live `PaidWith`
    read requires every bound card in play, which a banished card never is.
  - Additional gap found while wiring: the planner's cost-candidate query
    silently ignored the `keyword` filter, so a Reckless-scoped cost would
    have planned any of your characters; `candidates_for_query` now applies
    it (effective keywords in play, printed elsewhere — CR 6.4.2.3).

## 2. Vocabulary

- [x] 2.1 Add `CostExpr::BanishBound { selection, bind }` with the CR 6.7.7
  and CR 6.1.5.1 doc references, shape validation (play-zone selection,
  identity-claiming membership), and the `QuotedCost` mirror.

## 3. Payment machinery

- [x] 3.1 Carry `PaidBinding` (cards + last-known characteristics) through
  plan, commit, and record; the BanishBound planning arm snapshots the paid
  cards' characteristics from the pre-payment state.
- [x] 3.2 Seed the declared payment bindings into the resolving effect's
  context on both seams: the resolution machine's Payment step (PayThen) and
  the turn machine's ability activation.

## 4. Reads and validation

- [x] 4.1 Answer the `PaidWith` characteristic read from the recorded
  last-known detail; keep the printed-definition read for bindings without a
  snapshot; fail loudly on an unrecorded characteristic or unknown name.
- [x] 4.2 Semantic validation: BanishBound collects its binding into the
  cost's binding scope, reads its selection, and rejects non-play selections.

## 5. Tests and gate

- [x] 5.1 Machine tests per spec scenario (last-known strength honored,
  loud failures, play-zone validation, unpayable skip) plus planner-seam and
  turn-machine integration tests with synthetic fixtures only.
- [x] 5.2 `scripts/docker-run.sh ./scripts/check.sh` green; docs updated in
  the same change (`costs-and-payments.md`, `expression-semantics.md`).
