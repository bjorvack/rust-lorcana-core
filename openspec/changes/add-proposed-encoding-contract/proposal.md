# Proposal

## Why

Sets 3–4 have 202 pending abilities and sets 5–14 add ~997 measured
placeholders (all-sets probe, 2026-12-28), while the exact-template tier
matches only 17% of the later-set corpus with the current catalog. The
residue is authored by hand or by an agent in batch sittings, but the
workflow for *proposed* encodings — who authors, what verifies, what
provenance is recorded — is tribal knowledge in the batch skill rather
than a stated contract. At 14-set scale the verification machinery, not
the authoring, is what keeps fidelity; the contract must be explicit
before the assisted tier (`add-assisted-draft-apply`) and family
scenarios (`add-parameterized-family-scenarios`) build on it.

## What Changes

- A stated three-tier encoding pipeline: template-applied (exact match,
  existing), assisted (near-miss proposal, human-approved, new CLI
  change), and authored (agent or hand writes the definition directly).
  Every tier funnels through the same deterministic gates.
- Proposed-encoding rules: a proposal replaces a placeholder only after
  registry validation passes; scenario evidence is required before any
  Verified flip; the coverage entry's `interpretation` field records the
  reading call; a gate failure leaves the placeholder untouched.
- Provenance discipline: approved or authored encodings never claim
  Verified from the write path alone; once committed they become oracle
  precedent (the catalog-wide parse oracle pins any later template match
  against them automatically).
- Batch-workflow documentation: `docs/set-workflow.md` and the expansion
  plan record the tier flow, the approval rule, and the flywheel rule
  (approved encodings seed future template extensions; templates still
  require the oracle, never an approved proposal alone).

## Capabilities

### Modified Capabilities

- `card-import`: proposed encodings follow one gated path regardless of
  author, with recorded provenance and loud refusals.

## Impact

- `docs/set-workflow.md`, `docs/set-expansion-plan.md` (order-of-work and
  tier flow), the encode-set batch skill's front-end steps.
- No engine code. Depends on nothing; `add-assisted-draft-apply`
  implements its assisted tier and `add-parameterized-family-scenarios`
  its evidence step.
