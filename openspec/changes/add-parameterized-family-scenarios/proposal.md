# Proposal

## Why

Every Verified card requires referenced scenario evidence naming its
quoted definition ID. At 14-set scale that is the campaign's dominant
cost: ~2,300 remaining cards imply thousands of bespoke scenario
authorings even where the encodings are family-identical — 122 set-3
cards already repeat ~15 recurring behavior shapes. Authoring is the
bottleneck, not execution: scenarios run in milliseconds against the
headless machine. Sharing the *authorship* while keeping per-card
execution preserves the evidence contract at a fraction of the writing.

## What Changes

- Parameterized family scenarios: a scenario authored once over typed
  parameters (card under test, names, numbers, zones, expected amounts),
  instantiated per member card, and executed against the real turn
  machine once per member — each member credited as its own card under
  test by the existing per-card evidence rule.
- A family manifest binds member cards to their parameter values; the
  runner instantiates and executes every bound member.
- Loud divergence refusal: a member whose encoding or observed behavior
  diverges from the family shape fails its instance by name, and the
  evidence registry keeps per-instance results so one bad member cannot
  mask the family.
- The existing bespoke-scenario rule is unchanged: cards whose timing,
  targeting, payment, or multi-card interactions exceed the family
  shape keep dedicated scenarios.

## Capabilities

### Modified Capabilities

- `card-behavior-testing`: scenario families gain parameterized
  instantiation with per-member evidence credit and divergence
  refusals, alongside the existing declarative per-card scenarios.

## Impact

- `crates/lorcana-cards/src/coverage/` (evidence registry),
  the scenario runner harness, `docs/testing.md`,
  `docs/set-workflow.md` (evidence step of the batch flow).
- Independent of `add-proposed-encoding-contract` and
  `add-assisted-draft-apply`; benefits every batch from set 3 closure
  onward and is load-bearing for the sets 5–14 campaigns.
