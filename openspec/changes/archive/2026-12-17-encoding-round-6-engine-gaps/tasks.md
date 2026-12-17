# Tasks

## 1. Unnamed self-activated abilities (sword-in-the-stone)

- [x] 1.1 Derive grant-payload status in `activate_ability`: an empty-named activated ability is grant-only exactly when the same definition carries a static `GrantAbility` referencing its id; otherwise it activates directly.
- [x] 1.2 Tests: an unnamed ability with no referencing grant activates and pays its printed cost ({E}, 2 {I}); an empty-named ability its own grant references stays payload-only (`AbilityUnknown`); an unrelated grant payload in play does not change a neighboring unnamed ability; the committed cogsworth grant tests keep passing unchanged.

## 2. Cost-paid bindings (the-queen-disguised-peddler)

- [x] 2.1 Add `CostExpr::DiscardBound { selection, bind }` (Hand-zone shape check, identity-claiming duplicate rules) and its `QuotedCost` mirror.
- [x] 2.2 Thread `payment_bindings` through `NodePlan`/`PaymentPlan` (All merge, OneOf branch); the `DiscardBound` arm records the cards its own planned `DiscardCard` operations pay.
- [x] 2.3 Seed the activation seam's `EffectContext.bindings` from the plan; implement `PaidWith` in `reference_cards` and `Stat { of: PaidWith }` as a single-card printed-definition read with loud failures.
- [x] 2.4 Validate: collect an activated ability's cost bindings into its effect scope (a `PaidWith` name the cost never declares fails `unresolved-binding`); walk the bound selection.
- [x] 2.5 Tests: the Queen shape discards the chosen character and gains its printed {L}; a 0-lore character gains 0; a paid card without the read stat fails loudly after the payment applied; a missing payment binding fails loudly; the planner records the binding; validation resolves a declared payment and rejects an undeclared one.

## 3. Prevent playing cards (tiana-celebrating-princess)

- [x] 3.1 Add `StaticModifier::PreventPlay { players, kind }` and `GameState::play_prevention_applies` (while-source-in-play duration rule, static condition, player scope, kind match).
- [x] 3.2 Check at declaration on both play paths: `play_card` rejects with the new `play-prevented` before planning; the effect-play candidate loop fails as a play-restriction violation.
- [x] 3.3 Validate: reject iterated-player and binding-owner scopes; no character-only constraint.
- [x] 3.4 Tests: the prevented kind is refused while the source is in play (nothing moved or paid); other kinds and the controller's own kind still play; the condition gates the prevention; the prevention expires with the source; an effect-initiated play of the prevented kind fails.

## 4. Stat filters on play triggers (weight-set)

- [x] 4.1 Add `PlayedCardFilter.stat: Option<StatFilter>`; `played_card_matches` reads the played card's printed definition characteristic and evaluates the threshold at trigger time (loud on a missing stat).
- [x] 4.2 Validate: walk the stat threshold's value expression with an empty scope (binding reads are dead at trigger time).
- [x] 4.3 Tests: a 4 {S} play fires and a 3 {S} play does not; kind + classification + stat compose; validation accepts a fixed or count-based threshold and rejects a binding read.

## 5. Documentation

- [x] 5.1 `docs/card-schema.md`: the derived grant-payload rule, the `PreventPlay` shape, the played-card stat filter.
- [x] 5.2 `docs/expression-semantics.md`: `PaidWith` resolution, `PreventPlay`, the stat filter and its trigger-time threshold.
- [x] 5.3 `docs/costs-and-payments.md`: named payments (`DiscardBound` → plan bindings → effect context → printed-definition reads).
- [x] 5.4 `docs/engine-model.md`: play prevention on both paths; payment bindings on the activation action; `docs/set-2-status.md` rows for the four cards.

## 6. Gate

- [x] 6.1 `cargo fmt --all`, then `./scripts/check.sh` green.
