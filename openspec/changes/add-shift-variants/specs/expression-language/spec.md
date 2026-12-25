# Spec Delta

## ADDED Requirements

### Requirement: Add shift variants
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

Set 4 scope ([design.md](../design.md)): non-ink Shift costs (`Discard`,
`RemoveCounters` ink drops), either-name Shift targets, exact printed-reminder
verification, and loud refusal of every other variant.

#### Scenario: Alternative-cost Shift
- **WHEN** a character with `Shift: Discard a song card` or `Shift Remove 2 ink drops` is played with Shift
- **THEN** the typed discard or ink-drop-removal cost is paid through the shared alternate-cost payment algebra, and no ink cost is paid instead

#### Scenario: Insufficient alternative cost
- **WHEN** a player attempts an alternative-cost Shift without enough matching cards in hand or enough ink-drop counters
- **THEN** the Shift play is refused and no payment or zone change occurs

#### Scenario: Either-name Shift target
- **WHEN** a character with Shift targeting `"named Flotsam or Jetsam"` is Shifted onto one of the player's characters named Flotsam or Jetsam
- **THEN** the target is legal and the Shift stack is formed; a character with neither name is not a legal target

#### Scenario: Printed reminder fidelity
- **WHEN** the importer maps a non-ink Shift keyword
- **THEN** the generated keyword reminder equals the printed Shift line, and a wording or target the typed keyword cannot represent fails the import naming the card

#### Scenario: Unknown Shift wording
- **WHEN** a research reminder text matching no known Shift variant and the importer runs
- **THEN** the import fails naming the card
