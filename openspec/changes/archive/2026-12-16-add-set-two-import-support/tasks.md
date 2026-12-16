# Tasks

## 1. Resist keyword type and validation

- [x] 1.1 Add `Keyword::Resist(i32)` with `KeywordKind::Resist`, valued-instance stacking (`is_valued`), and family/dedup integration; verify `keyword_kinds_identify_the_family_and_valued_keywords_stack`-style unit tests pass with Resist included
- [x] 1.2 Generate Resist reminder text from the typed instance ("Resist +N (Damage dealt to this character is reduced by N.)") and verify the reminder-text test covers it
- [x] 1.3 Extend semantic validation: Resist is character-only, its value must be positive, and `GrantKeyword` of Resist must target characters only; verify with rejection tests for a non-character intrinsic instance, a non-positive value, and a grant to an item
- [x] 1.4 Record `KeywordKind::Resist` in banishment-provenance keyword families and verify an event's `subject_keywords` include Resist where applicable
- [x] 1.5 Document Resist in the keyword sections of `docs/expression-semantics.md` (and `docs/card-schema.md` if it enumerates keywords), citing CR 8.8.1–8.8.3

## 2. Resist damage reduction

- [x] 2.1 Implement the shared reduction helper that sums a character's effective Resist (intrinsic + active grants, duration-aware) and apply it on the challenge-damage calculation (CR 4.6.6.1/1.9.4.2) and the `DealDamage` effect path, floored at zero; verify with behavior tests: challenge damage reduced, effect-dealt damage reduced, reduction to zero means no damage, two applications each reduced separately
- [x] 2.2 Ensure `PutDamage` and `MoveDamage` operations do NOT apply the reduction (CR 8.8.3); verify with behavior tests that put and moved damage place full damage on a Resist +1 character
- [x] 2.3 Test Resist interactions with the keyword machinery: intrinsic + granted instances stack (reduction 3 on +2/+1), a granted Resist expires with its duration ("this turn", "until the start of your next turn"), and Resist survives a Shift onto the character while a Shift away removes it
- [x] 2.4 Run `./scripts/check.sh` and resolve any failures before leaving this group

## 3. Import: Resist, Shift requirements, classifications

- [x] 3.1 Add `Knight` and `Seven Dwarfs` to `KNOWN_CLASSIFICATIONS` (sorted, `binary_search` intact); verify the known-classification tests still pass and unknown classifications still fail
- [x] 3.2 Map `"Resist"` to `Keyword::Resist(value)` in `map_keywords`, reusing the positive-value extraction; verify an import unit test maps Resist +1/+2 with the value carried
- [x] 3.3 Replace the Shift same-name reminder check with target-requirement derivation from the Lorcast display text (same-name / classification / unrestricted), failing loudly on unrecognizable text; verify unit fixtures for all three shapes plus the failure path, including a same-name Shift whose structured reminder is empty (every Set 2 instance)
- [x] 3.4 Verify the existing import-refusal tests (unknown keyword, unknown classification, unknown kind, disagreeing keyword sources) still pass unchanged
- [x] 3.5 Run `./scripts/check.sh` and resolve any failures before leaving this group

## 4. Set 2 keyword coverage wiring

- [x] 4.1 Add the behavior tests the `set-two-keywords` coverage requirement names to the card-crate behavior suite, referenced by named tests so a later coverage matrix can cite them
- [x] 4.2 Run the full quality gate `./scripts/check.sh` and confirm the completeness report still passes with no Set 1 regressions

## Workflow follow-up

- The Set 2 import itself (`import-set --set 2`, manifest, coverage matrix, encoding campaign) is a separate later change.
- Archive this change after the project's review requirements are satisfied.
