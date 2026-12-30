# Spec Delta

## MODIFIED Requirements

### Requirement: Replacements rewrite before events occur

The system SHALL apply replacement effects to proposed events before they occur, with self-replacement first, affected-player choice among applicable replacements, one application per event, no duplicate stacking, and partial replacement that preserves unaffected parts.

#### Scenario: Replacement is not an undo
- **WHEN** a replacement modifies a proposed event
- **THEN** resulting triggers and history reflect the modified event rather than an original event followed by a reversal

#### Scenario: Partial replacement preserves the rest
- **WHEN** a replacement rewrites only part of an effect or event
- **THEN** unaffected portions continue as originally defined

#### Scenario: The affected player chooses among applicable replacements
- **WHEN** distinct applicable replacements from different sources would
  rewrite the same proposed event
- **THEN** the affected player chooses which applies first, later
  applicants apply only if the event they expect still exists, and the
  resolution waits for that choice like any other typed choice

#### Scenario: A duplicate instance ceases when another applies
- **WHEN** multiple instances of the same replacement effect apply to one
  event
- **THEN** the affected player chooses one instance, it applies, and the
  other instances cease to exist without applying or consuming receipts

#### Scenario: Self-replacement applies before the choice
- **WHEN** a proposed event carries a self-replacement and other
  applicable replacements
- **THEN** the self-replacement applies first and the remaining
  applicants are offered to the affected player for the rewritten event
