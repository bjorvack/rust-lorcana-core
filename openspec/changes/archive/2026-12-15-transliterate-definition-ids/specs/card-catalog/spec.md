# Spec Delta

## ADDED Requirements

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
