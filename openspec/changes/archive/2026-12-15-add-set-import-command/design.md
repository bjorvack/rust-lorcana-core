# Design

## Context

The generator reads the Lorcast set API (stats, printings, display text) and LorcanaJSON set data (keyword instances, abilities, clarifications), then derives card files, the manifest, the coverage matrix, the triage list and wording-keyed drafts. It only creates card files that do not exist, but it rewrites the matrix, triage list and drafts every run. `set_one_templates.py` carries its own RON emitter that mirrors the serde shapes by hand.

## Goals / Non-Goals

**Goals:**
- Same snapshot in, same bytes out.
- Output is built from `lorcana-core` types and the shared formatter, so it is valid by construction.
- Re-running an import never loses hand-authored data.

**Non-Goals:**
- Writing abilities, effects or play options into card files automatically.
- Treating research sources as authoritative; official-text review is still required.
- Network access from Rust.

## Decisions

1. **Pinned snapshot, separate fetch.** A small `scripts/fetch-set-snapshot.sh` (curl only) writes `research/sets/set-N/{cards,abilities}.json` plus a `SOURCE.ron` with URL, date and SHA-256. The import refuses a snapshot whose hash does not match. Alternative: an HTTP client in the CLI; rejected to keep dependencies minimal and imports offline.
2. **Typed-only import.** Each snapshot card is mapped to a `CardDefinition` with empty abilities and effects, and to printings entries. Keyword values come from structured keyword data, never from text. An unknown keyword or kind fails the import naming the card (fail loudly).
2a. **Placeholders, not empty fields.** New cards get one `Unencoded` placeholder per source ability (name, kind and text from the structured source data) and per action effect. This uses the placeholder type from `simplify-card-expression-schema`, so validation and game setup handle import output the same way as hand-written placeholders.
2b. **Missing-ability check on every run.** For each existing card the import matches source ability names (case-insensitive, ignoring punctuation) against encoded and placeholder names. A source ability with no match is reported as `missing-ability`; an encoded ability with no source match is reported as `unknown-ability` for review. `import-set --check` exits non-zero on any `missing-ability`, and CI runs it against the pinned snapshot of every completed set.
3. **Non-destructive writes.** Existing card files are compared field by field and differences are printed. The matrix gets entries appended only for new IDs, with status `Pending`. No committed triage or drafts file is written.
4. **Drafts are output-only.** `lorcana-cli draft <id>` prints suggested clauses built from typed constructors for a small, tested set of wording patterns (start with keyword-like and stat patterns). Porting all 1.9k lines of regex templates is not a goal; patterns are added when a new set needs them, each with a test. No command writes drafts into card files.
5. **Parity before removal.** A test imports the pinned Set 1 snapshot into a temporary directory and compares the typed fields of all 204 definitions and 216 printings with the committed catalog. The Python scripts are deleted when it passes.

## Risks / Trade-offs

- Dropping most wording templates slows encoding of later sets. Accepted: the Anna defect shows unreviewed templates cost correctness, and patterns can be re-added one at a time with tests.
- Research sources change format. The pinned snapshot plus hard failure on unknown fields makes that visible at import time.
- Snapshots of third-party data in the repo: keep only the fields the import uses, and record the source and licence notes in `docs/references.md`.
