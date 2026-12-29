# Proposal

## Why

Set 3's action DiveBomb reads "Banish one of your characters with Reckless to
banish chosen character with less {S} than that character." The cost shape
exists (`CostExpr::Banish(Selection)`), but the banished card cannot be
referenced afterwards: the banish leaf records no payment binding, the
completed payment record drops the bindings a cost leaf declared, and the
resolution machine's PayThen step seeds nothing from them. A live read of the
paid card also cannot work — the card left play — so the dependent comparison
would fail loudly or silently mis-answer. Comprehensive Rules 6.7.7 ("last
known detail") pins what the read must answer: the characteristic's value just
before the card left play, including modifiers such as a strength bonus.

Probe (re-verified 2026-12-29 at e856a65): the surface cannot express this.
`CostExpr::Banish(Box<CardSelection>)` carries no binding
(`crates/lorcana-core/src/expression/cost.rs`); only `DiscardBound` populates
`payment_bindings`, and `PaymentRecord` does not carry them at all
(`crates/lorcana-core/src/state/planner/commit.rs`), so the resolution
machine's Payment step cannot seed them
(`crates/lorcana-core/src/resolution/machine/mod.rs`). A `PaidWith` read on a
bound card requires every bound card in play
(`crates/lorcana-core/src/state/eval/query.rs`), which a banished card never
is.

## What Changes

- Typed `CostExpr::BanishBound { selection, bind }`: a banish cost leaf that
  records the cards it banished under a named payment binding, together with
  their last-known characteristics read just before the payment applied
  (CR 6.7.7).
- Payment plans and completed payment records carry the declared bindings
  (cards + last-known characteristics); the resolution machine's PayThen step
  seeds them into the dependent effect's resolution context, mirroring what
  the turn-machine activation seam already does for `DiscardBound`.
- The `PaidWith` characteristic read answers from the recorded last-known
  detail when the binding carries one, and from the printed definition
  otherwise; a binding without the requested characteristic fails loudly.
- Semantic validation: a bound banish selection must draw from the play zone
  (last-known detail exists only for cards that were in play), and the
  binding name joins the cost's declared binding scope.
- Unpayable bound banish costs skip their dependent clause as a recorded
  failure (CR 6.1.5.1) — existing machinery, pinned by a scenario.

## Capabilities

### Modified Capabilities

- payments: bound banish payments record the paid cards and their last-known
  characteristics (CR 6.7.7).
- effect-resolution: PayThen seeds the dependent effect's context with the
  payment bindings its cost declared.

## Impact

- `crates/lorcana-core/src/expression/cost.rs` — `CostExpr::BanishBound`
  variant, shape validation (play zone), identity-claiming set.
- `crates/lorcana-core/src/state/payment.rs` — `QuotedCost::BanishBound`,
  quote pass-through.
- `crates/lorcana-core/src/state/planner/mod.rs` — `PaidBinding` record type;
  plan and record carry `payment_bindings: BTreeMap<BindingId, PaidBinding>`.
- `crates/lorcana-core/src/state/planner/plan.rs` — BanishBound planning arm;
  last-known-characteristic snapshot helper; DiscardBound arm builds
  `PaidBinding`.
- `crates/lorcana-core/src/state/planner/commit.rs` — the payment record
  copies the plan's payment bindings.
- `crates/lorcana-core/src/state/context.rs` — `Binding::PaidCards`.
- `crates/lorcana-core/src/state/eval/query.rs` — the paid-card
  characteristic read answers from last-known detail.
- `crates/lorcana-core/src/resolution/machine/mod.rs` — the Payment step seeds
  declared payment bindings before the dependent effect resolves.
- `crates/lorcana-core/src/turn/machine/actions.rs` — activation seeds
  `Binding::PaidCards` from the plan's bindings.
- `crates/lorcana-cards/src/semantic.rs` — binding scope collection and
  selection read for BanishBound.
- `docs/costs-and-payments.md`, `docs/expression-semantics.md` — named
  payments and last-known detail semantics.
- Tests: cost-shape unit tests, semantic validation tests, planner-seam and
  machine-level tests per scenario, turn-machine integration tests.
- Out of scope: encoding DiveBomb itself (follows in `encode-set3-*`); card
  data and fixtures are untouched.
