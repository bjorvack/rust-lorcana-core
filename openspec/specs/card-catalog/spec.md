# card-catalog Specification

## Purpose

Provides the validated, versioned card-definition catalog that supplies gameplay data to the engine while keeping printed text as display data and preserving stable card identity across zones, printings, and schema evolution.

## Requirements

### Requirement: One definition per gameplay card
The system SHALL represent each gameplay card as exactly one versioned definition and SHALL use stable gameplay identity independent of physical printing.

#### Scenario: Alternate art reuses gameplay definition
- **WHEN** an alternate-art printing has no mechanically meaningful wording change
- **THEN** it references the existing gameplay definition rather than creating a separate one

#### Scenario: Errata can create a new definition
- **WHEN** a reprint changes mechanics under the current official interpretation
- **THEN** the catalog can represent it as a new gameplay definition while preserving the old definition’s identity

### Requirement: Name collections and matching modes
The system SHALL store card names as a main name plus additional matching names and SHALL distinguish any-name matching from printed-name matching.

#### Scenario: Dual-named character remains one object
- **WHEN** a card is named with a combined printed name and also lists component names
- **THEN** all listed names participate in any-name matching while the card remains one gameplay object and one stack

#### Scenario: Printed-name matching ignores version
- **WHEN** a rule compares printed names rather than any matching name
- **THEN** the comparison uses the main printed name and does not treat different versions as different cards

### Requirement: Ink collections
The system SHALL store one or more inks as a collection without duplicate inks and SHALL support set-based comparisons.

#### Scenario: Single-ink card validates
- **WHEN** a Set 1 card lists exactly one ink
- **THEN** the definition is valid and exposes that ink as a one-element ink set

#### Scenario: Duplicate ink is rejected
- **WHEN** a definition lists the same ink twice
- **THEN** catalog validation fails with a stable diagnostic rather than silently deduplicating the collection

### Requirement: Printed text is not behavior
The system SHALL treat the printed text field as display and audit data and SHALL not parse it to determine gameplay behavior.

#### Scenario: Missing or changed text does not change mechanics
- **WHEN** a definition has empty, formatted, or typo-corrected printed text while its typed semantics remain the same
- **THEN** the loaded gameplay definition is unchanged

#### Scenario: Typed semantics govern behavior
- **WHEN** printed text and typed ability semantics differ because of an official errata
- **THEN** validation follows the current official interpretation represented by the typed definition and does not infer mechanics from the text string

### Requirement: Structural validation
The system SHALL reject malformed RON, unknown fields, missing required fields, duplicate gameplay IDs, filenames that do not match their definition ID, duplicate collector-number combinations where required, set references without manifests, invalid inks, invalid classifications, invalid kind combinations, and numeric values outside sensible bounds.

#### Scenario: Unknown field fails
- **WHEN** a card file contains a field absent from the declared schema version
- **THEN** loading fails with the file location and a stable unknown-field error code

#### Scenario: Duplicate identity fails
- **WHEN** two definitions in one registry use the same gameplay ID
- **THEN** registry construction fails and identifies both sources

#### Scenario: Malformed RON fails
- **WHEN** a card file cannot be parsed
- **THEN** validation reports the parse location and does not add a partial definition to the registry

### Requirement: Semantic validation
The system SHALL validate ability, effect, keyword, trigger, duration, and cost references so that bindings resolve, operations match card kinds, and unsupported variants fail clearly.

#### Scenario: Dangling effect reference fails
- **WHEN** an effect refers to a result binding that no earlier expression produces
- **THEN** semantic validation fails and identifies the unresolved reference

#### Scenario: Character-only operation is restricted
- **WHEN** an action or item uses an operation that only a character object can perform
- **THEN** validation fails with a semantic diagnostic rather than allowing a runtime no-op

#### Scenario: Unsupported variant fails
- **WHEN** a definition contains a syntactically valid future variant with no implemented runtime behavior
- **THEN** validation fails clearly instead of silently omitting the ability or effect

### Requirement: Deterministic registry
The system SHALL construct a registry with deterministic ordering, stable lookup by gameplay identity, collection diagnostics, and no duplicate definitions.

#### Scenario: Repeated loading is stable
- **WHEN** the same card files are loaded twice in the same order or a deterministic sorted order
- **THEN** the registry produces the same ordering and lookup results

#### Scenario: Registry diagnostics are actionable
- **WHEN** one or more files fail validation
- **THEN** the loader reports all collected diagnostics with file paths and stable error codes rather than stopping at the first unrelated parse error without context

### Requirement: Additive schema evolution
The system SHALL carry a schema version in every card file, prefer additive fields and variants, require a version bump and migration for semantic changes, and fail on unknown future variants rather than reinterpreting older definitions.

