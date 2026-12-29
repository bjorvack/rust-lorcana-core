# Design

## Context

Encoding work splits three ways today: exact template matches apply
mechanically (`draft --apply`, oracle-gated), and everything else is
authored during batch sittings by the agent or by hand. The batch skill
carries the process; no spec states it. Two queued changes build on the
missing contract: `add-assisted-draft-apply` (the assisted tier's CLI)
and `add-parameterized-family-scenarios` (shared scenario authorship).
This change is deliberately docs-and-contract only: it fixes the
vocabulary and the rules so the other two changes have something to
implement against.

## Goals / Non-Goals

- Goals: one gated path for all writes; provenance and interpretation
  recording; the precedent flywheel stated as a rule.
- Non-Goals: no new CLI (that is `add-assisted-draft-apply`); no
  evidence-model change (that is `add-parameterized-family-scenarios`);
  no change to the oracle's strictness.

## Decisions

### D1 — Tiers are pipeline stages, not quality grades

Tier 1 (template-applied) is deterministic and oracle-pinned. Tier 2
(assisted) is a proposal a human approves; the approval is the gate that
replaces the oracle where no precedent exists. Tier 3 (authored) is the
existing batch behavior. All three end at the same verification
machinery; the tier only changes who or what authored the bytes. This
keeps "deterministic" honest: only tier 1 is claimed as deterministic
output.

### D2 — Provenance rides existing fields

The coverage matrix already carries `interpretation`, and card files are
canonical RON. Rather than new sidecar files, the provenance note is the
batch record: the coverage entry's test reference and interpretation
field name the evidence and the reading. A separate provenance ledger
was rejected — it duplicates the matrix and would drift.

### D3 — The flywheel rule is one sentence

An approved or authored encoding is precedent for a future template
extension only through the oracle: the extension must re-derive the
committed encoding (the catalog-wide parse oracle already enforces this
for every configured set). Proposals never widen `draft --apply` output
directly. This is what keeps tier-1 "deterministic" true after the
flywheel turns.

### D4 — Docs carry the flow; the skill follows

`docs/set-workflow.md` gains the tier flow (measure → apply → propose →
approve → hand) and `docs/set-expansion-plan.md` records the all-sets
ordering decision. The encode-set batch skill's front-end steps update in
the same sitting so the next batch uses the flow without re-deriving it.

## Risks / Trade-offs

- A docs-only change can rot if the CLI change lands with different
  vocabulary — mitigated by landing the contract first and naming the
  tiers identically in `add-assisted-draft-apply`.
- Provenance in free-text matrix fields is weaker than a ledger —
  accepted; the matrix is already the authority for status.

## Migration Plan

Land docs + batch-skill update in one sitting; no data migration. The
next set-3 batch is the first consumer.

## Open Questions

- None. The approval UX for tier 2 is owned by
  `add-assisted-draft-apply`.
