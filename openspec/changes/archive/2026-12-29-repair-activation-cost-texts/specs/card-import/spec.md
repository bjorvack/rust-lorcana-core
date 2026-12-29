# Spec Delta

## ADDED Requirements

### Requirement: Printed activation cost in ability text
The system SHALL derive imported ability text from the full printed line minus its ability name, so the printed activation cost is present, and SHALL fall back to the research effect field only when the full line does not carry the name.

#### Scenario: The cost survives import
- **WHEN** the research full printed line is "NAME ⟳, 2 ⬡ — effect"
- **THEN** the imported placeholder text is "{E}, 2 {I} — effect"

### Requirement: Activation-cost repair gate
The system SHALL provide a repair command that recovers the printed activation cost for existing pending placeholders byte-exactly — the stored text must equal the printed line's post-cost tail under the importer's normalization — SHALL rekindle a printed-line static that the research kind labeled Activated, and SHALL refuse any mismatch instead of papering over it.

#### Scenario: A dropped cost is recovered
- **WHEN** a pending placeholder's stored text equals the printed line's post-cost tail
- **THEN** the repaired text is the cost prefix plus that tail, in braced notation

#### Scenario: A mismatch refuses
- **WHEN** the stored text differs from the printed effect
- **THEN** the repair names the card and both texts and writes nothing for it

#### Scenario: The repair is idempotent
- **WHEN** the repair runs again after a successful pass
- **THEN** it reports nothing to repair
