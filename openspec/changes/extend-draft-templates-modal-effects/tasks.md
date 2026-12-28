# Tasks

## 1. Templates

- [ ] 1.1 Modal headers: "Choose one:", "Choose up to N:", "Choose any number:"; bullet-mode clauses compose per mode into `ChooseOne`/`ChooseModes`.
- [ ] 1.2 A partially matching mode refuses the whole ability.

## 2. Oracle and apply

- [ ] 2.1 Re-derive Sets 1/2 committed modal encodings; require equality before applying to Sets 3/4.

## 3. Gate

- [ ] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green.

## Notes

- 1.1/1.2/2.1 not landed: no committed Set 1/2 hand encoding uses the
  "Choose one:" / "Choose up to N:" bullet-header text form (committed
  modals are natural-language "banish her or return...", "either...or...",
  "Put it on either the top or the bottom..." shapes). Per oracle
  discipline, the header family has no committed precedent to pin it;
  landing it would be an ungated template. The 5 pending mode-header cards
  (set 3: mauis-fish-hook SHAPESHIFT, simba-fighting-prince STEP DOWN OR
  FIGHT; set 4: camilo-madrigal-prankster MANY FORMS, make-the-potion,
  the-plank WALK!) remain for a hand/precedent-first pass. `it-calls-me`
  is a selection-quantity wording, not a mode header.
- Landed alongside this change (per assignment): "Once during your turn,
  whenever …" trigger prefix → `UsagePolicy::OncePerTurn` (synthetic pin;
  no committed card text in corpus). "Whenever a card is put into your
  inkwell, …" → `TriggerExpr::CardInked { inkwell: Some(You), card: None }`
  (synthetic pin; real pending text: gramma-tala-spirit-of-the-ocean, set
  3, still unencoded). "Whenever you pay N {I}…" (+ optional "or less") →
  `TriggerExpr::PaymentApplied { player: Some(You), kind: Ink, amount }`
  (synthetic pin; no committed card text in corpus).
