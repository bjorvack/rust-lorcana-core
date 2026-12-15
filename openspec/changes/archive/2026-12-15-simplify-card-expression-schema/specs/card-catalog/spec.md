# Spec Delta

## ADDED Requirements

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