#### Scenario: Additive field is accepted
- **WHEN** a newer schema version adds an optional field understood by the loader
- **THEN** the definition loads without changing existing behavior

#### Scenario: Semantic change requires migration
- **WHEN** a field or variant changes meaning across schema versions
- **THEN** loading requires an explicit migration and version bump instead of silently applying the new meaning to old files

#### Scenario: Unknown future variant is rejected
- **WHEN** a file from a later schema version contains a variant the current loader does not know
- **THEN** validation fails with an unsupported-version or unsupported-variant diagnostic

### Requirement: Printing and deck-name boundaries
The system SHALL keep physical printing metadata separate from gameplay mechanics and SHALL base copy limits on full name rather than gameplay definition identity.

#### Scenario: Printing metadata is not mechanics
- **WHEN** two printings share gameplay mechanics but differ in set, collector number, language, or rarity
- **THEN** they share the same gameplay definition and remain distinct as printings

#### Scenario: Deck-copy limit uses full name
- **WHEN** deck construction checks the allowed number of copies
- **THEN** it compares full printed name plus version, not the internal gameplay definition ID

### Requirement: Set registry and membership
The system SHALL declare every known set in a manifest file carrying at least its number, name, and release information, SHALL reject printings that reference an unknown set, and SHALL derive per-set membership from printings without storing card-to-set assignment twice.

#### Scenario: Set manifest defines existence
- **WHEN** the loader constructs the registry
- **THEN** the sets known to the registry are exactly those declared by set manifests

#### Scenario: Unknown set reference fails
- **WHEN** a printing references a set number that has no manifest
- **THEN** validation fails with a stable unknown-set diagnostic identifying the printing

#### Scenario: Per-set view is derived and deterministic
- **WHEN** the registry is queried for the definitions and printings in a set
- **THEN** the result is derived from printing data, ordered deterministically, and repeated loading produces the same order

### Requirement: File organization and naming
The system SHALL store card definitions as flat files whose filename stem equals the definition ID, SHALL store printings in per-set printing files that reference definitions by ID, SHALL identify each definition by the slug of its full printed name, and SHALL treat filenames as navigational data that the loader validates but never parses for behavior.

#### Scenario: Filename matches definition identity
- **WHEN** a card file is loaded
- **THEN** its filename stem equals the definition ID inside the file, or validation reports a naming mismatch diagnostic

#### Scenario: Enchanted printings reuse the file
- **WHEN** an alternate-art printing of an existing gameplay definition is added
- **THEN** it reuses the existing definition card file unchanged and becomes an additional entry in the set's printings file, with no new gameplay mechanics

#### Scenario: Errata creates a revision file
- **WHEN** a reprint changes mechanics under the current official interpretation
- **THEN** a new definition file with a revision-suffixed ID is created and the original definition keeps its identity

#### Scenario: Printing without a definition is rejected
- **WHEN** a printings file references a definition ID that has no card file
- **THEN** validation fails with a stable dangling-definition diagnostic identifying the printing

#### Scenario: Definition without a printing is rejected
- **WHEN** a card file has no printing in any set printings file
- **THEN** validation fails with a stable missing-printing diagnostic identifying the definition

### Requirement: Named abilities
The system SHALL require a name on every triggered, activated, static and replacement ability and SHALL reject duplicate ability names within one definition.

#### Scenario: Missing ability name is rejected
- **WHEN** a triggered ability has no name
- **THEN** validation fails with a stable diagnostic identifying the card and ability position

#### Scenario: Duplicate names are rejected
- **WHEN** two abilities on one definition share a name
- **THEN** validation fails with a duplicate-name diagnostic

### Requirement: Per-ability display text and generated keyword reminders
The system SHALL store printed ability text per ability as display data and SHALL generate keyword reminder text from typed keyword data rather than storing it, without parsing either to determine behavior.

#### Scenario: Reminder text follows the typed keyword
- **WHEN** a card carries `Shift` or `Singer` with a value
- **THEN** its displayed reminder text is generated from the keyword's typed fields

#### Scenario: Text edits do not change mechanics
- **WHEN** an ability's display text is edited without changing typed semantics
- **THEN** the loaded gameplay definition's behavior is unchanged

### Requirement: Schema version 2 migration
The system SHALL migrate version 1 card files to version 2 through an explicit tool and SHALL reject version 1 files after migration.

#### Scenario: Migration preserves semantics
- **WHEN** a version 1 card file is migrated
- **THEN** the resulting definition loads to the same effective abilities, selections and conditions as before, or the migration fails and reports the card

#### Scenario: Version 1 is rejected after migration
- **WHEN** a version 1 file is loaded by the version 2 loader
- **THEN** loading fails with an unsupported-version diagnostic

### Requirement: Songs are singable by kind
The system SHALL give every song the Sing play option because of its song kind and SHALL reject an explicitly configured Sing option.

