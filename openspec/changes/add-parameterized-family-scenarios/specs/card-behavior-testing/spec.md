# Spec Delta

## ADDED Requirements

### Requirement: Parameterized family scenarios instantiate per member

The system SHALL let a declarative scenario be authored once as a
parameterized family over typed parameters — card under test, names,
amounts, zones, and expected values — and SHALL instantiate it once per
member card bound in the family's manifest, executing each instance
against the real turn machine with that member's encoding.

#### Scenario: Each member runs as its own scenario

- **WHEN** a family manifest binds several member cards with their
  parameter values
- **THEN** the runner executes one scenario instance per member against
  that member's own encoding, and each instance's outcome is recorded
  separately

#### Scenario: A member instance credits only its member

- **WHEN** a family instance runs with member M as its card under test
- **THEN** the evidence credit follows the existing per-card rule: M's
  quoted definition ID is the evidence key, and cards used only in the
  instance's setup gain no credit

#### Scenario: Instantiation is deterministic

- **WHEN** the same family manifest is instantiated and run twice
- **THEN** both runs arrange identical state, produce identical events,
  and assert identical outcomes per member

### Requirement: Family divergence fails the member by name

The system SHALL fail a family instance whose member's encoding or
observed behavior does not match the family's shape — including a member
whose encoding the family's parameters cannot express — naming the
member and the divergent expectation, and SHALL keep the other members'
results unaffected.

#### Scenario: A divergent member fails alone

- **WHEN** one member's behavior diverges from the family expectation
  while its siblings match
- **THEN** that member's instance fails naming the member and the
  divergent fact, the siblings' evidence stands, and the failing member
  gains no evidence

#### Scenario: An inexpressible member refuses at load

- **WHEN** a manifest binds a member whose encoding cannot fill the
  family's parameters
- **THEN** loading fails naming the member and the unfillable parameter,
  and no instance runs for it

### Requirement: Family evidence participates in coverage as evidence

The system SHALL treat a passed family instance as the member's
referenced executable evidence for coverage purposes, so a member whose
instance passed and whose other gates hold derives as Verified by the
ordinary gaps derivation — and a member whose instance has not run
derives as it would without evidence.

#### Scenario: A passed instance flips its member

- **WHEN** the gaps tool derives status for a member whose family
  instance passed
- **THEN** the member is Verified when its encoding is Encoded and the
  instance's evidence reference is present in its coverage entry

#### Scenario: A missing instance does not fake status

- **WHEN** a member is bound in a manifest but its instance has not run
  or failed
- **THEN** the member derives as Pending or Encoded without evidence,
  never Verified
