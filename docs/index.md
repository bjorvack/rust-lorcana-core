# rust-lorcana-core design documentation

This is the canonical design record for a configuration-driven Disney Lorcana engine. The implementation starts with The First Chapter, but the data model is deliberately kept compatible with later official mechanics.

## Baseline

The engine follows:

- [Comprehensive Rules 2.3.0](https://files.disneylorcana.com/CRUpdate_EN_Oct-2026.pdf)
- Current official English card text and errata
- The First Chapter as the initial implementation set

The First Chapter set notes remain useful for original timing clarifications, but later rules revisions and card reprints can supersede them. Every implementation decision should be checked against current rules before being encoded.

## Reading order

| Document | Purpose |
| --- | --- |
| [`design-overview.md`](design-overview.md) | Goals, architecture, invariants, and high-level flow |
| [`rules-map.md`](rules-map.md) | Official rules sections mapped to engine concepts |
| [`rules-conformance-2-3-0.md`](rules-conformance-2-3-0.md) | Conformance record for the CR 2.3.0 baseline: verdicts, follow-ups, open items |
| [`card-schema.md`](card-schema.md) | RON card configuration, identity, and validation |
| [`expression-semantics.md`](expression-semantics.md) | Choices, references, values, triggers, durations, and outcomes |
| [`golden-expression-matrix.md`](golden-expression-matrix.md) | Twelve-case proof of the expression vocabulary against high-risk official interactions |
| [`costs-and-payments.md`](costs-and-payments.md) | Cost algebra, alternate costs, free play, and payment planning |
| [`engine-model.md`](engine-model.md) | Runtime state, resolution, events, zones, stacks, and state checks |
| [`set-workflow.md`](set-workflow.md) | New-set workflow: pinned snapshots, import, encoding, and verification |
| [`set-01-scope.md`](set-01-scope.md) | First Chapter inventory and implementation roadmap |
| [`future-compatibility.md`](future-compatibility.md) | Later-set constraints without premature implementation |
| [`testing.md`](testing.md) | Required tests, fixtures, linters, and CI |
| [`docker.md`](docker.md) | Containerized development environment: image contents, caches, and usage |
| [`ai-arena.md`](ai-arena.md) | The AI arena and training foundation: legality snapshots, episodes, telemetry, benchmark record, training stack, gate record, and the compute fleet |
| [`rust-guidelines.md`](rust-guidelines.md) | Rust engineering guidelines: types, errors, determinism, lints, and the review checklist |
| [`references.md`](references.md) | Official and research sources |

## Set encoding status

Living status pages regenerated from the coverage matrices by `scripts/gen-set-status.py`:

- [`set-1-status.md`](set-1-status.md) — The First Chapter (complete, 204/204 Verified)
- [`set-2-status.md`](set-2-status.md) — Rise of the Floodborn (complete, 204/204 Verified)
- [`set-3-status.md`](set-3-status.md) — Into the Inklands (current target, in progress — 92 Pending + 1 Encoded outstanding)
- [`set-4-status.md`](set-4-status.md) — Ursula's Return (imported and queued — 102 Pending)

## Core architectural commitments

1. Cards are configured data; Rust implements general rules and effect primitives.
2. The engine never branches on a specific card ID to create card-specific behavior.
3. Card rules text is display/reference data, not a runtime parser input.
4. Behavior is deterministic and headless.
5. Unsupported mechanics fail loudly rather than silently becoming no-ops.
6. Selections, references, values, triggers, durations, events, and costs have explicit typed semantics.

## Immediate next design deliverable

The [golden expression matrix](golden-expression-matrix.md) completes this deliverable: it proves the proposed AST and runtime model can express the highest-risk card interactions without card-specific Rust code, with expression sketches, event traces, expected outcomes, and official references for cases such as Support-derived target eligibility, actual damage removed, “the rest”, cost-produced references, nested play, partial replacement, and once-per-resolution behavior. Dependent runtime changes must implement against it and extend it when new high-risk interactions appear.

## Project layout

```text
docs/                 Canonical design documentation
crates/lorcana-core   Deterministic rules engine and schema types
crates/lorcana-cards  Card loading, registry, and validation
crates/lorcana-arena  Seeded episodes, enumeration, agent boundary, telemetry
crates/lorcana-encoding  Vocabulary and decision-record feature encoding (wasm-clean)
crates/lorcana-nn     burn play model, PPO trainer, eval gates (burn only here)
crates/lorcana-cli    Development CLI (vocab generation and card tooling)
crates/lorcana-wasm   Engine + legality + arena facade compiled to wasm
cards/                Flat RON card definitions (filename = definition ID); set manifests under cards/sets/
fixtures/             Format snapshots (formats/) and generated vocabulary (vocab/)
scripts/              Local quality gates
docker/               Container entrypoint for the dev image (Dockerfile, docker-compose.yml)
```

## Legal note

This is an unofficial fan/engineering project and is not affiliated with or endorsed by Disney, Ravensburger, or any official Lorcana organization.
