# Spec Delta

## REMOVED Requirements

### Requirement: Drafts never modify card files

**Reason**: Stale since `draft --apply` landed (2026-12-24): the requirement
banned every command that writes drafts into card files, while the apply
tier writes template matches. The renamed replacement states the actual
invariant — read-only by default, two enumerated explicit write paths.

**Migration**: Use `Drafts are read-only unless an explicit write path
runs`. No data migration; `draft --apply` behavior is unchanged.

## ADDED Requirements

### Requirement: Drafts are read-only unless an explicit write path runs

The system SHALL emit draft reports and proposals only as command output
or proposal artifacts, and SHALL write card files only through the two
explicit write paths: template apply, which writes exact template matches
pinned by the oracle, and proposal approval, which writes exactly an
approved proposal after re-validation. Any other draft invocation SHALL
leave every file under `cards/` unchanged.

#### Scenario: Report and propose never write

- **WHEN** `draft` runs with its report or `--propose` output for a set or
  card
- **THEN** no file under `cards/` changes, including for cards whose
  proposals were emitted

#### Scenario: The two write paths remain enumerable

- **WHEN** the draft command surface is reviewed
- **THEN** template apply and proposal approval are the only invocations
  that can modify card files, and each refuses loudly outside its gate

### Requirement: Near-miss proposals name their family and holes

The system SHALL, for each placeholder the exact-match tier refuses,
derive a proposal from the triage-owned family nearest the wording: the
family name, the typed holes it filled (numbers, classifications, names,
filters), the proposed typed encoding in canonical form, and the
remainder of the placeholder text the proposal does not consume. A
placeholder with no owning family, or whose remaining clauses the
vocabulary cannot express, SHALL produce no proposal and report the
refusal reason.

#### Scenario: A near-miss produces a reviewable proposal

- **WHEN** a placeholder's wording matches a landed family plus one
  qualifier the family's templates refuse
- **THEN** `draft --propose` emits a proposal naming the family, the
  filled holes, the full proposed encoding, and the unconsumed remainder,
  without writing any card file

#### Scenario: An inexpressible clause refuses

- **WHEN** a placeholder's remainder contains a clause no template
  vocabulary composes
- **THEN** no proposal is emitted for that ability and the report names
  the unsupported clause instead of emitting a partial encoding

#### Scenario: A familyless placeholder is reported

- **WHEN** the triage owns no family for a placeholder's wording
- **THEN** the propose report lists it as unowned rather than proposing
  from an unrelated family

### Requirement: Approval writes exactly the approved proposal

The system SHALL write a proposal's encoding only on an explicit approve
invocation naming the proposal, SHALL re-validate before writing —
registry validation of the encoding, and equality of the placeholder text
with the text the proposal was derived from — and SHALL refuse on any
mismatch or validation failure. The written card is `Encoded`, records
the assisted tier per the proposed-encoding contract, and its coverage
entry stays `Pending` until referenced scenario evidence exists.

#### Scenario: An approved proposal is written verbatim

- **WHEN** `draft --approve` names a reviewed proposal and the card's
  placeholder text is unchanged since the proposal was derived
- **THEN** the written abilities equal the proposal's encoding in
  canonical form, and the placeholder is replaced

#### Scenario: A drifted placeholder refuses

- **WHEN** the card's placeholder text changed after the proposal was
  derived
- **THEN** the approval refuses, names the drift, and writes nothing

#### Scenario: An invalid proposal refuses

- **WHEN** an approved proposal's encoding fails registry validation
- **THEN** the approval reports the validation error and the card stays
  `Unencoded`

#### Scenario: Approved is not verified

- **WHEN** an approval writes an encoding
- **THEN** the coverage entry does not claim Verified; it becomes
  Verified only when referenced evidence exists, per the coverage rules
