# Tasks

## 1. Contract documentation

- [x] 1.1 `docs/set-workflow.md`: add the three-tier encoding pipeline
  (template-applied / assisted / authored), the tier flow (measure →
  apply → propose → approve → hand), the gated-path rule (registry
  validation, scenario evidence, loud refusal), and the provenance rule
  (`interpretation` field, no silent Verified).
- [x] 1.2 `docs/set-expansion-plan.md`: record the all-sets ordering
  decision (Phase 0 tooling → importer completion → sets 3–4 closure →
  per-set campaigns 5–14) and cite the probe's measured floor (17%
  exact-match on the six writable sets) as the baseline the template
  flywheel improves on.

## 2. Workflow integration

- [x] 2.1 Update the encode-set batch skill's front-end steps to the tier
  flow, including the approval rule (a tier-2 proposal is written only
  after explicit approval) and the flywheel rule (approved encodings are
  precedent only via the oracle).
- [x] 2.2 Add the contract's refusal semantics to the batch skill's
  escalation notes: a failed gate returns the card to placeholder with a
  diagnostic, and the batch records the failure instead of forcing it.

## 3. Gate

- [ ] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green (this change
  is docs-only; the gate confirms openspec validate and no doc-driven
  test drift). Deferred to the orchestrator's post-merge gate on main —
  openspec validate strict is green (83/83); the full gate runs after
  the sibling changes merge.
