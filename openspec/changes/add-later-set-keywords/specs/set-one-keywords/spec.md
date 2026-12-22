# Spec Delta

## ADDED Requirements

### Requirement: Add later set keywords
The system SHALL support the behavior described in this change's proposal, and SHALL fail loudly on unsupported variants instead of treating them as no-ops.

#### Scenario: Unknown keyword fails
- **WHEN** a snapshot card with an unregistered keyword and the importer runs
- **THEN** it fails naming card and keyword

#### Scenario: Sing Together
- **WHEN** a song with Sing Together 10 and ready characters totaling 10 cost and they exert together
- **THEN** the song is played for free
