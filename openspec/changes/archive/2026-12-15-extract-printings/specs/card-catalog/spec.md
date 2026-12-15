# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Mechanics files are independent of reprints
The system SHALL allow adding a printing of an existing definition without modifying that definition's card file.

#### Scenario: Reprint changes only printing data
- **WHEN** a later set reprints an existing card unchanged
- **THEN** only a printings file changes and the definition file is byte-identical
