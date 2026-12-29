# Spec Delta

## ADDED Requirements

### Requirement: Dynamic cost filters on card queries

The system SHALL let a card query filter candidates by their printed cost compared against a referenced object's current characteristic value (for example the ability source's strength), evaluated at selection time so modifications to the referenced characteristic are honored (CR 4.6.2); the comparison SHALL use printed cost, independent of payment modifiers, matching the fixed-threshold cost filter's semantics.

#### Scenario: The filter reads the referenced characteristic at selection time
- **WHEN** an effect selects cards with a cost filter of "at most the referenced character's strength" and the referenced character's strength has been modified this turn
- **THEN** the selection legality follows the modified value, and a candidate whose printed cost is within the modified bound is selectable while a candidate above it is not

#### Scenario: The referenced object's absence fails loudly
- **WHEN** the filter's referenced object cannot be resolved at selection time (a dissolved source or an unpopulated binding)
- **THEN** selection fails with a typed error instead of silently matching every candidate or none

#### Scenario: The fixed-threshold filter is unchanged
- **WHEN** an existing query uses the fixed numeric cost filter
- **THEN** it compares against that constant exactly as before, and committed card data using it loads unchanged

#### Scenario: The filter renders in the CLI grammar
- **WHEN** a definition carrying the dynamic cost filter is validated, formatted, or drafted
- **THEN** the CLI renders the comparison with its referenced operand, and round-trips through `fmt` without semantic change
