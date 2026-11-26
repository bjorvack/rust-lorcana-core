# Tasks

## 1. Schema foundation

- [x] 1.1 Define the versioned card-definition types for identity, names, inks, kinds, classifications, keywords, abilities, effects, costs, triggers, and durations, and verify a minimal valid character, action, song, and item parse.
- [x] 1.2 Implement name matching inputs (`name`, `also_named`, full name, printed-name mode) and verify dual-name and version-sensitive matching with unit tests.
- [x] 1.3 Implement ink-set handling with uniqueness and set comparison, and verify duplicate-ink and multi-ink validation behavior.
- [x] 1.4 Define the set manifest type carrying number, name, release information, and optional expected inventory, and verify manifests load deterministically.
- [x] 1.5 Implement the full-name slug and definition-ID rules, and verify dual names, apostrophes, symbols, and versions produce stable IDs.

## 2. Structural and semantic validation

- [x] 2.1 Implement structural checks for malformed RON, unknown fields, required fields, duplicate IDs, collector-number combinations, inks, classifications, kind/statistic combinations, and numeric bounds; verify each rejection has a stable code and location.
- [x] 2.2 Implement semantic checks for binding references, kind-specific operations, keyword parameters, costs, triggers, durations, and unsupported variants; verify each semantic failure is reported without treating the variant as a no-op.
- [x] 2.3 Add regression fixtures for every documented validation category in `docs/testing.md`, and verify invalid fixtures fail while representative valid fixtures load.

## 3. Registry and diagnostics

- [x] 3.1 Implement deterministic registry construction and stable lookup by gameplay ID, and verify repeated loading produces the same order and lookups.
- [x] 3.2 Implement collected diagnostics with file paths and stable error codes, and verify a multi-file corpus reports every independent failure.
- [x] 3.3 Model gameplay definitions separately from printing metadata and verify an alternate-art printing reuses mechanics while collector and language metadata remain distinct.
- [x] 3.4 Implement per-set registry views derived from printings, reject unknown set references with a stable diagnostic, and verify repeated loading produces the same per-set order.

## 4. Schema evolution

- [x] 4.1 Add schema-version checking and migration hooks for card files and set manifests, and verify additive optional fields load while semantic changes require an explicit migration.
- [x] 4.2 Verify unknown future variants fail with an unsupported-variant or unsupported-version diagnostic.
- [x] 4.3 Document the authoring and validation workflow in the design record and verify `docs/card-schema.md` matches the implemented loader behavior.

## 5. Quality gate

- [x] 5.1 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after the catalog capability is reviewed and implemented.
- Use the resulting registry as the prerequisite for runtime, turn-action, keyword, and card-content changes.
