# Tasks

## 1. Schema and loader

- [ ] 1.1 Split `CardFile` into definition and per-set printings types, and verify serde round trips and unknown-field rejection.
- [ ] 1.2 Load printings files, join them in the registry, and verify dangling-definition and missing-printing diagnostics plus unchanged per-set derived views.
- [ ] 1.3 Update CLI `show` and `gaps` to join definitions with printings, and verify output for a card with an Enchanted printing.

## 2. Migration

- [ ] 2.1 Extend the migrator to write printings files, and verify a registry equality gate over definitions and printings.
- [ ] 2.2 Migrate Set 1 and verify 204 definitions, 216 printings and 12 Enchanted printings against `cards/sets/set-1.ron`.
- [ ] 2.3 Update `scripts/generate-set-one-catalog.py` or retire its card-writing path, and verify it no longer emits embedded printings.

## 3. Documentation and gate

- [ ] 3.1 Update `docs/card-schema.md` and `docs/set-01-scope.md` for the new layout.
- [ ] 3.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
