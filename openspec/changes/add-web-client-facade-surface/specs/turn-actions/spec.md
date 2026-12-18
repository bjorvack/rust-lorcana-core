# Spec Delta

## MODIFIED Requirements

### Requirement: Permission grants relax challenge targeting

> Contingent on task 6.1 (verify CR 4.6.4.2 against the official rules): if
> the exerted-defender requirement stands, this delta is dropped and the
> current behavior documented in rules-map instead.

The system SHALL allow declaring a challenge against any opposing character
that is in play, whether ready or exerted. `ChallengeReadyCharacters` stays
as a harmless restatement for card wordings that carry it. The challenger
SHALL still be ready and becomes exerted by the challenge.

#### Scenario: Challenging a ready character

- **WHEN the active player declares a challenge against a ready opposing
  character
- **THEN** the challenge resolves through the normal challenge steps

#### Scenario: The exerted defender is equally legal

- **WHEN the active player declares a challenge against an exerted opposing
  character
- **THEN** the challenge resolves through the normal challenge steps

#### Scenario: The challenger's requirements stand

- **WHEN the active player declares a challenge with a drying or already
  exerted character
- **THEN** the declaration is rejected as an illegal challenger

#### Scenario: Challenging a ready character under the grant

- **WHEN the active player declares a challenge against a ready opposing
  character and the challenger carries the grant
- **THEN** the challenge resolves through the normal challenge steps and
  ready Bodyguards satisfy the Bodyguard limiter

#### Scenario: Without the grant the rejection stands

- **WHEN no active grant covers the challenger and the declaration is illegal
  for the challenger's own status
- **THEN** the declaration is rejected as before — the grant relaxes only
  the defender's status requirement
