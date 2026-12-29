# card-import Specification

## Purpose

Imports new-set card data into the catalog from pinned research snapshots reproducibly and non-destructively: typed, unambiguous fields only, with unencoded abilities as visible placeholders and every difference against committed data reported instead of applied.

## Requirements

### Requirement: Reproducible import from pinned snapshots
The system SHALL import set data only from a locally pinned research snapshot whose recorded hash matches, and SHALL produce identical output for identical input.

#### Scenario: Same snapshot, same output
- **WHEN** the same pinned snapshot is imported twice into empty directories
- **THEN** the written files are byte-identical

#### Scenario: Tampered snapshot is rejected
- **WHEN** a snapshot's content does not match its recorded SHA-256
- **THEN** the import fails before writing anything and names the snapshot file

### Requirement: Typed-only card data
The system SHALL import only identity, names, inks, cost, inkable, kind statistics, classifications, song flag, keywords with values, printings, and named placeholders for unencoded abilities and effects, and SHALL never write encoded abilities, effects or play options.

#### Scenario: Unencoded abilities become named placeholders
- **WHEN** a snapshot card has non-keyword abilities or action effects
- **THEN** the imported definition holds one `Unencoded` placeholder per ability or effect, carrying the source name, kind and text, and its matrix entry is Pending

#### Scenario: Unknown keyword fails loudly
- **WHEN** a snapshot card lists a keyword the schema does not know
- **THEN** the import fails and names the card and keyword instead of dropping it

### Requirement: Non-destructive re-import
The system SHALL leave existing card files and coverage entries unchanged when re-importing, and SHALL report any difference between the snapshot and committed data.

#### Scenario: Hand-authored data survives
- **WHEN** an import runs over a catalog whose cards have authored abilities and matrix test references
- **THEN** those files and entries are unchanged after the import

#### Scenario: Statistic drift is reported
- **WHEN** a snapshot card's cost or statistics differ from the committed definition
- **THEN** the import reports the card and field and does not modify the file

### Requirement: Drafts never modify card files
The system SHALL emit ability drafts only as command output and SHALL provide no command that writes drafts into card files.

#### Scenario: Draft output only
- **WHEN** a draft is requested for a card
- **THEN** suggested clauses are printed and no file under `cards/` changes

### Requirement: Missing abilities are flagged against the source
The system SHALL compare each card's source abilities with its encoded abilities and placeholders on every import run and SHALL report every source ability that has neither, failing in check mode.

#### Scenario: Silently missing ability is flagged
- **WHEN** a source card lists the abilities ANIMATE BROOM and CEASELESS WORKER and the committed definition encodes only ANIMATE BROOM, with no placeholder
- **THEN** the import reports `missing-ability` for CEASELESS WORKER on that card

#### Scenario: Check mode fails on missing abilities
- **WHEN** `import-set --check` runs and any card has a `missing-ability` finding
- **THEN** the command exits non-zero after listing every finding, and writes no files

#### Scenario: Unmatched encoded ability is reported
- **WHEN** a definition encodes an ability whose name matches no source ability
- **THEN** the import reports `unknown-ability` for review without failing check mode

### Requirement: Imported texts carry normalized notation
The system SHALL normalize the research sources' stat-symbol glyphs in imported card texts to the engine's braced notation conventions, both in written card files and in report echoes, and SHALL compare text drift normalized-to-normalized so a re-import reports real wording changes only.

#### Scenario: Import writes normalized text
- **WHEN** a snapshot card's ability or effect text carries stat glyphs (strength, ink, exert, lore symbols)
- **THEN** the written placeholder and action texts carry the braced notation instead, and a re-import against the same snapshot reports no text drift

### Requirement: Shift target requirement is derived from display text
The system SHALL derive a Shift keyword's target requirement from the snapshot's display text — same-name, classification-restricted, or unrestricted — and SHALL NOT depend on the structured source's reminder text to classify it.

#### Scenario: Same-name reminder maps to a same-name requirement
- **WHEN** a Shift card's display text says the card is played on top of one of the player's characters named X
- **THEN** the import maps a same-name target requirement carrying the Shift cost

#### Scenario: Classification restriction maps to a classification requirement
- **WHEN** a Shift card's display text restricts the target to characters of a classification
- **THEN** the import maps a classification target requirement for that classification

#### Scenario: Empty structured reminder does not fail the import
- **WHEN** the structured source carries no reminder text for a Shift instance whose display text states the target restriction
- **THEN** the import succeeds with the requirement derived from the display text