#### Scenario: Song can be sung without explicit option
- **WHEN** a song definition has no configured play options
- **THEN** an eligible character can sing it for free

#### Scenario: Redundant Sing option is rejected
- **WHEN** a song definition also lists `PlayOption(kind: Sing, cost: None)`
- **THEN** validation fails with a redundant-play-option diagnostic

### Requirement: Unencoded abilities are explicit and fail loudly
The system SHALL represent every printed ability or action effect that is not yet encoded as an explicit named placeholder, SHALL report each placeholder during validation, and SHALL reject game setup for any deck containing a definition with a placeholder.

#### Scenario: Placeholder is reported by validation
- **WHEN** the catalog is validated and a definition contains `Unencoded(name: "CEASELESS WORKER", kind: Triggered, ..)`
- **THEN** validation reports an `unencoded-ability` diagnostic naming the card and the ability

#### Scenario: Strict validation fails on placeholders
- **WHEN** strict validation runs over a catalog containing any placeholder
- **THEN** it exits with failure and lists every placeholder

#### Scenario: In-progress catalog still loads
- **WHEN** non-strict loading runs over a catalog containing placeholders
- **THEN** the registry loads and exposes the incomplete definitions with their unencoded ability names

#### Scenario: Game setup rejects incomplete cards
- **WHEN** a game is created with a deck containing a definition that has a placeholder
- **THEN** setup fails with a typed error naming the card and the unencoded ability, and no game state is created

#### Scenario: Encoding replaces the placeholder by name
- **WHEN** a placeholder is replaced by an encoded ability with a different name
- **THEN** validation fails with a diagnostic naming the unmatched placeholder name

### Requirement: ASCII transliteration in definition IDs
The system SHALL derive definition IDs from full printed names by mapping each non-ASCII Latin letter to its most similar ASCII letter or letters, SHALL reject a name containing a non-ASCII letter with no mapping, and SHALL leave the printed display name unchanged.

#### Scenario: Accented letter is transliterated
- **WHEN** the definition ID is derived for "Te Kā – Heartless"
- **THEN** the ID is `te-ka-heartless`

#### Scenario: Ligatures expand
- **WHEN** a full name contains `æ` or `ß`
- **THEN** the derived ID contains `ae` or `ss` in their place

#### Scenario: Unmapped letter fails loudly
- **WHEN** a full name contains a letter outside ASCII and the transliteration table
- **THEN** ID derivation fails with a diagnostic naming the character instead of dropping it

#### Scenario: Non-letter symbols keep current handling
- **WHEN** a full name contains apostrophes, `&` or punctuation such as `!`
- **THEN** they are dropped as before, so "Merlin’s Wand" is still `merlins-wand`

#### Scenario: Display name is preserved
- **WHEN** a card named "Te Kā" is loaded
- **THEN** its printed name is still "Te Kā" and name-matching queries use the printed name

### Requirement: Mechanics files are independent of reprints
The system SHALL allow adding a printing of an existing definition without modifying that definition's card file.

#### Scenario: Reprint changes only printing data
- **WHEN** a later set reprints an existing card unchanged
- **THEN** only a printings file changes and the definition file is byte-identical

### Requirement: Add location cards
The system SHALL support location cards: a location is a playable card kind whose move cost characters pay to move to, whose controller gains its lore at the Set step, which can be challenged, and which is banished by damage equal to its willpower. Unsupported location variants and move costs SHALL fail loudly instead of being treated as no-ops.

#### Scenario: Moving a character
- **WHEN** a character and a location with move cost 2 are in play and the active player pays 2 ink and moves the character to that location
- **THEN** the character is at that location, a subsequent move to the same location does nothing and costs nothing, and another legal move to a different location is allowed if the player pays its move cost (CR 4.7.1–4.7.3)

#### Scenario: Location banish
- **WHEN** a location with 3 willpower and a character at it takes 3 damage
- **THEN** the location is banished and the character remains in play but is no longer at a location (CR 1.8.1.4, CR 5.6.6)

### Requirement: Pending-ability triage report
The system SHALL classify every Unencoded ability in the configured sets into exactly one class — a template hit, a grammar extension naming its tracked template family, a primitive need naming its owning change, or an interpretation need — in a deterministic report with a machine-readable mode.

#### Scenario: Every pending ability is classified
- **WHEN** the triage runs over the configured sets
- **THEN** each Unencoded ability and action effect appears in exactly one class with its card named, in a total order

#### Scenario: The report is deterministic
- **WHEN** the triage runs twice on unchanged data
- **THEN** the text and JSON outputs are identical

#### Scenario: Primitive claims are checkable
- **WHEN** an ability is classified as needing a primitive
- **THEN** the report names the owning OpenSpec change, and the change exists

#### Scenario: Unowned families are visible
- **WHEN** a classified family has no queued owning change
- **THEN** the report marks it unowned so the gap becomes a new change rather than a silent default

