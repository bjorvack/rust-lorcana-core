# Spec Delta

## ADDED Requirements

### Requirement: Generated operation instances
The system SHALL store generated payment modifiers, continuous modifiers, floating triggers, and delayed triggers as typed instances with lifetime identity separate from card and object instances.

#### Scenario: Generated operation survives source lifetime
- **WHEN** a generated operation has a duration independent of its source object and that object leaves play
- **THEN** the operation instance remains evaluable until its own expiry rather than being removed with the source object lifetime

### Requirement: Continuous modifier evaluation
The system SHALL continuously evaluate static-ability conditions and dynamic values from current state while their source and target scopes remain applicable.

#### Scenario: Conditional strength recalculates
- **WHEN** a static modifier's amount depends on how many matching cards a player controls and that count changes
- **THEN** affected effective characteristics change immediately without waiting for a new event or manually refreshed modifier

### Requirement: Inkwell state movement
The system SHALL support atomic movement into the inkwell with explicit facedown visibility and ready or exerted state while preserving card-instance identity and zone uniqueness.

#### Scenario: Exerted ink cannot immediately pay
- **WHEN** a card enters the inkwell exerted through an effect
- **THEN** it remains in the inkwell facedown and cannot be exerted again for ink until a legal ready transition occurs

### Requirement: Reveal visibility provenance
The system SHALL record which cards were revealed, by which effect, and to which visibility scope so public and private views can be derived without exposing unrelated hidden information.

#### Scenario: Hidden look does not become public
- **WHEN** an effect privately inspects cards without revealing them
- **THEN** public views do not expose those card identities, while authorized private views and event provenance preserve the inspection outcome
