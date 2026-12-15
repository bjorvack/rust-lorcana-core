# Tasks

## 1. Slug rule

- [x] 1.1 Change `real_names.rs:163` to expect `te-ka-the-burning-one` and add unit cases for `æ`, `ß`, `ø` and an unmapped letter, and verify they fail before the change.
- [x] 1.2 Add the Latin transliteration table to `slug_from_full_name` with a loud failure for unmapped letters, and verify the new cases and the existing slug examples pass.
- [x] 1.3 Make `slug()` in `scripts/generate-set-one-catalog.py` match the new rule.

## 2. Rename

- [x] 2.1 Rename `cards/te-k-heartless.ron` and `cards/te-k-the-burning-one.ron` to `te-ka-*` with `git mv`, update the `id` fields, the coverage matrix, the drafts and triage files and any test references, and verify the loader reports no filename or ID mismatch.
- [x] 2.2 Verify with a search that no `te-k-` reference remains outside archived OpenSpec changes.

## 3. Documentation and gate

- [x] 3.1 Document the transliteration rule and loud failure in `docs/card-schema.md`.
- [x] 3.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
