# Spec Delta

## ADDED Requirements

### Requirement: Double valued-keyword grants compose as a sequence

The system SHALL provide an exact-match template for wordings granting
two valued keyword instances in one clause ("gets +N {S} and gains
Challenger +2 and Resist +2" family), composing as a bound selection
followed by one `GrantKeyword` per keyword with the printed values, and
SHALL refuse mismatched or unvalued variants by name instead of
silently dropping a keyword.

#### Scenario: The committed charge encoding re-derives

- **WHEN** the template vocabulary re-derives the committed charge
  double-grant encoding
- **THEN** the derived encoding equals the committed one in the oracle's
  canonical form

#### Scenario: A mismatched value refuses

- **WHEN** a wording grants two keywords whose values differ from the
  pattern's typed holes in an unmatchable way
- **THEN** the ability stays Unencoded with a named refusal rather than
  a single-keyword encoding

### Requirement: The renderer covers location while-here triggers

The card-text renderer SHALL render triggered abilities whose trigger is
the location while-here family (`EventAtLocation`: quests while here,
banished while here, challenged-and-banished while here), and the
round-trip gate SHALL cover the location family's committed abilities
like any other covered shape.

#### Scenario: A while-here ability round-trips

- **WHEN** a committed while-here triggered ability is rendered and
  re-parsed
- **THEN** the re-parsed encoding equals the committed encoding in the
  oracle's canonical form, and the round-trip gate counts it covered
