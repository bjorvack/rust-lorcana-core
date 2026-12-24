# Design

## Context

See `proposal.md` for motivation. The current state that shapes the approach:

- Pinned research snapshots for sets 1–14 are already committed under
  `research/sets/set-N/` (`cards.json`, `abilities.json`, `SOURCE.ron` with
  per-file SHA-256). `scripts/fetch-set-snapshot.sh` already fetches any set
  and writes the pinned hash record.
- `lorcana-cli import-set` verifies hashes, then maps each snapshot printing
  group into a typed `CardDefinition` plus `PrintingEntry` rows. It already
  aggregates errors across cards (`map_snapshot`) and across duplicate
  LorcanaJSON entries (`index_lorcana`), but `map_card` uses `?`, so only the
  first unsupported field of each card is reported, and `run` returns `Err`
  before rendering any report. A dry run of sets 3–14 therefore surfaces one
  blocker per invocation instead of the complete vocabulary inventory.
- `KNOWN_CLASSIFICATIONS` in `crates/lorcana-core/src/schema.rs` already
  includes the 20 classifications that appear in sets 3–14 beyond sets 1–2,
  and `map_keywords` already maps every keyword the typed `Keyword` enum
  supports (`SingTogether`, `Vanish`, `Alert`, `Adventurous` included).
