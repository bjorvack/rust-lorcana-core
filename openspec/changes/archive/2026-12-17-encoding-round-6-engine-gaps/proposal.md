# Proposal

## Why

Batch 11 — the final encoding batch — left exactly 4 Set 2 cards parked on the last missing engine primitives. This round implements those four primitives so a mini-batch can finish Set 2:

1. **Unnamed self-activated abilities** — Sword in the Stone prints an activated ability with no name. Design D9 reserves empty-named activated abilities for grant payloads (they are legal only through an active static grant), so the card's own ability was inexpressible without inventing a printed name (misrepresentation) or a phantom self-grant (worse).
2. **Cost-paid bindings** — The Queen – Disguised Peddler's activation discards a character and gains lore equal to its {L}. `ReferenceExpr::PaidWith` was declared but unimplemented, `CostExpr::Discard` carried no binding, and the activation seam passed empty effect bindings.
3. **Prevent playing cards** — Tiana – Celebrating Princess ("opponents can't play actions", CR 1.2.2's supersession example). `StaticModifier::Prevent` denies only object actions (Quest/Challenge/Ready/SingSongs); a played card is not an in-play object yet, so a kind-scoped play prevention was needed.
4. **Stat filters on play triggers** — Weight Set ("Whenever you play a character with 4 {S} or more, …"). `PlayedCardFilter` had no characteristic comparison.

## What Changes

- **Grant-payload status is derived, not declared**: an empty-named activated ability is a grant payload exactly when a static `GrantAbility` on the same definition references its id — that is the typed marker, and it keeps the committed cogsworth encoding and its tests untouched. An empty-named ability no grant references is an unnamed printed ability of the card itself and activates directly, paying its cost like any named one.
- **`CostExpr::DiscardBound { selection, bind }`** discards and records the paid cards as a named payment binding. The planner collects the binding into `PaymentPlan.payment_bindings` (mirrored on `QuotedCost`), and the activation seam seeds it into the resolving effect context. `PaidWith` resolves there: `reference_cards` treats it like a card binding, and `Stat { of: PaidWith(..) }` reads the single paid card's printed definition characteristic (the paid card has left play), failing loudly on a multi-card binding, a missing stat, or an unbound name.
- **`StaticModifier::PreventPlay { players, kind }`** prevents the scoped players from playing cards of the denied kind. Both play paths check it at declaration, superseding permission (CR 1.2.2): a hand play is rejected with the new `play-prevented` rejection, an effect-initiated play fails as a play-restriction violation, each without paying anything. The static's own `condition` carries the while-clauses ("while exerted and hand empty"); validation rejects iterated-player and binding-owner scopes.
- **`PlayedCardFilter.stat`** is a `StatFilter` compared against the played card's printed definition (same provenance discipline as the classification and name filters), with the threshold expression evaluated at trigger time from the watcher's scope; validation walks the threshold's value expression.
- Docs: `card-schema.md` (payload derivation rule, `PreventPlay` shape, played-card stat filter), `expression-semantics.md` (`PaidWith` resolution, `PreventPlay`, the stat filter), `costs-and-payments.md` (named payments), `engine-model.md` (play prevention on both paths, payment bindings on activation).

Constraint honored: `crates/lorcana-cli` constructs the touched enums additively (`DiscardBound`, `PreventPlay` are new variants) and keeps compiling untouched; no committed card file changes.

## Capabilities

### Modified Capabilities

- `expression-language`: the derived grant-payload rule, the `PreventPlay` static modifier, the `PaidWith` payment reference, and the played-card stat filter.
- `payments`: named payment bindings from cost leaves to the resolving effect context.
- `turn-actions`: play prevention as a declaration-time play limiter on both play paths.

## Impact

- `crates/lorcana-core`: `expression/{values,cost,ability}.rs`, `state/payment.rs`, `state/planner/{mod,plan,sing}.rs`, `state/eval/{characteristics,query}.rs`, `resolution/machine/{matching,effects}.rs`, `turn/{command,machine/actions}.rs`, plus tests.
- `crates/lorcana-cards/src`: `semantic.rs` validation (cost bindings in the activated-ability scope, `PreventPlay` scopes, played-card stat walk).
- Docs: `card-schema.md`, `expression-semantics.md`, `costs-and-payments.md`, `engine-model.md`, `set-2-status.md`.
- Untouched: `cards/**`, `crates/lorcana-cards/tests/**`, `crates/lorcana-cli/**`.
