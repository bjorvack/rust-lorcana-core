# Proposal

## Why

Sets 3/4 pending carry ~34 static abilities whose wording repeats the templated static families from Sets 1/2: other-character stat modifiers, keyword grants, and conditional self statics keyed on strength or damage.

## What Changes

- Static templates: "Your other CLASS characters get +N/-N", "Your other characters gain KEYWORD", "While this character has N or more strength, ...", damage-conditional self statics.
- Named-character and classified scoping with the existing exclusion rules ("your other" refuses to include the source).
- The Sets 1/2 oracle gate before any application.

## Capabilities

### Modified Capabilities

- card-import: the exact-match template catalog covers the recurring static families.

## Impact

- crates/lorcana-cli/src/draft_templates.rs, crates/lorcana-cli/src/draft_apply.rs, docs/set-workflow.md, docs/set-expansion-plan.md.
