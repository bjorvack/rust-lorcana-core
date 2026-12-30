# Tasks

## 1. Proposal derivation

- [x] 1.1 Add the collecting mode to the family composers
  (`draft_templates.rs`): matched clauses + unconsumed remainder instead
  of all-or-nothing `None`, reusing the existing trigger-prefix and
  clause vocabulary without changing `--apply` behavior.
- [x] 1.2 `draft --propose [id | --set N]`: per refusing placeholder,
  ask the triage for the owning family, derive the proposal (family,
  filled holes, canonical proposed encoding, unconsumed remainder), and
  print the report; write nothing.
- [x] 1.3 Refusals with typed diagnostics: no owning family (report as
  unowned), clause the vocabulary cannot compose (name the clause),
  reminder-text-only remainder (safe-to-ignore, same rules as the apply
  tier).
- [x] 1.4 Unit tests: proposals for representative set-3 near-misses
  (one per landed family), remainder reporting, and unowned routing;
  oracle regression tests confirm `--apply` output is byte-identical to
  before the collecting mode.

## 2. Approval write path

- [x] 2.1 `draft --approve`: re-derive or load the named proposal, run
  registry validation and the placeholder drift check, write the
  encoding in canonical form, and record the assisted tier per the
  proposed-encoding contract; refuse loudly on drift or validation
  failure. Beyond the original scope, per the amended spec delta: the
  re-derivation gate also compares the re-derived remainder, and a
  proposal whose remainder carries non-reminder clause text refuses at
  approval (a partial ability encoding is never written).
- [x] 2.2 Tests: approve writes verbatim on unchanged text; drifted
  placeholder refuses; invalid encoding refuses; the coverage entry is
  not Verified after approval; canonical-form equality between approved
  write and reviewed proposal. Plus: partial-composition refusal,
  reminder-only approval, and hand-blanked-remainder drift refusal
  (8 approve tests total).

## 3. Documentation

- [x] 3.1 `docs/set-workflow.md`: the propose/approve section of the
  tier flow (per `add-proposed-encoding-contract` task 1.1), including
  the remainder-review rule and the two-write-paths enumeration. Landed
  with `add-proposed-encoding-contract` (13e28e2) — the docs agent owned
  this file; the partial-composition rule added in e3ee3ec.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy
  `-D warnings`, tests, strict openspec validate, vocab check, doc
  build). Green in the implementing worktree and again on main after the
  merge (eba365b).
