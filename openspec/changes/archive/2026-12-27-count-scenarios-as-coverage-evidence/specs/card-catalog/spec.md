# Spec Delta

## ADDED Requirements

### Requirement: Scenario evidence in the coverage matrix

The system SHALL accept a coverage entry's behavior evidence to be a declarative scenario referenced as `scenario::<card-id>`, and SHALL treat the referenced scenario as the entry's behavior test.

#### Scenario: Scenario evidence verifies
- **WHEN** a coverage entry cites `scenario::<card-id>` and the scenario exists in the set's behavior file
- **THEN** the entry counts as Verified and the gap report omits it

#### Scenario: Only the card under test is credited
- **WHEN** a card appears only in another scenario's setup
- **THEN** the card gains no evidence from that scenario

#### Scenario: Duplicate or empty scenarios fail
- **WHEN** two scenarios verify one card, or a scenario asserts nothing
- **THEN** evidence synthesis fails loudly before any status is generated
