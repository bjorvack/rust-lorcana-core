# Spec Delta

## ADDED Requirements

### Requirement: Descriptor bands cover the reachable range
The archive's descriptor bands SHALL span the range legal decks of the configured catalog can reach, so that no band is structurally unreachable, and the archive export SHALL report spread as occupied cells against reachable cells.

#### Scenario: Every band is reachable
- **WHEN** the reachability probe samples legal decks from the configured catalog
- **THEN** every pace, control and curve band is occupied by at least one sampled deck

#### Scenario: Spread is reported against reachable cells
- **WHEN** an archive is exported
- **THEN** its spread records occupied cells and reachable cells, and occupied never exceeds reachable

#### Scenario: Old-grid archives are rejected
- **WHEN** `--init-archive` is given an archive written under a different band schema
- **THEN** the search fails loudly instead of reinterpreting its keys
