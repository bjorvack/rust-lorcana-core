# Tasks

## 1. Expression proof baseline

- [x] 1.1 Map every `expression-language` requirement to the governing section of `docs/expression-semantics.md` or `docs/engine-model.md`, and record any vocabulary gaps in the golden matrix document; verify each requirement has a source anchor.
- [x] 1.2 Define the shared expression sketches and timing model to use for golden cases, and verify that no sketch relies on card-specific runtime branching.

## 2. Golden expression matrix

- [x] 2.1 Create `docs/golden-expression-matrix.md` with an entry for each documented high-risk case and verify that all twelve cases are present.
- [x] 2.2 For each golden case, record current official card text, rules meaning, expression sketch, resolution/event trace, and expected outcome; verify the fields are complete and internally consistent.
- [x] 2.3 Add current Comprehensive Rules or current official source references to every case and verify that older set-note wording is not used where a current rule supersedes it.
- [x] 2.4 Add a regression-test scenario note for each golden case, including its expression bindings and observable event assertions; verify every case identifies at least one future test.
- [x] 2.5 Link the matrix from `docs/index.md` and `docs/testing.md`, and verify the new links resolve under a denied-warning rustdoc-quality review of the documentation.

## 3. Review and quality gate

- [x] 3.1 Review the completed matrix for card-ID branches, silent no-ops, printed-text parsing, or hidden-information leaks, and resolve any findings by extending a general primitive rather than special-casing a card.
- [x] 3.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after the golden matrix is reviewed and the required evidence is complete.
- Start dependent runtime changes only after this proof is archived.
