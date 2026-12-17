# Design

## Item 1: unnamed self-activated abilities — derived payload status

The item suggested an explicit optional marker on `ActivatedAbility` (e.g.
`payload_only: bool`). Both halves of that shape are blocked by the ground
rules, and both blocks are hard:

- Setting the marker on cogsworth's committed payload would require editing
  `cards/cogsworth-talking-clock.ron` (forbidden: `cards/**`).
- Adding the field at all breaks `crates/lorcana-cli/src/main.rs`, which
  constructs `ActivatedAbility` as a full struct literal (forbidden:
  `crates/lorcana-cli/**`), and the CLI compiles inside the quality gate.

So the marker is **derived from data the definition already carries**: an
empty-named activated ability is a grant payload exactly when the same
definition carries a static `GrantAbility` referencing its id. This is
faithful to the printed cards — cogsworth's payload exists only inside the
quoted grant text (referenced), while Sword in the Stone prints the ability
as its own (unreferenced) — and to D9's rationale: the empty name keeps an
ability off the printed-ability surface, and the referencing grant is what
makes it payload-shaped. Name emptiness alone never decides; a named ability
stays directly activatable even when granted (a granter that prints and
grants the same ability keeps its own copy).

Consequences checked against the committed tests: cogsworth's payload stays
grant-only (its own static references it, and cogsworth lacks Reckless, so
the grant does not cover itself → `AbilityUnknown`, unchanged); a matching
bearer activates through the grant (unchanged); a granter removed ends the
grant (unchanged). New tests pin the sword shape and the adjacency case (a
payload card in play does not make a neighboring unnamed ability payload).

## Item 2: named payments — a new cost leaf, not a changed one

`CostExpr::Discard` cannot gain a `bind` field: the CLI's cost samples
construct it as `Discard(Box::new(..))` and the CLI is frozen. A new
additive variant `DiscardBound { selection, bind }` mirrors the existing
`EffectExpr::Discard { selection, bind }` shape (selection plus optional
binding is the established "bind what this step paid/affected" pattern).

Binding plumbing follows the plan's existing structure rather than
threading through commit: `QuotedCost` gains the mirrored leaf (declared
and quoted trees stay shape-identical), `NodePlan` and `PaymentPlan` gain a
`payment_bindings: BTreeMap<BindingId, Vec<CardInstanceId>>` merged exactly
like operations (All children, the chosen OneOf branch), and the
`DiscardBound` arm reads the paid instances back from its own planned
`DiscardCard` operations. The activation seam seeds
`Binding::Cards` into `EffectContext.bindings`, which `for_effect` already
seeds into the resolver's `ResolutionContext` — the established carried-
bindings path from round 3.

`PaidWith` resolution is deliberately narrow: `reference_cards` treats it
like `Binding` (a card group from the context), and `Stat { of: PaidWith }`
reads the **printed definition** characteristic of exactly one bound card.
A live-characteristic read is unanswerable — the paid card is usually in
the discard — so the definition read is the honest one, matching the
provenance discipline of the played-card filters. `Stat { of: Binding }`
stays unsupported (a bound in-play card's *current* value is a different
feature with different semantics); `DamageOn { of: PaidWith }` stays in the
loud catch-all. Validation pre-resolves an activated ability's declared
cost bindings into the effect's scope, so `PaidWith("discarded")` resolves
exactly when the cost declared the payment.

## Item 3: play prevention — a player-scoped static, checked on both paths

`Permission` stays object-scoped (quest/challenge/ready/sing): a played
card has no object yet, so a new `StaticModifier::PreventPlay { players,
kind }` scopes **players** with a `KindFilter` instead. `players` reuses
`PlayerRef` (`You`/`Opponent`/`Any` resolve from the static source's
controller); `Iterated`/`OwnerOf` are rejected by validation and fail
loudly at evaluation, mirroring `AdditionalInk`'s scope rules. No target
means no character-only constraint — an item may lock actions as well as a
character.

Evaluation mirrors `prevention_applies`: scan `in_play_static_abilities`,
enforce the while-source-in-play duration rule loudly, evaluate the
static's own condition with the source as scope, then check player scope
and kind. Both play paths check at declaration, before any planning: the
turn machine rejects with a new `RejectionKind::PlayPrevented` (the
established prevent UX is a rejection, not an engine error), and the
effect path folds the check into candidate validation so a refused
candidate leaves no partial play. Generated (rule-modifier) prevention
stays object-scoped and untouched — no current wording needs a generated
player-level play lock, and the registry's target type cannot express one
without a wider change.

## Item 4: played-card stat filter — reuse `StatFilter`, read definitions

`PlayedCardFilter` gains `stat: Option<StatFilter>`, mirroring
`CardQuery.stat`'s shape and naming. The comparison reads the played card's
printed definition (instances keep their definition after leaving play —
the same discipline as the classification/name filters), and the threshold
`ValueExpr` evaluates at trigger time with a state-only scope where no
effect bindings exist; validation walks the threshold with an empty scope,
so a binding read there fails validation instead of silently never
matching. A definition without the requested stat fails loudly rather than
reading as zero. `PlayedCardFilter` loses its unused `Hash` derive — its
new field holds a `ValueExpr`, which is not `Hash`, and nothing required
the filter to be hashable.

## Alternatives considered

- **`payload_only` marker on `ActivatedAbility`** — the item's primary
  shape; blocked by the frozen CLI literal and the frozen cogsworth card
  file (see above).
- **`CostExpr::Paid { payment, bind }` wrapper naming any payment** — more
  general, but it threads through the declared/quoted tree pairing, branch
  planning, and ink-partitioning invariants of the planner for no current
  wording; the leaf-shaped `DiscardBound` extends the planner additively.
- **`Permission::PlayActions` on the existing `Prevent`** — wrong shape:
  `Permission` is object-scoped and checked against an in-play target,
  which a played card does not have.
