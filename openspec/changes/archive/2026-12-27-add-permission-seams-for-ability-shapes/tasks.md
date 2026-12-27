# Tasks

## 1. Vocabulary

- [x] 1.1 Add `Permission::{Choose, RemoveDamage, ChallengeDamage}` and `ModifierCharacteristic::CanTakeChallengeDamage`; update exhaustive matches (draft, semantic).
- [x] 1.2 Map CanTakeChallengeDamage to Permission::ChallengeDamage in `apply_modifier_to_objects`; extend `KindContext::supports`.

## 2. Seams

- [x] 2.1 Filter Choose targets in the card selection step (Ward-mirror for items).
- [x] 2.2 Skip permission-blocked objects in `propose_challenge_damage` and `remove_damage` before borrows/mutation.

## 3. Validation

- [x] 3.1 Character-only shaping in `check_static_modifier` (Choose: not character-only; RemoveDamage/ChallengeDamage: character-only) with a semantic test.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
