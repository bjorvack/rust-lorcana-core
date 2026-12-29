---
name: Delegate Implementation
description: >
  Delegate this repo's implementation work to subagents: disjoint file
  scopes, a no-commit rule, the fully green docker gate, model-tier
  choices, and the worktree pattern for bulk
  experiments. Use whenever the user says "delegate this", "spawn agents
  for X", "run these changes in parallel", "hand this to subagents", or you
  are about to launch a subagent on a Lorcana change.
---

# Delegate implementation to subagents

Goal: parallel agent work that the orchestrator can review, gate, and commit
per change — without agents colliding on files, committing half-reviewed
work, or chasing pre-existing failures that are not theirs.

Design invariants that bound every decision:

- Work is split by OpenSpec change. The orchestrator reviews, gates, and
  commits; a subagent never commits, stages, stashes, or rebases.
- Parallel agents get **disjoint file scopes**. Overlap is serialized by
  the orchestrator, never negotiated between agents mid-run.
- Evidence over assertion: an agent's report quotes commands it actually
  ran and output it actually saw (see card-review, "Evidence discipline").

## Environment facts every prompt must carry

- **No host Rust toolchain.** All cargo runs through the dev container:
  `scripts/docker-run.sh <cmd>` (repo bind-mounted at `/work`; see
  `docs/docker.md`). A bare `cargo ...` in an agent prompt is a failed run.
- **Gate command:** `scripts/docker-run.sh ./scripts/check.sh` — openspec
  validate (strict), rustfmt, Clippy `-D warnings`, card `fmt --check`,
  `vocab --check`, all workspace tests, rustdoc `-D warnings`.
- **Fully green baseline:** the complete gate passed on 2026-12-29,
  including `lorcana-nn` `trained_agent` and wasm parity. There is no
  standing known-red exception. Any red is the agent's to fix or report in
  its **Unsure** section; never dismiss a failure as pre-existing without
  reproducing it on the unchanged base and naming that evidence.

## Prompt contract (every subagent prompt, verbatim checklist)

1. Read `AGENTS.md` and `docs/rust-guidelines.md` first, then the change's
   directory under `openspec/changes/<name>/` (proposal + tasks + spec
   deltas) — the tasks list is the worklist, ticked only on green output.
2. The exact file scope: which files it may create/edit, and explicitly
   which neighboring files are another agent's (hands off).
3. The gate command above, the fully green baseline, and the narrow test
   commands for its surface. No failure is exempt by default.
4. **No-commit rule:** do not commit, stage, stash, or reset anything.
   Leave the tree dirty; the orchestrator reviews the diff and commits.
5. Bounded-edit discipline for shared files (coverage matrices, scenario
   files, test files): small anchored `edit`s, never whole-file rewrites
   of files not fully read in this run; verify blast radius after each
   shared-file edit (card-review, "Bounded edits").
6. Report format: files changed, gates run with pasted output, per-card or
   per-task verdicts, and an explicit **Unsure** section (never guess a
   mapping or force a passing test to fill a gap).

## Parallelism rules (orchestrator side)

- **Disjoint scopes, always.** Partition by change/batch and by file: e.g.
  one agent on `cards/<ids>.ron` + its behavior scenarios, another on a
  disjoint `crates/**` primitive. If two changes must touch one file
  (shared test file, coverage matrix), sequence them or give the file to
  exactly one agent and the other a copy-free report-only task.
- **Never `git stash` a running agent's files.** Stashing mid-flight (or
  `git checkout --` on its paths) destroys or strands its work. If the main
  tree must be clean for your own probe, use a separate worktree instead.
- **Never stage broad directory paths while agents run.**
  `git add crates/.../src` sweeps up a sibling agent's in-flight hunks —
  one commit landed that way captured another change's half-finished
  vocabulary fixture. Stage exact file paths, review `git diff --cached`
  before every commit, and split mixed files by filtered hunks
  (`git add -p` / apply a cached patch of only your hunks) instead.
- **One commit per change**, message from the change (`feat(core): ...`,
  `feat(cli): ...`, `feat(cards): ...` with the change name in the body).
  Review the full diff first; run the gate yourself before committing —
  an agent's green gate on a stale tree does not count.

## Worktrees for bulk experiments

Bulk/offline experiments (all-sets probes, import dry runs over many sets)
run in an isolated worktree, never as pollution in the main tree:

- Pattern: the `all-sets-probe` worktree
  (`~/.local/share/opencode/worktree/<id>/all-sets-probe`) carries
  `docker-compose.worktree.yml`: same `lorcana-dev` image, worktree mounted
  at `/work`, its own `lorcana_target` volume, shared cargo registry/git
  caches.
- **The `.git` mount is load-bearing:** a worktree's `.git` is a *file*
  pointing at the main repo's admin dir
  (`<main>/.git/worktrees/<name>`). The compose file therefore also mounts
  the main repo's `.git` at its identical absolute path; without it, git
  inside the container cannot resolve the pointer. Copy that mount shape
  (adjusting the absolute path) for any new experimental worktree.
- Run container commands from the worktree directory with
  `docker compose -f docker-compose.worktree.yml run --rm dev <cmd>`
  (set `HOST_UID`/`HOST_GID` as `scripts/docker-run.sh` does).
- Probe output (reports, dry-run artifacts) lives in the worktree
  (`probe/report.md` is the precedent). Only reviewed, gated changes are
  cherry-picked/committed back to the main tree by the orchestrator.

## Model tiers for subagents

- **Free models** (`opencode/*-free`): short measurement and authoring runs
  — triage counts, draft reports, scenario authoring for named cards,
  status-doc regeneration. Bounded, easily re-run if cut off.
- **Research/triage** (`tensic-project-461/GLM-5.3-Flash`): bounded
  read-only audits, evidence searches, counts, and planning reports. Verify
  its findings before using them as implementation truth.
- **Cheap paid** (`tensic-project-461/GPT-OSS-120B`, Qwen3.8-Flash-Next):
  gate-heavy implementation — new primitives, template extensions, import
  vocabulary — where multi-round compiler-driven fixing is the job.
- **GPT-OSS-120B session-length cap (measured 2026-12-29):** both of its
  long multi-round implementation sessions died with empty responses
  after two continuations. Use it only for short single-shot units
  (~3–4 tool rounds) whose verification is a test, the oracle, or the
  gate; hand longer gate-heavy sessions to Qwen3.8-Flash-Next, and shard
  big edits into one-bounded-edit-per-agent units.
- Free-tier caps can exhaust mid-run, and models have returned empty
  responses on continuation. **Relaunch fresh rather than resume** a stuck
  or exhausted agent: the fresh prompt restates scope, what the previous
  run completed (from its diff, not its prose), and the remaining tasks.
  Check `git status`/diff before relaunching to see what actually landed.

## Orchestrator reconciliation

1. Read each agent's diff yourself (verbatim files, not its summary).
2. Run its narrow tests, then the full gate; no failure is exempt by default.
3. Tick only the tasks the evidence supports; queue unsure items with
   reasons attached (they are handoffs to a stronger model, not failures).
4. Commit per change with exact paths staged; re-check `git status` for
   sibling agents' files before and after.
