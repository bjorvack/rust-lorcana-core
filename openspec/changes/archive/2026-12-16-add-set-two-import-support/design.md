# Design

## Context

The Set 2 snapshot is pinned and its composition is known (216 entries: 171 characters, 27 actions, 13 songs, 18 items). Three concrete refusals block `import-set --set 2`:

- **Resist**: 8 structured keyword instances across ~9 cards (Kronk, The Prince, Tiana, Cinderella, Hercules, Cogsworth, Noi carry it intrinsically; Magic Broom, Charge!, Mouse Armor, Four Dozen Eggs grant it to other characters). Official display reminder: "Resist +N (Damage dealt to this character is reduced by N.)" `Keyword` has no variant (`crates/lorcana-core/src/expression/keyword.rs:23-46`).
- **Shift**: `map_keywords` requires LorcanaJSON `reminder_text` to contain "named" and always maps `SameName` (`crates/lorcana-cli/src/import_set.rs:742-753`). All 31 Set 2 structured Shift instances have an empty reminder; all 27 display-text Shifts are same-name, e.g. "You may pay 2 {I} to play this on top of one of your characters named Mulan."
- **Classifications**: `KNOWN_CLASSIFICATIONS` (`crates/lorcana-core/src/schema.rs:440-464`) lacks Knight and Seven Dwarfs.

What already exists and is reused unchanged: Shift's `ShiftTargetRequirement::{SameName, Classification, Any}` with target evaluation and planner tests (`crates/lorcana-core/src/state/planner/shift.rs:36-108`), keyword grants (`EffectExpr::GrantKeyword`, the `keyword_grants` modifier registry, character-only validation), valued-keyword stacking (CR 8.1.2, `Keyword::is_valued`), reminder-text generation from typed keywords, and banishment provenance that records effective `KeywordKind` families.

## Goals / Non-Goals

**Goals:**

- Resist behaves per current CR 2.3.0 and official card text, including on granted instances and durations.
- `map_keywords` accepts the full Set 2 keyword inventory and derives Shift requirements from evidence that exists in the snapshot.
- Fail-loudly behavior is preserved everywhere (unknown keywords, unknown classifications, unrecognizable Shift text).
- No change to import write behavior, card files, or snapshots.

**Non-Goals:**

- Running the Set 2 import or writing any card data (later change).
- New effect vocabulary: grants, durations, and damage effects Set 2 needs are the ones Set 1 already implemented.
- "Damage that ignores Resist" and damage-event replacement machinery (`docs/future-compatibility.md:116`) — the reduction hook must simply not preclude them.
- Locations (Set 3).

## Decisions

### 1. Resist is a valued keyword instance; the reduction is a damage modifier on dealt damage

`Keyword::Resist(i32)` mirrors `Challenger(i32)`: valued, so instances stack by the existing CR 8.1.2 rule; `KeywordKind::Resist` joins the family enum so banishment provenance and dedup logic see it.

Verified against CR 2.3.0 (official comprehensive rules, Oct 2026): 8.8.1 defines Resist +N as "Damage that would be dealt to this character or location is reduced by N", a static ability and damage reduction that "stacks with other Resist effects"; 8.8.2 makes a reduction to 0 mean no damage; 8.8.3 excludes damage **put or moved** onto the character. Per 1.9.2.1, dealt damage comes only from a challenge or an effect that deals damage, and per 1.9.4.2 the reduction applies to the base damage before counters are placed (in challenges, at the 4.6.6.1 calculation).

So the reduction is computed once per damage **deal** — challenge damage (4.6.6.1) and the `DealDamage` effect path (`crates/lorcana-core/src/resolution/machine/effects.rs:382` `apply_damage`) — by one shared helper that reads the pre-application amount exactly once and floors at zero. `PutDamage` and `MoveDamage` operations must not call it. The engine's deal/put/move operations are already distinct (rules-map CR 1.9), so the split is natural.

State-based consequences stay untouched: banishment-at-check (CR 1.8.1.4) and `ChallengeDamageMark` provenance key off the *applied* damage, so reduced damage banishes exactly when its reduced total crosses willpower.

Note for later sets: CR defines Resist for "character or location" (8.8.1). The Set 2 scope is characters only; the keyword type carries no kind restriction beyond the character-only validation, so locations adopt it without schema change when Set 3 lands.

### 2. Import derives the Shift requirement from Lorcast display text

Parse the parenthesized reminder after "Shift N" in the Lorcast card `text`: "…one of your characters named X" → `SameName`; "…one of your <classification> characters" → `Classification(classification)`; "…one of your characters" with no restriction → `Any`. Anything else fails the import naming the card.

The per-card source cross-check (Lorcast keyword list vs LorcanaJSON structured instances must agree) is unchanged; what changes is that the LorcanaJSON reminder is no longer required to classify the requirement. Classification/Any parsing has no live Set 2 instance (all 27 are same-name), so it is exercised by unit fixtures on synthetic reminder text — the same keep-the-template-tested-when-no-card-matches discipline the Set 1 content pipeline used.

### 3. Classifications extend additively

Add `"Knight"` and `"Seven Dwarfs"` to `KNOWN_CLASSIFICATIONS`, keeping the list sorted for `binary_search`. The list's own comment declares this extension mode.

### 4. Spec organization mirrors `set-one-keywords`

The new `set-two-keywords` capability owns Set 2's keyword deltas (Resist behavior, Shift requirement variants, coverage), exactly as `set-one-keywords` owns Set 1's. The generic keyword machinery in `expression-language` needs no requirement change.

## Risks / Trade-offs

- [Reduction applied on put/moved damage by mistake] → 8.8.3 excludes put and moved damage; regression tests pin that `PutDamage` and `MoveDamage` place full damage on a Resist character while `DealDamage` and challenge damage are reduced.
- [Reduction applied twice on multi-hit sequences] → The helper reads the pre-application amount once per application; a regression test deals two separate damage events before a check and asserts each is reduced independently.
- [Grant durations Set 2 prints may not all exist] → Charge! grants "this turn", Magic Broom and Mouse Armor "until the start of your next turn". Both duration shapes exist in the Set 1 vocabulary; an unsupported duration must fail loudly at validation, never approximate.
- [Resist on a stack member] → Keywords are read from the object's top card and its grants; Shift does not change this. Tests cover Resist surviving a Shift onto the character and disappearing when a Shift removes the card that carried it.
- [Import strictness regressions] → Existing tests for unknown keyword / classification / kind failures stay green; the Shift parser's failure path is pinned by a test.

## Migration Plan

Engine, validation, and importer land together in one workspace change; no data migration (no card files change). `./scripts/check.sh` must pass. The import stays unrun until the Set 2 content change; nothing in the corpus changes if this change is reverted.

## Open Questions

None. The CR 2.3.0 wording was verified during planning (8.8.1–8.8.3 with 1.9.2.1, 1.9.4.2, and 4.6.6.1) and is reflected in the specs and Decision 1.
