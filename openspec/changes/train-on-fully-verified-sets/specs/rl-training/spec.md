# Spec Delta

## ADDED Requirements

### Requirement: Training seats only fully verified sets

The training catalog SHALL seat definitions only from sets whose coverage
matrix is entirely `Verified` with test evidence, and SHALL print the
seated set list (set id and Verified count) at trainer startup.

#### Scenario: A fully verified set seats
- **WHEN** a set's coverage matrix has every entry `Verified`
- **THEN** its encoded definitions seat in training and the set appears in the startup seated-set report

#### Scenario: A partially encoded set is excluded wholesale
- **WHEN** a set's coverage matrix carries any `Pending` or `Encoded` entry
- **THEN** none of that set's definitions seat in training, even the verified ones, and the set is absent from the seated-set report

#### Scenario: Over-claimed labels do not seat
- **WHEN** a matrix declares every entry `Verified` but fresh card data or behavior evidence derives any entry as `Pending` or `Encoded`
- **THEN** the set is excluded wholesale despite its declared labels
