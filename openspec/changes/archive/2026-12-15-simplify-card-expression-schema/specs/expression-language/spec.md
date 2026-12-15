# Spec Delta

## ADDED Requirements

### Requirement: Named reusable selectors
The system SHALL provide a closed set of named selectors that expand to card queries at load time and SHALL give the expanded query identical semantics to its explicit form.

#### Scenario: Named selector equals explicit query
- **WHEN** a card uses `OpposingCharacter` and an equivalent card uses `CardQuery(zone: Play, owner: Opponent, card_type: Character)`
- **THEN** both load to equal selections and resolve identically

#### Scenario: Unknown selector name is rejected
- **WHEN** a card references a selector name outside the closed set
- **THEN** loading fails with a diagnostic naming the selector rather than treating it as a custom query

### Requirement: Inline single-target selection
The system SHALL accept an inline selection as the target of a single-target effect and SHALL treat it as a binding used by exactly that effect, so that an explicit `bind` is required only when a selection is reused.

#### Scenario: Inline selection behaves like a bound selection
- **WHEN** an effect targets an inline selection and a second effect would otherwise bind and reference the same selection once
- **THEN** both resolve the same choice, events and outcome

#### Scenario: Reuse requires an explicit binding
- **WHEN** a later step references a selection that was only given inline
- **THEN** validation fails with a missing-binding diagnostic

### Requirement: Single ability condition with timing mode
The system SHALL give a triggered ability one condition plus a timing mode that states whether the condition is checked at trigger time, at resolution, or both.

#### Scenario: Intervening condition is checked twice
- **WHEN** an ability uses the intervening timing mode and the condition becomes false between queueing and resolution
- **THEN** the ability is queued but does not resolve its effect

#### Scenario: Trigger-time-only condition
- **WHEN** an ability uses the trigger-time mode and the condition is false when the trigger occurs
- **THEN** the ability is not queued, and later changes to the condition do not affect it

#### Scenario: Resolution-only condition
- **WHEN** an ability uses the resolution mode and the condition is false at trigger time but true at resolution
- **THEN** the ability is queued and resolves its effect

### Requirement: Several independent triggers on one ability
The system SHALL allow one triggered ability to list several trigger conditions and SHALL create an independent trigger opportunity for each occurrence of any of them.

#### Scenario: Play and quest both trigger the same ability
- **WHEN** Jasmine – Queen of Agrabah is played and later quests in the same game
- **THEN** CARETAKER triggers once for the play and once for the quest, each resolved independently