- The rules baseline is [Comprehensive Rules 2.3.0](https://files.disneylorcana.com/CRUpdate_EN_Oct-2026.pdf):
  keyword families in CR 8 (notably Boost in CR 8.4, Shift variants in
  CR 8.10.9), classifications as card characteristics in CR 2, and printed
  collector numbers as printing identity, not gameplay behavior. Research
  sources are not authorities: current official English card text wins
  (`docs/set-workflow.md`).

The initial aggregated dry run over the pinned sets 3–14 snapshots measured
99 Location definitions, 32 Shift-variant findings, 31 Boost keyword
findings, and 3 duplicate research entries with genuinely different wording
(165 findings total; Set 8 was already clean). After `add-location-cards`
landed and the importer learned the `Location` mapping, the same dry run
measures 67 findings (32 Shift-variant, 32 Boost — one of them on a location
that previously aborted at its card kind — and the same 3 research-data
duplicates; sets 3, 5, 9, and 12 are now clean). Data-shape fixes absorbed 10
collector numbers with alphabetic suffixes (`4a`–`4e`, `1f`), 169 dual-ink
printings, and 1 research-source name misspelling (`Russel` → `Russell`).
See `docs/set-import-findings.md` for the full per-set inventory.

## Goals / Non-Goals

**Goals:**

- Make `import-set --set N` dry run produce **one complete report** naming
  every card and every unsupported vocabulary item (card kind, keyword,
  classification, Shift wording, ink, rarity, ability type, research-source
  disagreement, collector number, missing LorcanaJSON entry), writing nothing.
- Attribute each blocker to the named follow-up change so the planned
  mechanic work can be scoped from the report.
- Keep `--write` atomic and loud: any blocker refuses all writes and names
  the affected cards (spec scenario "Unsupported kind blocks write").
- Handle general data shapes that are not mechanic gaps: alphabetic collector
  number suffixes and known research-source name misspellings.

**Non-Goals:**

- Implementing Locations, Boost/card stacks, Shift variants, dual ink, dual
  names, or runtime hooks for later keywords. Those belong to their own
  OpenSpec changes and remain named blockers.
- Changing the typed `CardDefinition` or `PrintingEntry` schemas, or writing
  any set 3–14 catalog files before their mechanics are supported.
- Runtime text parsing: all matching here is offline CLI import tooling.

## Decisions

### D1. Typed, aggregated vocabulary findings

`import_set.rs` collects `VocabularyFinding { card, category, detail, blocker }`
per card instead of returning on the first error. `map_card` accumulates
findings for every field and returns `Option<ImportedCard>`; a card with any
finding is excluded from mapped output so no partial definition is ever
written. `run` renders one `RunReport` containing all findings (sorted by
card, then category, then detail for determinism) alongside the usual new
definition, drift, and ability findings. When findings exist, `run` returns
`Err(rendered_report)`: `--write` writes nothing, and dry run / check list
every finding with its card named. Without findings, existing exit codes are
unchanged.

*Alternatives considered:* (a) printing warnings while continuing to write —
rejected because the spec requires `--write` to fail on unsupported kinds;
(b) a separate `--report-all` mode — rejected because the dry-run spec
scenario already asks for the complete list.

### D2. Blocker attribution in offline tooling

Each finding carries the name of the OpenSpec change that unblocks it:
`add-boost-and-card-stacks` for Boost, `add-shift-variants` for Shift variants
and non-plain Shift wordings, `add-later-set-keywords` for other unknown
keywords, and `research data` for source disagreements, missing structured
entries, or unsupported card kinds. Location kinds stopped being blockers when
`add-location-cards` landed and the importer grew the `Location` mapping
branch. Classification is done only in `lorcana-cli`, never in the engine; the
engine continues to fail loudly on unsupported data.

### D3. Alphabetic collector number suffixes

Official printings use suffixed collector numbers within a set (set 3
`4a`–`4e`, set 8 `1f`). The importer parses a leading decimal number plus an
optional lowercase alphabetic suffix, canonicalizes to `{number:03}{suffix}`,
and orders by `(number, suffix)`. `PrintingEntry::collector_number` remains a
string, so no schema or registry change is required; `crosscheck` already
compares zero-stripped strings.

*Alternatives considered:* rejecting suffixed numbers as research defects —
rejected because they are official printing identities, and rejecting them
would hide all other vocabulary findings for the affected cards in sets 3
and 8.

### D4. Additive official-name reconciliation

`official_name_override` already corrects printed capitalization from
Lorcast. Some later printings have a misspelled Lorcast name that changes the
derived definition ID (for example `Russel` vs LorcanaJSON's official
`Russell`), so an override that changes only the displayed name cannot align
the structured source. Extend the override table to return the official full
name (and optional version) when a known research-source typo changes the
slug, then derive the ID from the official name. This preserves append-only
stability: future imports of the same snapshot produce the same ID.

### D5. Classifications and already-typed keywords

`KNOWN_CLASSIFICATIONS` grows additively and stays sorted (the binary-search
invariant in `schema.rs` is tested). Keywords already in `Keyword` are mapped
by `map_keywords`; every other keyword is reported as a named blocker rather
than silently dropped. `--write` for all sets is deliberately gated on a clean
dry run, which requires the follow-up mechanic changes.

## Risks / Trade-offs

- **[Risk] Aggregated report is much larger than the old first-error message**
  → Mitigation: findings are grouped under a count heading, sorted
  deterministically, and each line names the card, category, and blocker.
- **[Risk] Changing a derived definition ID via D4 could collide with an
  already-committed file** → Mitigation: the override applies only to a known
  typo in unpinned later-set snapshots; `write_card_file` still refuses to
  overwrite an existing file, and `--write` is gated on a clean dry run.
- **[Risk] Suffixed collector numbers change printings-file ordering**
  → Mitigation: ordering is `(numeric prefix, suffix)`, a total order; sets 1–2
  data has no suffixes, so committed files are unchanged.
- **[Risk] Task 2.4 (`--write` all sets) cannot complete while Locations,
  Boost, and Shift variants are unsupported** → Mitigation: the spec requires
  `--write` to refuse unsupported kinds, so this change delivers the complete
  dry-run report and blocker inventory and pauses task 2.4 until those
  changes land.

## Migration Plan

No catalog migration: snapshots are already pinned, no committed card files
or coverage matrices are rewritten by this change, and no schema version
changes. Run `import-set --set N` for sets 3–14 to produce the blocker report,
then update the follow-up change task lists with the measured counts.
