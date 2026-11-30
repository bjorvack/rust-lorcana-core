# Tasks

## 1. Coverage infrastructure

- [x] 1.1 Create the Set 1 card-coverage matrix with columns for gameplay ID, behavior family, official reference, interpretation notes, and test locations, and verify all 204 base gameplay cards are represented.
- [x] 1.2 Add a mechanical completeness check for the matrix and configured card IDs, and verify missing cards or tests are reported as gaps.
- [x] 1.3 Add small representative fixtures for vanilla playability, validation failures, and replay scenarios, and verify they load or fail as intended.

## 2. Vanilla and simple effects

- [x] 2.1 Encode vanilla characters, actions, songs, and items, and verify validation and representative playability tests pass.
- [x] 2.2 Encode simple stat modifier cards and verify effective characteristics, duration expiry, and printed-value preservation.
- [x] 2.3 Encode basic damage, healing, draw, discard, banish, ready, and exert cards, and verify each behavior family has representative event-trace tests.

## 3. Abilities and card interactions

- [x] 3.1 Encode triggered and activated ability cards, and verify trigger guards, resolution conditions, usage limits, bag order, and payment context.
- [x] 3.2 Encode static and conditional ability cards, and verify continuous values, conditions, and modifier application modes.
- [x] 3.3 Encode deck inspection, reveal, ordering, and zone-movement cards, and verify visibility, ordering choices, and zone-transition provenance.
- [x] 3.4 Encode free play, floating triggers, dynamic amounts, and replacement cards, and verify partial replacement, payment history, actual outcomes, and duration behavior.
- [x] 3.5 Encode all remaining non-vanilla cards in behavior-family batches, and verify each completed batch has tests before the next batch starts.

## 4. Keywords and golden scenarios

- [x] 4.1 Link every Set 1 card using a keyword to its relevant keyword interaction tests, and verify all nine keywords have card-level or representative interaction coverage.
- [x] 4.2 Add regression scenarios for the documented Set 1 golden cards, including Rapunzel, Ursula, Ariel, Hades, Stitch, Cheshire Cat, Steal from the Rich, Be Prepared, Moana, and A Whole New World.
- [x] 4.3 Add representative scenarios for Dr. Facilier with Friends on the Other Side, Stitch with Lantern, Cheshire Cat and Marshmallow timing, Shift state preservation, and Belle's additional ink action.

## 5. Printings and official review

- [x] 5.1 Configure the twelve Enchanted alternate-art printings as additional printing entries in their gameplay definition's card file, and verify they add no separate gameplay behavior.
- [x] 5.2 Review all definitions against current official English card text, record divergent Set 1 versus reprint interpretations, and verify unresolved interpretations block completion.
- [x] 5.3 Verify the inventory contains 204 base gameplay definitions, 12 linked Enchanted printings, and the documented kind counts, matching the set manifest's expected inventory.

## 6. Hardening and completion gate

- [x] 6.1 Add deterministic replay, rollback, visibility, and invariant integration tests for representative full scenarios.
- [x] 6.2 Review the supported-rules and coverage matrices for unexplained gaps or untested non-vanilla abilities, and resolve every finding.
- [x] 6.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## 7. Encoding tooling

- [x] 7.1 Add draft-snippet generation for templatable abilities and effects to the triage worklist, and verify every draft block parses through the real effect and ability types in a regression test.
- [x] 7.2 Add `lorcana-cli` subcommands `show`, `triage`, `gaps`, and `primitives`, and verify `primitives` output is generated from typed sample values rather than hand-written RON.
- [x] 7.3 Record the tooling workflow in `docs/set-01-scope.md` and verify the full quality gate passes.

## Workflow follow-up

- Archive the change after Set 1 completion criteria are reviewed and satisfied.
- Plan later-set work only as additive vocabulary and runtime capabilities.
- Parameterize the generator per set (set number, source URLs, expected counts, name overrides) and implement the merge-aware writer: create missing card files, append missing printings to existing files, never rewrite existing definitions.
- Extend the template module additively for later sets, relying on wording-keyed patterns and the unmatched-skeleton coverage report; gate new keywords and card kinds on engine support.
