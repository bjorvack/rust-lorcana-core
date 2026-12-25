# Design: Shift variants (Set 4 scope)

Shift is already modeled as a keyword carrying a typed `CostExpr` and a
`ShiftTargetRequirement`, so the engine's alternate-cost payment algebra does
not need to change for the variants Set 4 introduces. This change extends the
importer and the target requirement to those variants, keeps the generated
reminder text faithful to the printed card, and leaves variants whose runtime
behavior is not implemented as loud import blockers.

Rules baseline: [Comprehensive Rules 2.3.0 §8.10](https://lorcana.gg/rules/comprehensive-rules/#r-8-10),
with alternate costs in [CR 1.5.5](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-5-2)
and payment modifiers in [CR 1.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-4).
Reminder text is not rules text ([CR 1.1.7](https://lorcana.gg/rules/comprehensive-rules/#r-1-1-7)),
but the printed variant keyword *is* rules text and determines the cost and
target; it must never be silently widened or dropped.

## Scope: which cards need this (task 1.1)

Counts from the pinned snapshots (`research/sets/set-N/abilities.json`),
from `lorcana-cli import-set --set N`:

| Set | `add-shift-variants` findings | Shapes |
| --- | --- | --- |
| 4 | 6 | 5 `Shift: Discard …` (song / 2 / action / character / item / location) + 1 either-name target |
| 6 | 1 | `"named Chip or Dale"` target |
| 7 | 2 | `Universal Shift`, `Puppy Shift` |
| 13 | 22 | 12 `"named A or B"` targets, 10 combined/named variants |
| 14 | 1 | `Shift Remove 2 ink drops` |

Set 4's non-ink cost shapes are:

| Card | Printed Shift line |
| --- | --- |
| Ursula – Eric's Bride | `Shift: Discard a song card (You may discard a song card to play this on top of one of your characters named Ursula.)` |
| Flotsam & Jetsam – Entangling Eels | `Shift: Discard 2 cards (You may discard 2 cards to play this on top of one of your characters named Flotsam or Jetsam.)` |
| Diablo – Devoted Herald | `Shift: Discard an action card (You may discard an action card to play this on top of one of your characters named Diablo.)` |
| Li Shang – Valorous General | `Shift: Discard a character card (You may discard a character card to play this on top of one of your characters named Li Shang.)` |
| Olaf – Carrot Enthusiast | `Shift: Discard an item card (You may discard an item card to play this on top of one of your characters named Olaf.)` |
| Aladdin – Brave Rescuer | `Shift: Discard a location card (You may discard a location card to play this on top of one of your characters named Aladdin.)` |

The 22 standard `Shift N` ink-cost cards in Set 4 import unchanged.

### Implemented now

- **Alternative-cost Shift** (`Shift: Discard …`, `Shift Remove N ink drops`)
  into the existing `CostExpr::Discard` and `CostExpr::RemoveCounters`
  leaves. The cost is paid through the shared planner under
  `PaymentPurpose::AlternateCost` (CR 8.10.1, CR 1.5.5.2). Removing ink drops
  for Shift is not paying ink ([docs/costs-and-payments.md](../../docs/costs-and-payments.md#shift)).
- **Either-name target requirement**, `ShiftTargetRequirement::Named(Vec<String>)`,
  for `"on top of one of your characters named A or B"`. A target matches if
  its name matches any listed name, including a dual-named target's
  `also_named` entries ([docs/future-compatibility.md](../../docs/future-compatibility.md#dual-named-characters)).
- **Exact printed-reminder check** on every non-ink Shift import: the generated
  keyword reminder from the typed `Keyword::Shift` must equal the printed
  Shift line verbatim (after `{I}`/`⬡` normalization). A qualifier the typed
  cost or target requirement does not carry — such as "non-character card" —
  refuses the import instead of silently dropping it.

### Deliberately not implemented yet

Set 4 does not need CR 8.10.8's Duo Shift, Combo Shift, Temporary Shift,
Potato Shift, or combined variants (CR 8.10.9), nor the distinct keyword
wordings of Universal Shift, `[Classification] Shift`, and named Shift
variants (`Madrigal Shift`, `Floodborn Shift`, `Puppy Shift`, …). The importer
continues to fail loudly on those with the `add-shift-variants` blocker naming
the card. Supporting them requires multi-target stacks, delayed triggers, and
non-character targets; those are separate runtime work, not a parsing change.

## Typed representation (tasks 2.1, 2.5)

`ShiftTargetRequirement` gains one additive variant:

```rust
pub enum ShiftTargetRequirement {
    SameName,
    Named(Vec<String>), // "named A or B": any one of these names
    Classification(Classification),
    Any,
}
```

`shift_targets` (CR 8.10.1 / 8.10.8) checks `Named(names)` with
`target_definition.name.matches_any_name(name)` for any listed name.
`SameName` keeps its exact printed-name comparison so earlier set behavior is
unchanged. `PlayOption` and `derive_play_options` already carry both cost and
target requirement from the keyword, so no registry change is needed.

The importer's `map_keywords` handles `"Shift"` without a numeric
`keyword_value_number` by parsing the structured `fullText` keyword line:

- `Shift: Discard [a|an|N] [<kind>] card[s]` → `CostExpr::Discard` with a
  `CardQuery` over `Zone::Hand`, `PlayerRef::You`, and `KindFilter` matching
  `song`, `action`, `character`, `item`, `location`, or `Any` (for plain
  "cards"), and `Quantity::Exactly(n)`. Articles `a`/`an` map to `n = 1`; the
  plural count maps to `n >= 2`.
- `Shift Remove N ink drops` → `CostExpr::RemoveCounters` with `CounterId`
  `"ink_drop"` and `Quantity::Exactly(n)`.
- Every other non-ink Shift line (or a printed reminder that disagrees with
  the typed rendering) records a `shift wording` finding blocked by
  `add-shift-variants` naming the card.

`shift_target_requirement` gains one branch: `"characters named A or B"`
splits on `" or "` into `Named([A, B])`. Comma-separated multi-target wordings
("named A, one named B, or one of each") stay refused.

## Reminder text generation

`keyword_reminder_text` derives both the Shift label and the payment clause
from the typed `CostExpr`, keeping ink-cost output byte-identical to the
existing corpus:

| Typed cost | Generated line prefix |
| --- | --- |
| `Ink(Fixed(n))` | `Shift {n} (You may pay {n} {I}` |
| `Discard(Exactly(1), Song)` | `Shift: Discard a song card (You may discard a song card` |
| `Discard(Exactly(2), Any)` | `Shift: Discard 2 cards (You may discard 2 cards` |
| `RemoveCounters("ink_drop", Exactly(2))` | `Shift Remove 2 ink drops (You may remove 2 ink drops` |

The target clause renders `SameName` as `" named {card_name}"` and `Named`
as `" named {A or B}"`. An unsupported Shift cost shape renders an explicit
unsupported marker rather than `Shift 0`, so a canonical-text check fails
loudly instead of pretending the cost is free.

This keeps `CardDefinition::rules_text()`, `migrate::place_text`, and
`crosscheck` aligned with the printed text without storing display text as
behavior.

## Verification (tasks 3.1, 3.2)

- Core unit tests: `shift_targets` accepts either-name targets and rejects
  unrelated names; discard-cost and ink-drop-removal Shift payments succeed
  through `plan_shift`/`pay_shift` and fail with an incomplete hand or
  insufficient ink-drop counters; `keyword_reminder_text` renders each Set 4
  cost and target shape.
- Importer unit tests: parsing for all Set 4 cost kinds, the either-name
  target, and loud refusal of unrecognized non-ink Shift wordings/reminders.
- Set 4 behavior tests exercising the six new Shift cards through the real
  play path, plus `import-set --set 4 --write`, `draft --set 4 --apply`, and
  the coverage/verification round.
- Documentation: update `docs/costs-and-payments.md`, `docs/set-import-findings.md`,
  and the OpenSpec spec delta and tasks.