#### Scenario: Unrecognizable display text fails loudly
- **WHEN** a Shift instance's display text states no recognizable target restriction
- **THEN** the import fails naming the card instead of guessing a requirement

### Requirement: Written sets include their set manifest
The system SHALL write the set manifest (`cards/sets/set-N.ron`) when `import-set --write` creates a set's catalog, derived from the pinned snapshot's set metadata, with the set code left unset unless a verified code is authored.

#### Scenario: A written set loads
- **WHEN** `import-set --set N --write` completes
- **THEN** the catalog loads with no `MissingPrinting` or `UnknownSetReference` diagnostics for that set

#### Scenario: Existing manifests are never rewritten
- **WHEN** the set's manifest already exists
- **THEN** the import reports it and leaves the file untouched

#### Scenario: The dry run names the gap
- **WHEN** a dry run finds no manifest for the set
- **THEN** the report names the missing manifest as a finding

### Requirement: Add template assisted encoding
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Applied template equals hand encoding
- **WHEN** a set 1 or 2 card whose wording matches a template and draft --apply runs on a copy
- **THEN** the produced abilities equal the committed ones

#### Scenario: Unmatched wording is untouched
- **WHEN** a card whose wording matches no template and draft --apply runs
- **THEN** its Unencoded placeholder is unchanged

### Requirement: Printed activation cost in ability text
The system SHALL derive imported ability text from the full printed line minus its ability name, so the printed activation cost is present, and SHALL fall back to the research effect field only when the full line does not carry the name.

#### Scenario: The cost survives import
- **WHEN** the research full printed line is "NAME ⟳, 2 ⬡ — effect"
- **THEN** the imported placeholder text is "{E}, 2 {I} — effect"

### Requirement: Activation-cost repair gate
The system SHALL provide a repair command that recovers the printed activation cost for existing pending placeholders byte-exactly — the stored text must equal the printed line's post-cost tail under the importer's normalization — SHALL rekindle a printed-line static that the research kind labeled Activated, and SHALL refuse any mismatch instead of papering over it.

#### Scenario: A dropped cost is recovered
- **WHEN** a pending placeholder's stored text equals the printed line's post-cost tail
- **THEN** the repaired text is the cost prefix plus that tail, in braced notation

#### Scenario: A mismatch refuses
- **WHEN** the stored text differs from the printed effect
- **THEN** the repair names the card and both texts and writes nothing for it

#### Scenario: The repair is idempotent
- **WHEN** the repair runs again after a successful pass
- **THEN** it reports nothing to repair

### Requirement: Card text grammar renderer
The system SHALL render the grammar's covered subset of typed abilities — triggered abilities over the recognized trigger phrases and their composed effects — back to canonical printed text, and SHALL refuse any shape outside the subset with a typed error instead of paraphrasing.

#### Scenario: A covered ability renders to re-parsable text
- **WHEN** a committed triggered ability whose trigger and effect clauses are inside the grammar is rendered
- **THEN** the rendered text re-parses to a typed encoding semantically equal to the committed encoding after the oracle's canonical form

#### Scenario: An uncovered shape refuses
- **WHEN** an ability carries a trigger, condition, clause, or selection the grammar does not cover
- **THEN** rendering fails with a typed error naming the unsupported shape, and the ability is skipped by the round-trip gate rather than paraphrased

### Requirement: Round-trip gate over the committed corpus
The system SHALL verify, for every committed ability the renderer covers across all configured sets, that rendering and re-parsing yields the same typed encoding, with the ability's stored printed text carried through unchanged; the gate SHALL fail on any semantic divergence and SHALL require a minimum covered-ability count so a shrunken grammar cannot pass vacuously.

#### Scenario: Rendered text round-trips
- **WHEN** the harness renders a covered committed ability and re-parses the result
- **THEN** the re-parsed encoding equals the committed encoding in the oracle's canonical form

#### Scenario: The gate cannot rot to vacuous
- **WHEN** the renderer covers fewer than the required minimum of committed abilities
- **THEN** the harness fails, reporting the count

### Requirement: Catalog-wide parse oracle
The system SHALL run the parse oracle against every configured set, not only Sets 1 and 2: whenever the grammar claims a match on a committed ability, the produced encoding SHALL equal the hand encoding in the oracle's canonical form, and any divergence SHALL fail the gate naming the card and both shapes.

#### Scenario: A later-set match is pinned
- **WHEN** the grammar matches a committed Set 3 or Set 4 ability
- **THEN** the produced encoding must equal the hand encoding, and a divergence fails the oracle naming the card
