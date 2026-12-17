# Spec Delta

## ADDED Requirements

### Requirement: Permission-grant modifiers
The system SHALL track generated permission grants on in-play objects with rule-modifier duration semantics, in a registry distinct from preventions, observable by the challenge legality checks.

#### Scenario: An active grant waives the exerted-defender requirement
- **WHEN** the challenger carries an active challenge-ready-characters grant
- **THEN** a ready opposing character is a legal challenge target

#### Scenario: Ready bodyguards count as available under the grant
- **WHEN** the challenger carries the grant and the challenged player controls a ready Bodyguard
- **THEN** that Bodyguard satisfies the Bodyguard limiter

### Requirement: Binding snapshots on generated effects
The system SHALL store the bindings a created trigger carries on its generated effect and on the queued trigger's context, so the snapshot survives into a later turn's resolution.

#### Scenario: The snapshot survives past the creating resolution
- **WHEN** the creating effect finishes and the trigger queues during a later end-of-turn phase
- **THEN** the queued trigger resolves with the creation-time bindings seeded into its resolution context

### Requirement: Departure provenance names the departed object
The system SHALL record the departed object identifier on departure events for single-card moves out of play, matching the whole-object move path, so provenance scans can find a leaving card's abilities.

#### Scenario: An effect move out of play names the object
- **WHEN** an effect moves a character from play to a hand
- **THEN** the recorded departure event names the character's object as its source

### Requirement: Query references to a dissolved source degrade to no match
The system SHALL resolve card-query references (such as `exclude: Source`) against a dissolved source object as an empty card set instead of erroring, while scalar reads with no empty answer (`Stat`, `DamageOn`) keep failing loudly.

#### Scenario: A post-banishment trigger excludes its dissolved source
- **WHEN** a trigger resolving after its source was banished evaluates a query carrying `exclude: Source`
- **THEN** the reference contributes an empty exclusion set and the query matches the remaining cards without error

#### Scenario: A scalar read of a dissolved source still fails loudly
- **WHEN** an expression reads `Stat` or `DamageOn` of a reference whose source object has dissolved
- **THEN** evaluation raises an error rather than silently returning zero
