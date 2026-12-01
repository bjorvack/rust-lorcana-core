# Tasks

## 1. Snapshots

- [ ] 1.1 Add `scripts/fetch-set-snapshot.sh` writing `research/sets/set-N/` with a `SOURCE.ron` (URL, date, SHA-256), and pin the Set 1 snapshot.
- [ ] 1.2 Add snapshot loading with hash verification to `lorcana-cli`, and verify a modified snapshot is rejected before any write.

## 2. Import

- [ ] 2.1 Map snapshot cards to typed definitions and printings using `lorcana-core` types and the shared formatter, and verify unknown keywords or kinds fail with the card named.
- [ ] 2.2 Add `import-set --set N [--write]` with dry-run default, file creation for new IDs, Pending matrix entries, and field-level drift reports, and verify re-import leaves authored files and matrix entries unchanged.
- [ ] 2.2a Write `Unencoded` placeholders for every non-keyword source ability and action effect, and verify a fixture card imports with named placeholders and a Pending matrix entry.
- [ ] 2.2b Add the per-card source-versus-encoded ability comparison with `missing-ability` and `unknown-ability` findings and `--check`, and verify it flags Mickey Mouse – Wayward Sorcerer before the fix from `fix-card-data-text-fidelity` and passes after.
- [ ] 2.2c Run `import-set --check` in CI against the pinned snapshot of every completed set, and verify a removed ability fails CI.
- [ ] 2.3 Add the Set 1 parity test (204 definitions, 216 printings, keyword values, statistics) against the committed catalog.

## 3. Drafts

- [ ] 3.1 Add output-only `lorcana-cli draft <id>` with an initial tested set of wording patterns built from typed constructors, and verify no file under `cards/` changes.

## 4. Retire Python and document

- [ ] 4.1 Delete `scripts/generate-set-one-catalog.py`, `scripts/set_one_templates.py` and `scripts/apply-set-one-drafts.py` once parity passes, and verify nothing references them.
- [ ] 4.2 Document the new-set workflow (fetch, import, encode, verify) and research-source handling in `docs/set-01-scope.md` or a new set-workflow doc and `docs/references.md`.
- [ ] 4.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
