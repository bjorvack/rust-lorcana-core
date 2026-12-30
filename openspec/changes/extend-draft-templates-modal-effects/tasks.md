# Tasks

## 1. Precedent pass (folded in 2026-12-29)

- [x] 1.0 Encode the five pending mode-header cards first, through the
  proposed-encoding contract's authored path (`add-proposed-encoding-contract`):
  set 3 mauis-fish-hook SHAPESHIFT and simba-fighting-prince STEP DOWN OR
  FIGHT; set 4 camilo-madrigal-prankster MANY FORMS, make-the-potion,
  the-plank WALK! Each gets scenario evidence and its coverage entry's
  `interpretation` field records the mode reading. These committed
  encodings are the precedent task 3.1's oracle extends over.
  Landed 2026-12-30 (5f6e84d): four cards Verified with scenario
  evidence; mauis SHAPESHIFT committed as precedent while IT'S MAUI
  TIME! stays Pending — a named blocker needing a free-ability
  activation primitive (`PaymentReduction` targets play costs only; no
  `AbilityActivated` event kind; candidate `add-engine-primitive`
  change). The scenario DSL gained `Choice::Mode`; declarative runs
  defer the unused-choice check to `check_expect` (handwritten tests
  keep the strict per-pump check). The superseded
  `propose_refuses_modal_choice` pin was rewritten at merge
  (`propose_refuses_mauis_remaining_static`).

## 2. Templates

- [x] 2.1 Modal headers: "Choose one:", "Choose up to N:", "Choose any number:"; bullet-mode clauses compose per mode into `ChooseOne`/`ChooseModes`.
- [x] 2.2 A partially matching mode refuses the whole ability.

## 3. Oracle and apply

- [x] 3.1 Re-derive Sets 1/2 committed modal encodings plus the task 1.0
  mode-header encodings; require equality before applying to Sets 3/4.

## 4. Gate

Landed 2026-12-30 (ad01d81 + the apply): the five task-1.0 encodings
pinned two-way
(`the_mode_header_precedents_rederive_unchanged`), set-1/2
natural-language modals pinned unclaimed, starlight-vial applied
deterministically. The apply for set 4 stays gated on set-3 closure.

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green. Green on main after the merge + conflict fix (af369cf).

## Notes

- 2.1/2.2/3.1 not landed: no committed Set 1/2 hand encoding uses the
  "Choose one:" / "Choose up to N:" bullet-header text form (committed
  modals are natural-language "banish her or return...", "either...or...",
  "Put it on either the top or the bottom..." shapes). Per oracle
  discipline, the header family has no committed precedent to pin it;
  landing it would be an ungated template. Task 1.0 creates that
  precedent with the five pending mode-header cards (set 3:
  mauis-fish-hook SHAPESHIFT, simba-fighting-prince STEP DOWN OR
  FIGHT; set 4: camilo-madrigal-prankster MANY FORMS, make-the-potion,
  the-plank WALK!) instead of leaving them for an unowned pass.
  `it-calls-me` is a selection-quantity wording, not a mode header.
- Landed alongside this change (per assignment): "Once during your turn,
  whenever …" trigger prefix → `UsagePolicy::OncePerTurn` (synthetic pin;
  no committed card text in corpus). "Whenever a card is put into your
  inkwell, …" → `TriggerExpr::CardInked { inkwell: Some(You), card: None }`
  (synthetic pin; real pending text: gramma-tala-spirit-of-the-ocean, set
  3, still unencoded). "Whenever you pay N {I}…" (+ optional "or less") →
  `TriggerExpr::PaymentApplied { player: Some(You), kind: Ink, amount }`
  (synthetic pin; no committed card text in corpus).
