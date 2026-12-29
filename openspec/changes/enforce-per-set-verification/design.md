# Design

## Context

The Set 1 integration test and CLI independently discover Rust behavior-test sources and extract function bodies. Their module lists have already diverged: the CLI includes `set_two_behavior`, while the Set 1 test reader does not. Only the test-side copy is wired to a real-matrix assertion, and only for Set 1. Declarative scenario evidence already has a shared synthesizer.

The committed matrices currently agree with fresh evidence under the CLI reader, and the audit found no comment-only evidence. The full containerized gate is green, including the trained-agent and wasm parity tests. Default snapshot crosschecks pass for Sets 1–3; Set 4 has an identity error. Strict crosschecks additionally report reminder-text warnings in every imported set.

## Goals / Non-Goals

**Goals:**

- One deterministic evidence-discovery and status-evaluation implementation shared by catalog tests and tooling.
- Generic validation of all configured sets, with an explicit completed-set registry used by both tests and the crosscheck command.
- Comment-aware Rust evidence extraction with focused lexer regressions.
- A small, repeatable closure path for Set 3, then Set 4 and later sets.
- Agent instructions that make the same workflow discoverable without reading this change.

**Non-Goals:**

- Proving statically that arbitrary Rust test assertions are semantically strong. Human card review remains necessary; declarative scenarios are preferred for simple cards.
- Encoding pending cards, repairing current reminder-text warnings, or changing the existing meaning of `Verified` into a strict rendered-text certificate.
- Retraining or promoting a model in this change.
- GameState clone removal, event-log indexing, or other optimization without a release-mode measurement.
- Broad file-split refactoring outside the evidence readers touched here.

## Decisions

### 1. Put shared evidence evaluation in `lorcana-cards::coverage`

Extend the existing coverage module with a development-tooling submodule that owns the behavior-source registry, deterministic source reading, function-body extraction, comment stripping, scenario-body merging, and per-set matrix evaluation. Return structured diagnostics rather than formatted strings so the CLI and tests can present the same failures appropriately.

The public surface is justified by cross-crate use: `lorcana-cli` and the later training-catalog filter need the same answer as the catalog tests. The engine never calls this code, and no runtime text parsing is introduced—the inspected Rust source is test evidence, not card rules text.

**Alternative considered:** move the reader into test support. Rejected because the CLI and training consumer cannot share integration-test support without duplicating it again.

### 2. Discover matrices from set manifests and evaluate per set

Load each configured set's manifest, printings, definitions, and coverage matrix. For each set, compare the printed definition set and matrix IDs, detect duplicate entries, resolve every evidence key, and compare declared and observed statuses. Keep set slices independent so a reprinted definition is evaluated against each set's own matrix entry.

A single ordered source registry includes all eligible behavior modules, including `set_two_behavior` and `set_two_keywords`, plus directory modules and declarative scenarios. Deterministic path sorting and `BTreeMap` storage preserve replayable diagnostics.

**Alternative considered:** hard-code one test file per set. Rejected because cards legitimately reference shared behavior-family and turn-action tests.

### 3. Strip comments with a small Rust-aware lexer, not substring deletion

Before matching a quoted definition ID, remove line and block comments while preserving string, character, and raw-string contents. The extractor remains a documented smoke check over function bodies, not a control-flow analysis. Tests cover URLs inside strings, escaped quotes, raw strings, nested block comments, and IDs appearing in both comments and executable code.

**Alternative considered:** accept only declarative scenarios. Rejected because Sets 1 and 2 have substantial, reviewed hand-written interaction coverage that should not be rewritten merely to simplify bookkeeping.

### 4. Centralize completed-set registration

Keep one ordered completed-set list beside the shared coverage evaluation. Initially it contains Sets 1 and 2. Generic catalog tests assert completeness only for listed sets; all matrices still receive integrity and status checks.

Expose a CLI crosscheck mode that runs the pinned offline crosscheck for exactly this same list. Both `scripts/check.sh` and CI invoke that mode, avoiding independent completed-set lists in local and CI configuration. `verify-set-3-complete` adds Set 3 to the list; `verify-set-4-complete` adds Set 4 only after Set 3 is complete. The list update, regenerated status document, and gate run form the closure commit.

**Alternative considered:** infer completion solely from all entries being `Verified`. Rejected because an explicit closure review, status projection, and snapshot crosscheck should precede the durable regression gate.

### 5. Preserve crosscheck severity and expose warning debt separately

Completed-set gating uses the existing default crosscheck: error-level findings fail, reminder-text differences remain visible warnings. Set 4's current identity finding must be resolved or justified by an official-text normalization before Set 4 enters the completed list.

Run `--strict` as an audit and record the existing warning families in the set workflow's follow-up work. Do not silently allowlist them and do not expand this change into a corpus-wide text-renderer repair.

### 6. Reconcile the location contract while touching `card-catalog`

Replace the obsolete scenario that rejects locations as a future kind with the current kind-specific validation contract. The separate location-gameplay requirement remains authoritative; this is spec reconciliation only, with no runtime change.

### 7. Update agent guidance alongside the tooling contract

Add a `verify-set-complete` skill that computes fresh gaps, checks matrix integrity, runs import and snapshot checks, regenerates status output, and requires the full gate. Update the batch-encoding skill to defer closure to it and the model-promotion skill to require evidence-derived set qualification.

Revise `AGENTS.md` to name the one-set-at-a-time discipline and generic set workflow. Remove the delegation skill's stale trained-agent known-red exception: the 2026-12-29 full gate passed those tests and wasm parity, so future failures must be investigated rather than presumed pre-existing.

## Risks / Trade-offs

- **Rust source extraction rejects or accepts the wrong evidence** → Focused lexer tests plus an all-matrix dry run before enabling assertions; any pre-existing mismatch is reported, not hidden by weakening evidence.
- **A shared completed-set list becomes stale** → Tests and crosscheck consume the same list, and each `verify-set-N-complete` change owns its update and status regeneration.
- **Reading workspace test sources from a library expands its development API** → Keep it separate from runtime registry/evaluator paths, use standard-library filesystem access only, and document that it is authoring/gate infrastructure.
- **Comment stripping exposes old over-claims** → Reclassify or supply real behavior evidence; never delete a test reference merely to make the gate green.
- **Reminder warnings remain after closure** → Their output stays visible and strict-audit findings become explicit follow-up scope rather than being misrepresented as fixed.

## Migration Plan

1. Extract and unify evidence discovery without changing gate behavior; compare its report with the existing CLI report over Sets 1–4.
2. Add comment stripping and generic matrix diagnostics. Dry-run every matrix and reconcile only genuine stale labels or evidence references.
3. Register Sets 1 and 2 as complete, enable their shared snapshot-crosscheck mode, and remove the old Set-1-only duplicate reader/assertion path.
4. Restore the durable scenario requirements and update docs, `AGENTS.md`, and skills. Keep Set 3 as the sole next encoding/closure target.
5. Run the narrow coverage tests, all crosschecks, and `scripts/docker-run.sh ./scripts/check.sh`. Rollback is limited to tooling, tests, and documentation; card mechanics and runtime state are untouched.
