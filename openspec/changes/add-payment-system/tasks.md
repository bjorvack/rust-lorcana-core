# Tasks

## 0. Runtime state support

- [x] 0.1 Add ready and exerted state to inkwell card instances, place inked cards ready, and expose available-ink queries over ready ink cards.
- [x] 0.2 Represent ink drop counters in the Inkwell and support their removal as a payment resource distinct from ink cards.
- [x] 0.3 Add atomic exert and ready transitions for in-play objects and ink cards, usable inside payment transactions.
- [x] 0.4 Add payment modifier storage with source, scope, and duration, and verify quoted totals never rewrite declared costs.
- [x] 0.5 Record payment reference, purpose, and consumed resources on payment-caused events, and verify historical queries distinguish paid ink from removal for another purpose.

## 1. Cost algebra

- [ ] 1.1 Implement no-cost, unordered complete obligation sets, exclusive branches, and atomic payment leaves, and verify representative costs parse and validate.
- [ ] 1.2 Validate nested composition, invalid selections, and kind/zone requirements statically, detect overlapping obligations at plan time, and verify malformed costs fail with stable diagnostics before runtime use.
- [ ] 1.3 Add unit tests proving one payment cannot satisfy two obligations and exactly one exclusive branch is selected.

## 2. Quote and payment planning

- [ ] 2.1 Implement the distinction between declared cost, quoted cost, and concrete plan, and verify payment modifiers do not rewrite printed or declared cost.
- [ ] 2.2 Implement branch selection, nested flattening, selection requests, resource reservation, and payment ordering, and verify legal plans for ink paid through ready ink cards and/or removed ink drop counters, exert, discard, banish, move, counter removal, and lore-loss obligations.
- [ ] 2.3 Implement atomic application and rollback, and verify a failed plan leaves no partial state change or payment event, including un-exerting tentatively spent ink.

## 3. Payment context and history

- [ ] 3.1 Implement payment records with selected objects, operations, purpose, consumed resources, counters, source context, and generated bindings.
- [ ] 3.2 Make completed payment context available to dependent effects and verify singers, revealed names, and payment-purpose history resolve from the record.
- [ ] 3.3 Emit payment events only after successful application and verify historical event queries can distinguish paid ink from ink removed for another purpose.

## 4. Alternate costs and effect costs

- [ ] 4.1 Implement normal, Shift, singing, and free play as complete play options with requirements and costs, and verify only one option is selected and applied.
- [ ] 4.2 Verify generalized Shift accepts non-ink costs and target requirements without reducing Shift to a numeric discount.
- [ ] 4.3 Implement `PayThen` cost gating for mandatory and optional clauses through the minimal continuation seam, and verify dependent effects do not execute after payment failure.
- [ ] 4.4 Implement generic collection of additional turn-action costs and verify a synthetic additional cost is planned through the shared algebra.

## 5. Payment matrix, documentation, and quality gate

- [ ] 5.1 Add tests for every entry in the payment matrix in `docs/costs-and-payments.md`, using representative official cards or synthetic fixtures with cited rules.
- [ ] 5.2 Update `docs/costs-and-payments.md` if implementation decisions refine the model, and verify the documented behavior matches tests.
- [ ] 5.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after payment behavior is reviewed and implemented.
- Use the payment planner as the prerequisite for turn actions, keywords, and full card content.
