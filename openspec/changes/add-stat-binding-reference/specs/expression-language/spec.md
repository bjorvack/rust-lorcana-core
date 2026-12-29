# Spec Delta

## ADDED Requirements

### Requirement: Characteristic reads of bound objects
The system SHALL resolve a `Stat` characteristic read's `Binding` reference through the same live-resolution path as other reference-reading operations, requiring exactly one live in-play object (CR 4.6.2). `Source`/`ThisCard` reads and the `PaidWith` last-known historical read keep their existing semantics.

#### Scenario: A bound object's current characteristic is read live
- **WHEN** an effect reads `Stat(characteristic: Lore, of: Binding)` for a bound character whose lore has been modified while in play
- **THEN** the read answers with the current effective value including the modification, and a reference with no single live answer fails loudly with a typed error instead of answering 0 or skipping the effect

#### Scenario: An unresolvable binding fails loudly
- **WHEN** a `Stat` read's binding is empty, unpopulated, or its object is no longer in play
- **THEN** resolution fails with a typed error instead of answering 0 or skipping the effect

#### Scenario: Existing reference reads are unchanged
- **WHEN** committed definitions read `Stat` of `Source`, `ThisCard`, or `PaidWith`
- **THEN** they resolve exactly as before (live source read; historical payment read), pinned by the existing tests
