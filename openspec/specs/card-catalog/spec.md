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

### Requirement: Kind-specific required statistics
The system SHALL enforce that each supported card kind has exactly the statistics its kind requires and that unsupported kinds fail validation.

#### Scenario: Character statistics are required
- **WHEN** a character definition lacks strength, willpower, or lore
- **THEN** validation fails and identifies the missing characteristic

#### Scenario: Action does not take character statistics
- **WHEN** an action definition includes character strength, willpower, or lore fields
- **THEN** validation fails with a kind/statistic mismatch diagnostic

#### Scenario: Location is rejected until implemented
- **WHEN** a definition uses the future location kind
- **THEN** validation reports it as unsupported rather than interpreting it as a character, item, or no-op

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
The system SHALL store card definitions as flat files whose filename stem equals the definition ID, SHALL identify each definition by the slug of its full printed name, and SHALL treat filenames as navigational data that the loader validates but never parses for behavior.

#### Scenario: Filename matches definition identity
- **WHEN** a card file is loaded
- **THEN** its filename stem equals the definition ID inside the file, or validation reports a naming mismatch diagnostic

#### Scenario: Enchanted printings reuse the file
- **WHEN** an alternate-art printing of an existing gameplay definition is added
- **THEN** it becomes an additional printing in the same card file without a new file or new gameplay mechanics

#### Scenario: Errata creates a revision file
- **WHEN** a reprint changes mechanics under the current official interpretation
- **THEN** a new definition file with a revision-suffixed ID is created and the original definition keeps its identity
