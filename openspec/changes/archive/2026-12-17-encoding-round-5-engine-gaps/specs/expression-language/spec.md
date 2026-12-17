# Spec Delta

## ADDED Requirements

### Requirement: Challenge-defender proposed-event predicate
The system SHALL provide a replacement-`applies_to` predicate that requires the proposed event's challenge context to name the evaluating source in a given challenge role and the opposite role's object to match a card query, so wordings such as "whenever this character challenges a damaged character" gate a damage rewrite on the challenge's target.

#### Scenario: The role gate pins the source
- **WHEN** the predicate requires the challenger role and the proposed challenge names a different character as challenger
- **THEN** the predicate does not hold, including when the source is the challenge's defender

#### Scenario: The other-role query gates on the defender's state
- **WHEN** the predicate's query requires a damaged character and the proposed challenge's defender has no damage on it
- **THEN** the predicate does not hold

#### Scenario: The other-role query evaluates like a proposed victim
- **WHEN** the predicate's query carries an owner scope or filters
- **THEN** the owner scope resolves against the replacement's controller, a non-play zone never matches, and the full card query runs on the object's top card

#### Scenario: The predicate holds nothing without a source or context
- **WHEN** a generated replacement with no source object uses the predicate, or the proposed event carries no challenge context
- **THEN** the predicate does not hold instead of matching every challenge

#### Scenario: The predicate is valid only in a replacement's applies_to
- **WHEN** a challenge-defender predicate appears in a triggered-ability condition, a guard, or a static-ability condition
- **THEN** validation fails with the proposed-event-outside-replacement diagnostic

### Requirement: Enters-play-exerted static marker vocabulary
The system SHALL provide a static modifier that marks a character to enter play exerted. It is an entry state consumed by the play paths, not a continuous modifier: it has no effect while the card is in play. Validation SHALL reject the marker on non-character cards, and SHALL reject conditional or time-limited marker statics, because the play paths honor only the unconditional while-source-in-play form.

#### Scenario: The marker on a character is accepted
- **WHEN** a character carries an unconditional, while-source-in-play static with the marker
- **THEN** validation reports no diagnostic

#### Scenario: The marker on an action or item is rejected
- **WHEN** a non-character card carries the marker
- **THEN** validation fails with the character-only-operation diagnostic

#### Scenario: A conditional or time-limited marker is rejected
- **WHEN** the marker's static ability carries a condition or a duration other than while-source-in-play
- **THEN** validation fails with the invalid-entry-marker diagnostic
