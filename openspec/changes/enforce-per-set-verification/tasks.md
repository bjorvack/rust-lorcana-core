# Tasks

## 1. Shared evidence discovery

- [ ] 1.1 Extract the CLI and Set-1-test source registry, recursive reader, and function-body extractor into `lorcana-cards::coverage`; include all currently eligible modules and scenario bodies, and prove parity with the existing CLI evidence report over Sets 1–4.
- [ ] 1.2 Add comment-aware evidence matching with unit tests for line/block comments, escaped strings, raw strings, URLs, nested comments, and mixed comment/code mentions; verify with `scripts/docker-run.sh cargo test -p lorcana-cards coverage`.
- [ ] 1.3 Document the shared evidence proxy and its review limits in `docs/testing.md`, dry-run every real matrix without enabling new failures, then run `scripts/docker-run.sh ./scripts/check.sh` before closing this group.

## 2. Generic matrix and completion gates

- [ ] 2.1 Add per-set membership, duplicate-entry, dangling-evidence, and declared-vs-observed diagnostics with synthetic regressions for every new spec scenario; verify the real Sets 1–4 report no unexplained mismatch.
- [ ] 2.2 Add the central completed-set registry with Sets 1–2, replace the Set-1-only completeness assertion and duplicate evidence reader with the generic implementation, and prove a synthetic completed-set regression fails while an in-progress set remains reportable.
- [ ] 2.3 Reconcile the `card-catalog` location-kind scenario with implemented location support, generalize the status/evidence sections of `docs/testing.md` and `docs/set-workflow.md`, run the narrow catalog tests and strict OpenSpec validation through the container, then run `scripts/docker-run.sh ./scripts/check.sh` before closing this group.

## 3. Snapshot closure and status projections

- [ ] 3.1 Add the CLI completed-set crosscheck mode backed by the same registry, wire it into `scripts/check.sh` and CI, and add tests proving Sets 1–2 run while in-progress sets do not; verify the command exits zero locally.
- [ ] 3.2 Run the strict crosscheck audit over Sets 1–4, record the current warning families and Set 4 identity blocker as follow-up scope in `docs/set-expansion-plan.md`, and refresh that plan's stale Set 3/4 pending counts without allowlisting any finding.
- [ ] 3.3 Regenerate the set-status pages and repair `docs/index.md` (Set 2 complete, valid Set 3 link, Set 4 entry); verify `python3 scripts/gen-set-status.py` produces no unexplained diff, then run `scripts/docker-run.sh ./scripts/check.sh` before closing this group.

## 4. Agent workflow guidance

- [x] 4.1 Update `AGENTS.md` to require the generic set workflow and one-set-at-a-time completion (Set 3 before Set 4), and update the encoding skill to hand closure to a new `verify-set-complete` skill; verify every referenced command exists.
- [x] 4.2 Add `.opencode/skills/verify-set-complete/SKILL.md` covering fresh evidence, matrix integrity, import/crosscheck severity, status regeneration, and closure registration; update the model-promotion skill to require evidence-derived set qualification.
- [x] 4.3 Remove the delegation skill's obsolete trained-agent known-red exception and record the fully green 2026-12-29 gate baseline in the appropriate guidance; verify no prompt template still instructs agents to ignore those failures, then run `scripts/docker-run.sh ./scripts/check.sh` before closing this group.

## 5. Integration verification

- [ ] 5.1 Run fresh `gaps` and matrix-integrity reports for Sets 1–4: Sets 1–2 must have no gaps, Set 3 must retain its real outstanding work, and Set 4 must remain queued; confirm no coverage statuses were changed merely to satisfy the new checker.
- [ ] 5.2 Run `scripts/docker-run.sh ./scripts/check.sh` with all tests, strict OpenSpec validation, formatting, Clippy, card/vocabulary checks, and rustdoc green; attach the completed-set crosscheck output and confirm there is no known-red exception.

## Workflow follow-up

- Apply `verify-set-3-complete` only after all Set 3 batches and the location scenario prerequisite are complete; register Set 3 using the shared closure path.
- Apply `verify-set-4-complete` only after Set 3 is closed and Set 4's identity crosscheck finding is resolved.
- Archive this change after review, then confirm the restored scenario requirements appear in the durable specs.
