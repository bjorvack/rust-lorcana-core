# Design

## Context

`draft` today has two modes: report (output-only) and `--apply` (writes
exact template matches, oracle-pinned by `draft_apply.rs` tests). The
triage already routes every placeholder to an owning family, and the
family templates compose trigger prefixes with clause lists over typed
holes. The assisted tier reuses exactly that machinery one step earlier:
where the exact matcher refuses, the owning family's composer still
knows which holes it *would* fill and which text remainder it cannot
consume. The main `card-import` spec still carries the pre-`--apply`
requirement "Drafts never modify card files"; this change replaces it
with the two-enumerable-write-paths form, fixing the drift.

## Goals / Non-Goals

- Goals: reviewable near-miss proposals with no new trust surface;
  writes only through explicit approval; full reuse of the family
  composers and the oracle's canonical form.
- Non-Goals: no new template families (that stays with the
  `extend-draft-templates-*` changes); no auto-approval; no batch
  scripting of approvals — one approval invocation per reviewed
  proposal.

## Decisions

### D1 — Proposals are derived, never stored

`--propose` is deterministic: same catalog, same proposals. The approval
flow re-derives the proposal from the current catalog and compares it to
what was reviewed (or takes the reviewed artifact as input), rather than
persisting proposal state in the repo. Rejected: a committed
`proposals/` directory — it duplicates the catalog and would drift; the
drift check on placeholder text is the guard that matters.

### D2 — The proposal is the family composer's partial success

`exact_triggered`/`exact_activated`/`exact_static` return `None` on any
unconsumed text. The propose tier calls the same composers in a
collecting mode: matched clauses accumulate, the unmatched remainder is
reported, and a proposal is emitted only when the remainder is empty or
the consumer explicitly reviews it as an assisted near-miss (remainder
stated in the proposal). A proposal with a non-empty remainder is the
normal case — the reviewer decides whether the remainder is a real
ability clause (refuse) or reminder text (safe to ignore, matching the
apply tier's reminder rules).

### D3 — Approval re-validates everything

The approve path runs the registry's own validation, the placeholder
drift check, and re-derives canonical form before writing. It cannot
write a `Verified` status: status is the coverage tooling's derivation
from evidence, not the writer's to grant.

### D4 — Family selection follows the triage

The propose tier asks the triage for the owning family first and only
proposes from that family, so a mis-routed wording surfaces as
"unowned" instead of a wrong-family proposal. This keeps triage the
single authority on family membership (same rule the probe used).

## Risks / Trade-offs

- Proposal quality depends on family composers' partial-match modes;
  families that fail all-or-nothing internally will under-propose until
  their `extend-draft-templates-*` change lands. Accepted: propose
  reports what it could not consume, which is itself triage signal.
- Two write paths on one command invites flag accidents — mitigated by
  keeping `--apply` and `--approve` as separate, named paths with
  distinct refusals, and by the read-only default.

## Migration Plan

Land after `add-proposed-encoding-contract`; the first set-3 batch that
follows consumes proposals for its near-misses. No data migration.

## Open Questions

- Whether `--approve` takes an inline proposal file or re-derives and
  compares — resolved at implementation against the drift-check shape
  (D1); both satisfy the spec's re-validation requirement.
