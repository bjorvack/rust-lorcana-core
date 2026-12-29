# Spec Delta

## ADDED Requirements

### Requirement: Proposed encodings follow one gated path

The system SHALL subject every encoding that replaces an `Unencoded`
placeholder — template-applied, assisted-approved, or directly authored
— to the same deterministic verification: registry validation of the
written definition, scenario evidence before any Verified status, and a
loud refusal that leaves the placeholder untouched when any gate fails.
The author of the encoding SHALL NOT change the gates it passes.

#### Scenario: Authored encoding passes the same gates

- **WHEN** an agent or hand author writes a definition body over a
  placeholder and the batch's verification runs
- **THEN** the registry validation, oracle overlap check, and evidence
  requirements applied are identical to those applied to a
  template-applied encoding

#### Scenario: A failed gate leaves the placeholder

- **WHEN** a proposed encoding fails registry validation or its scenario
  cannot exercise the encoded behavior
- **THEN** the write is refused with a diagnostic naming the card and the
  failed gate, and the placeholder remains `Unencoded`

#### Scenario: No silent Verified from the write path

- **WHEN** an assisted or authored encoding is written
- **THEN** the coverage entry records `Encoded` (or stays `Pending` until
  referenced evidence exists), never `Verified` as a side effect of the
  write

### Requirement: Proposed encodings record their reading

The system SHALL require every assisted or authored encoding's coverage
entry to state the interpretation call behind it in the matrix
`interpretation` field when the printed text admits more than one
reading, and SHALL record the authoring tier in the written artifact's
provenance note.

#### Scenario: An interpretation call is recorded

- **WHEN** a proposed encoding resolves an ambiguous printed wording
  (severity, timing, target scope) one way
- **THEN** the coverage entry's `interpretation` field names the chosen
  reading before the card is flipped to Verified

#### Scenario: Provenance survives the write

- **WHEN** the assisted tier or a batch author writes an encoding
- **THEN** the artifact records which tier produced it, so later audits
  can distinguish template-applied, approved, and hand-authored bodies

### Requirement: Approved encodings become oracle precedent

The system SHALL treat every committed encoding as oracle precedent: any
later template that matches a committed ability SHALL be pinned against
it by the catalog-wide parse oracle, and a template family SHALL NOT be
extended to cover a wording on the strength of an approved proposal
alone without the oracle re-deriving the committed encoding.

#### Scenario: A later template is pinned against an approved encoding

- **WHEN** a template extension matches a committed encoding that
  originated as an approved proposal
- **THEN** the oracle requires semantic equality with the committed
  encoding before the extension applies anywhere

#### Scenario: A proposal is not a template

- **WHEN** a reviewed proposal is approved and written
- **THEN** the approval writes exactly that encoding; it does not widen
  the exact-match template catalog or change `draft --apply` output
