---
name: Import New Set
description: >
  Onboard a new Lorcana set: pin the research snapshot, dry-run the importer
  to name every vocabulary blocker, write only when clean, regenerate the
  vocabulary fixtures, author the missing set manifest, and repair printed
  activation costs byte-exactly. Use whenever the user says "import set N",
  "onboard set 15", "fetch the snapshot", "why is this set not loadable",
  or asks to add a new set to the catalog.
---

# Import a new set: snapshot, dry run, write, manifest, repair

Goal: turn a pinned research snapshot into a written, loadable catalog for
set N — card definitions with honest `Unencoded` placeholders, printings,
and a `Pending` coverage matrix — without ever silently dropping research
data or hand-inventing vocabulary.

Design invariants that bound every decision (docs/set-workflow.md):

- Importing research data does not authorize encoding ahead of the current
  set. Finish Set 3 before Set 4 encoding, and close each set before starting
  card encoding for the next; later-set imports remain honest `Pending` data.
- Research sources (Lorcast, LorcanaJSON) are evidence, never authority.
  Current official English card text and the Comprehensive Rules win.
- The CLI never touches the network; only the fetch script downloads.
  Imports run offline against the committed, hash-pinned snapshot.
- `--write` refuses any set with a vocabulary blocker. A partial catalog
  is worse than no catalog: unknowns stay blockers naming the card and the
  OpenSpec change that unblocks them.
- Import never rewrites committed data: existing card files and matrix
  entries are reported field-by-field, never modified, so hand encodings,
  interpretations, and test references survive every re-import.

## Inputs

- Set number N (e.g. `15`).
- `research/sets/set-N/` (created by step 1: `cards.json`,
  `abilities.json`, `SOURCE.ron` with URLs, retrieval date, SHA-256).
- docs/set-workflow.md (Phases 1–2) and docs/set-import-findings.md (the
  current per-set blocker table for sets 3–14) — read before starting.
- `scripts/fetch-set-snapshot.sh`, `crates/lorcana-cli/src/import_set.rs`,
  `crates/lorcana-cli/src/repair_costs.rs`, `crates/lorcana-cli/src/vocab.rs`.

## Procedure

1. **Pin the snapshot, and commit it.**
   ```sh
   scripts/fetch-set-snapshot.sh N
   ```
   This curl-downloads both research sources into `research/sets/set-N/`
   and writes `SOURCE.ron` (source URL, retrieval date, SHA-256 per file).
   Commit the directory: the import verifies every recorded hash before
   doing anything and refuses a snapshot whose bytes no longer match,
   naming the offending file. An uncommitted or hash-drifted snapshot
   makes every later import irreproducible.

2. **Dry run: name every blocker, write nothing.**
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- import-set --set N
   ```
   The dry run aggregates *all* vocabulary blockers across all cards and
   fields into one deterministic report (card + owning change), plus
   field-level drift against committed data, `missing-ability` /
   `unknown-ability` findings, and missing-manifest findings. Unknown
   keywords, classifications, Shift wordings, or card kinds fail here —
   resolve them by landing the owning vocabulary change (see
   `add-engine-primitive`), never by weakening the importer to skip them.
   Genuine duplicate-entry disagreements (two research wordings for one
   card) need a human printing decision; record it, don't pick silently.

3. **Write only when the dry run is clean.**
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- import-set --set N --write
   ```
   `--write` refuses all writes while any blocker remains. It writes, for
   new IDs only: one definition file per card (one `Unencoded` placeholder
   per non-keyword source ability/action effect, glyphs rendered in braced
   notation `{S}`/`{L}`/`{I}`/`{E}`), `cards/sets/set-N-printings.ron`,
   and `Pending` entries appended to `cards/sets/set-N-coverage.ron`.

4. **Regenerate the trainable-vocabulary fixtures immediately.**
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- vocab --write
   ```
   A newly written set changes the catalog vocabulary; the gate's
   `vocab --check` (in `scripts/check.sh`) fails on drift until the
   fixtures are regenerated. This is a required follow-up step of the
   import, not an optional cleanup discovered at gate time.

5. **Review the generated set manifest.** When no manifest exists,
   `--write` creates `cards/sets/set-N.ron` from the pinned snapshot
   metadata (number, official name, release date), leaving `code` unset.
   The printings join pairs a printings file with the manifest of the same
   stem, so the set cannot load without it. Review the generated values;
   set `code` only when a short code is verified from an official source —
   vendor APIs disagree on codes, so the importer must not guess one (the
   `SET<N>` matrix fallback stays). An existing manifest is never
   rewritten; any drift is reported for review.

6. **Repair printed activation costs.** Imported placeholder texts are
   derived from the full printed line minus its ability name, so printed
   activation costs (`⟳ — …`) survive. For placeholders written by older
   imports (bare `effect` field, cost dropped), use:
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- repair-costs --set N --check
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- repair-costs --set N
   ```
   `repair-costs` recovers the cost byte-exactly: the stored text must
   equal the printed line's post-cost tail under the importer's
   normalization; a printed line with no activation cost rekindles the
   research-kind mislabel to `Static` (precedent:
   `pongo-determined-father`); any mismatch refuses, naming the card.
   `--check` writes nothing and exits non-zero while recoveries remain —
   it is idempotent after a successful run. Omit `--set` to repair all
   sets.

7. **Verify the written catalog loads and check for drift.**
   ```sh
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- crosscheck --set N
   scripts/docker-run.sh cargo run -q -p lorcana-cli -- import-set --set N --check
   scripts/docker-run.sh ./scripts/check.sh
   ```
   `crosscheck [--strict]` classifies drift (`identity`, `inks`, `cost`,
   `inkwell`, `type-line`, `classifications`, `rarity`,
   `collector-number`, `reminder-text`); run it after every encoding round
   on the imported set. `--check` exits non-zero on any `missing-ability`
   (CI replays it against every imported set's snapshot, so a lost ability
   is a build failure). Error-level `crosscheck` findings block set closure;
   reminder-text findings stay warnings unless `--strict` is requested.

## Gotchas

- A clean dry run with findings is not clean: `--write` refuses on
  *blockers*, but `missing-ability` findings mean research abilities the
  import could not place — read them before writing, not after.
- Re-imports are safe by construction (existing files never modified), so
  re-running `--write` after landing a vocabulary change only adds the
  previously blocked cards. The dry-run report is the worklist.
- Written ≠ verified: imported abilities are placeholders and entries are
  `Pending`. Encoding and verification are `encode-set-batch` work,
  template-first; this skill ends at a loadable, honest catalog.
- Official-name overrides (capitalization, research misspellings that
  change derived IDs, apostrophe-variant printings) live in the importer —
  a collision on derived IDs during `--write` is a vocabulary bug to fix
  there, not a reason to rename a card file by hand.
