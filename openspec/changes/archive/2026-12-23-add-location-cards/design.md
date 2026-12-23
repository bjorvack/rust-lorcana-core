# Design: Add location cards

## Scope and measured demand

The all-sets importer dry run records **99 Location blockers across 10 sets**
(sets 3–7 and 9–14; see [`docs/set-import-findings.md`](../../../docs/set-import-findings.md)).
Every pinned location card has a `CardKind::Location { version, move_cost,
willpower, lore }` shape already present in the schema, but validation, play,
movement, challenge, and query/condition vocabulary reject it.

This change implements the **location runtime** so that location cards, moving
characters, location lore, location damage/banishment, challenging locations,
and location-relative queries/conditions work through general primitives.
Location abilities whose wording needs vocabulary outside this change (for
example granting activated abilities, cards under a location, ink drops, or
"once during your turn" usage receipts) continue to fail loudly at validation
or resolution rather than becoming no-ops.

## Official rules basis

Baseline: [Comprehensive Rules 2.3.0](https://duels.ink/rules/en/2.3.0)
(effective October 16, 2026; official PDF
[CRUpdate_EN_Oct-2026](https://files.disneylorcana.com/CRUpdate_EN_Oct-2026.pdf)).

- **CR 3.2.2.2** — Set step: the active player gains lore from locations they
  have in play with a Lore value; not a triggered ability and does not use the
  bag.
- **CR 4.3.3.1** — a location enters the Play zone like a character or item.
- **CR 4.4.2** — an activated ability on a location can be used the turn the
  location is played (locations are never drying).
- **CR 4.6.8** — characters challenge opposing locations: locations are never
  ready or exerted and can be challenged at any time in the Main Phase; they
  have no Strength, deal no damage in the Challenge Damage step, and have
  Willpower so they can be dealt damage and banished.
- **CR 4.7.1–4.7.5** — moving a character: own character, own location;
  choosing the character's current location is a legal no-op (the move and its
  cost don't happen); otherwise determine total move cost (location move cost
  plus payment modifiers), pay it in full, then move the character; triggers
  from the process resolve afterward. There is **no** once-per-turn or
  ready/dry restriction on moving (confirmed by the official Quick Start
  Book).
- **CR 5.1.2.3** — a location enters play with undamaged, in play, and faceup;
  it cannot have ready, exerted, under, or facedown states.
- **CR 5.6.1–5.6.6** — location parts (version, move cost, Willpower, Lore);
  if a location leaves play while characters are there, the characters remain
  in play and are no longer at a location.
- **CR 1.8.1.4, 1.9.1–1.9.6** — damage counters and banishment at Willpower
  apply to locations as well as characters; damage leaves with the card.

### Spec-delta correction

The spec delta's "Moving a character" scenario currently says the moved
character "cannot be moved to another this turn unless allowed." That is not a
rule in CR 2.3.0: a character may be moved again during the same turn if the
player can pay the move cost, and may be moved the turn it or the location was
played, whether ready or exerted. The scenario is corrected to test CR 4.7.2
(moving to the same location is a no-op) and repeated legal moves, so
"unless allowed" is represented by actual costs/restrictions rather than a
hard-coded per-character limit.

## Data model

### Schema and validation

- `CardKind::version()` returns `Some(version)` for `Location` as well as
  `Character` (already used by `CardDefinition::full_name()`).
- `crates/lorcana-cards/src/validation.rs::validate_kind()` keeps its range and
  version checks for `Location` and removes the `UnsupportedLocation`
  rejection. The `invalid-location-kind.ron` fixture is replaced by a valid
  location fixture plus a genuinely invalid location (e.g. negative move cost)
  so validation still has a failing case.
- `KindFilter` gains `Location` (alongside `Any`, `Character`, `Action`,
  `Song`, `Item`) in both `state::eval::query` and the trigger matcher.
  Selecting a location in play uses `CardQuery { card_type: Location, .. }`.

### Character-at-location relation

`ZoneLocation` already means *zone placement* (zone + owner) and must not be
overloaded. Add one field to the in-play `Object`:

```rust
/// The in-play location this character is at (CR 4.7, CR 5.6.6).
pub at_location: Option<ObjectInstanceId>,
```

Invariants maintained by `GameState` (not by card definitions):

1. `at_location` is only `Some` on character objects.
2. The referenced object exists, is in play, and is a `CardKind::Location`.
3. When any object leaves play, its own `at_location` is cleared and every
   character object with `at_location == Some(leaving_object)` has its field
   cleared (CR 5.6.6). This happens in the single object-removal path used by
   zone moves, shifts, and banishments, so leaving play by any cause keeps the
   relation consistent.
4. The relation is carried on `ObjectView` so headless consumers can read it.

### Event vocabulary

Add `EventKind::CharacterMovedToLocation` with provenance identifying the
moving character, the destination location, the acting player, and cause
(`Command` for the move turn action, `Ability` for future effect moves). This
is the substrate for "whenever a character moves here" triggers sketched in
[`docs/golden-expression-matrix.md`](../../../docs/golden-expression-matrix.md)
(`CharacterMovedTo { location: Source }`). Existing `Banished`,
`CardLeftPlay`, `DamageDealt`, and `LoreGained` events cover location
banishment, damage, and Set-step lore.

Add `TriggerExpr::CharacterMovedToLocation { location: Option<Box<ReferenceExpr>>, player: Option<PlayerRef> }`
for "whenever a character moves here" / "whenever you move a character here";
unsupported reference or player scopes fail loudly in trigger validation.

## Turn action, play, and state transitions

### Playing a location

`turn/machine/actions.rs::play_card()` accepts `CardKind::Location` on the
normal hand-play path: pay the total cost, place the card faceup in the Play
zone as its own object, set `drying = false`, `ready = true` internally (the
ready flag is ignored for locations, which have no ready/exerted state), and
record `PlayedCard`. Ready/Set/EndOfTurn processing skips readying or drying
locations; location activated abilities are not gated by drying (CR 4.4.2,
CR 5.6.4).

### Move a character (CR 4.7)

`TurnCommand::MoveCharacterToLocation { character, location }` is dispatched
through the turn machine's existing Main Phase / active-player checks and
validated on a cloned candidate before commit (CR 1.7.6, CR 4.1.4):

1. Resolve both IDs to in-play objects. The character must be a character
   controlled by the active player; the location must be a location controlled
   by the active player (CR 4.7.1). Other objects reject with
   `RejectionKind::InvalidObject`.
2. If the character is already at that location, the move does not happen:
   no cost is paid, no event is recorded, and the command succeeds as a legal
   no-op (CR 4.7.2).
3. Quote the move cost from `CardKind::Location.move_cost` as a `CostExpr` for
   the destination location's definition, so applicable payment modifiers
   adjust the total (CR 4.7.3.3). The payment planner commits ink/ink-drop
   payment with `PaymentPurpose::TurnAction` (CR 4.7.3.4); unpayable costs
   reject the whole action. Alternate move costs ("for free", "may move here
   for free") are not in this change's vocabulary and fail loudly when
   declared.
4. Set `at_location = Some(location)` on the character, record
   `EventKind::CharacterMovedToLocation`, then run the existing checkpoint
   (game-state check + bag barrier) so movement triggers resolve before the
   next command (CR 4.7.5, CR 4.1.2).

### Set step lore (CR 3.2.2.2)

`turn/machine/steps.rs` replaces the location extension point: for the active
player's in-play location objects in object-ID order, compute the effective
Lore characteristic and call `GameState::gain_lore` (recording a `LoreGained`
event per location with its source), without adding anything to the bag. The
existing game-state check after the Set step handles reaching 20 lore (CR
1.8.1.1).

### Damage, banishment, and challenging locations

- `resolution/machine/replacements.rs::apply_state_conditions()` already
  banishes any character or location with `damage >= willpower`; no new
  rule-specific branch is needed, and clearing `at_location` on departure
  implements CR 5.6.6.
- `turn/machine/actions.rs::validate_defender()` accepts an opposing in-play
  location alongside an exerted opposing character. Location defenders bypass
  the exerted and drying challenge checks (CR 4.6.8.2) and still respect
  Evasive/Bodyguard/other challenge limiters where applicable.
- The Challenge Damage step deals the challenger's Strength to the location
  (with Resist applied) but places **no** damage on the challenger from the
  location (CR 4.6.8.3). The `ChallengeDamageMark` and `DamageDealt`
  provenance still attribute a resulting location banishment to the
  challenger (CR 1.8.1.4); the "while challenging" state still ends at CR
  4.6.7.

## Queries and conditions

Add a single relation filter to `CardQuery`, evaluated in
`state/eval/query.rs::card_matches_query()` (and mirrored in trigger matching
where printed queries are checked):

```rust
pub enum AtLocationFilter {
    /// Character is at any in-play location.
    Any,
    /// Character is at no location.
    None,
    /// Character is at the ability/effect's source object (a location): "while here".
    Source,
    /// Character is at the location bound to `BindingId`: "chosen location".
    Bound(BindingId),
}
```

- `CardQuery.at_location: Option<AtLocationFilter>` requires an in-play object
  and fails loudly if applied outside play. `Source` and `Bound` fail loudly
  when no source object / matching location binding exists.
- `Predicate::SourceAtLocation(AtLocationFilter)` tests the *evaluating
  source object's* own location relation, encoding character wordings such as
  "while at a location" / "while here".
- `KindFilter::Location` lets static/triggered conditions quantify over
  locations (e.g. "for each other location you have in play").
- `TriggerExpr::CharacterMovedToLocation` with `ReferenceExpr::Source`
  matches "whenever a character moves here" on a location source.

"At this location" on a location's ability is `AtLocationFilter::Source` on a
character query; "chosen location" is `AtLocationFilter::Bound(...)`;
"while here" is the same relation used in a static modifier's condition.

## Explicit non-goals / loud failures

- Location abilities requiring unsupported vocabulary (granted activated
  abilities, "cards under this location", ink-drop counters, once-per-turn
  usage receipts, play/damage costs in effects) remain unencoded and fail
  loudly in the importer/validator until their OpenSpec changes land.
- No card-ID or card-name branching anywhere in the engine; all behavior above
  is keyed on `CardKind::Location`, object state, and typed expressions.
- No alternate move costs or location-specific movement restrictions yet;
  declaring one fails loudly instead of silently skipping the cost.

## Verification

- Spec-delta scenarios as integration tests in
  `crates/lorcana-core/tests/turn_actions/`: moving a character (paying ink,
  no-op on same location, repeated move, leaving play clears relation), and
  location banish (3 damage on 3 Willpower banishes and clears characters'
  location relation).
- Set-step lore gain, challenge against a location (no retaliation damage),
  query/condition filters (`at_location`, `KindFilter::Location`, "while
  here"), and `CardKind::version()` / validation fixtures.
- Full quality gate: `scripts/docker-run.sh ./scripts/check.sh`.