### Requirement: Per-set coverage matrix membership
Every configured set SHALL have exactly one coverage entry per gameplay definition printed in that set, with no missing, stale, or duplicate definition IDs.

#### Scenario: Matrix membership diverges
- **WHEN** a configured set's coverage matrix omits a printed definition, names a definition not printed in that set, or repeats a definition ID
- **THEN** catalog validation fails and names the set and offending definition ID

#### Scenario: Every configured set is checked
- **WHEN** the ordinary catalog quality gate runs with multiple configured sets
- **THEN** membership validation covers every set rather than only the first completed set

### Requirement: Coverage evidence references resolve
Every behavior-test reference in every configured set's coverage matrix SHALL resolve to an existing Rust test or declarative scenario.

#### Scenario: Evidence reference is dangling
- **WHEN** a coverage entry names a test or scenario that does not exist
- **THEN** the quality gate fails and names the card and missing evidence reference

#### Scenario: Evidence source is renamed
- **WHEN** a referenced behavior test is renamed without updating its coverage entries
- **THEN** the quality gate rejects the stale reference instead of preserving `Verified` by inertia

### Requirement: Declared status matches fresh evidence
Every coverage entry's declared `Pending`, `Encoded`, or `Verified` status SHALL equal the status derived from its current card definition and referenced behavior evidence.

#### Scenario: Placeholder contradicts Verified
- **WHEN** a definition contains an `Unencoded` placeholder but its entry declares `Verified`
- **THEN** the quality gate derives `Pending` and rejects the mismatch

#### Scenario: Missing behavior evidence contradicts Verified
- **WHEN** a fully encoded definition has no referenced evidence that exercises it but its entry declares `Verified`
- **THEN** the quality gate derives `Encoded` and rejects the mismatch

#### Scenario: Evidence catches up to the matrix
- **WHEN** an entry declares `Encoded` although its current referenced evidence already exercises the fully encoded card
- **THEN** the quality gate reports the stale declared status so the matrix can be reconciled

### Requirement: Comments are not behavior evidence
A quoted card definition ID appearing only in a Rust comment SHALL NOT count as evidence that a behavior test exercises that card.

#### Scenario: Comment-only card mention
- **WHEN** a referenced test mentions the card ID only in a line or block comment and never in executable test code
- **THEN** the entry is evidence-derived as `Encoded`, not `Verified`

### Requirement: Completed-set regression gate
A set designated complete SHALL have an unskipped quality-gate assertion that every one of its coverage entries is evidence-derived as `Verified`; in-progress sets SHALL report gaps without failing solely for being incomplete.

#### Scenario: Completed set regresses
- **WHEN** any card in a completed set becomes `Pending` or `Encoded` under fresh evidence
- **THEN** the ordinary quality gate fails with the set and outstanding cards named

#### Scenario: In-progress set continues encoding
- **WHEN** an in-progress set still has `Pending` or `Encoded` cards
- **THEN** its matrix is still validated but the completed-set assertion does not reject it merely for being unfinished

#### Scenario: Existing completed sets are protected
- **WHEN** this change lands with Sets 1 and 2 fully verified
- **THEN** both sets have active completion regression gates before Set 3 is designated complete

### Requirement: Scenario evidence in the coverage matrix
The system SHALL accept a declarative scenario referenced as `scenario::<card-id>` as a coverage entry's behavior evidence and SHALL execute that scenario as the referenced behavior test.

#### Scenario: Scenario evidence verifies
- **WHEN** a fully encoded coverage entry cites an existing `scenario::<card-id>` whose scenario exercises that card
- **THEN** the entry derives `Verified` and the completed-set gap report omits it

#### Scenario: Only the card under test is credited
- **WHEN** a card appears only in another card's scenario setup
- **THEN** that card gains no evidence from the scenario

#### Scenario: Duplicate or empty scenarios fail
- **WHEN** two scenarios verify one card, or a scenario asserts nothing
- **THEN** evidence synthesis fails loudly before any status is generated

### Requirement: Kind-specific statistics for supported card kinds
The system SHALL enforce exactly the statistics required by each supported card kind and SHALL reject unsupported kinds rather than interpreting them as another kind or a no-op.

#### Scenario: Character statistics are required
- **WHEN** a character definition lacks strength, willpower, or lore
- **THEN** validation fails and identifies the missing characteristic

#### Scenario: Action does not take character statistics
- **WHEN** an action definition includes character strength, willpower, or lore fields
- **THEN** validation fails with a kind/statistic mismatch diagnostic

#### Scenario: Location statistics use the implemented location kind
- **WHEN** a location definition carries its required move cost, willpower, and lore
- **THEN** validation applies the location kind's rules instead of rejecting locations as a future or unsupported kind
