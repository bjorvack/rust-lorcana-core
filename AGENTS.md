# AGENTS.md

Start with [`docs/index.md`](docs/index.md). It is the canonical design record and links every design decision.

## Required reading by task

- Any schema, effect, cost, timing, or engine work: read [`docs/design-overview.md`](docs/design-overview.md), [`docs/card-schema.md`](docs/card-schema.md), [`docs/expression-semantics.md`](docs/expression-semantics.md), [`docs/costs-and-payments.md`](docs/costs-and-payments.md), and [`docs/engine-model.md`](docs/engine-model.md).
- Writing or reviewing any Rust code: read [`docs/rust-guidelines.md`](docs/rust-guidelines.md).
- Rules questions: read [`docs/rules-map.md`](docs/rules-map.md) and the linked official sections before coding a workaround.
- Adding card content: read [`docs/set-workflow.md`](docs/set-workflow.md), [`docs/card-schema.md`](docs/card-schema.md), and the target set's coverage/status files. For Set 1, also read [`docs/set-01-scope.md`](docs/set-01-scope.md).
- Changing test or quality tooling: read [`docs/testing.md`](docs/testing.md).

## Design invariants

1. **Current rules win.** The baseline is Comprehensive Rules 2.3.0 and current official card text/errata. Older set notes are evidence, not automatic truth.
2. **One set at a time.** Finish the current set before encoding or closing the next. Sets 1–2 are complete; Set 3 is the current target and Set 4 remains queued. Later-set runtime mechanics require an owning OpenSpec change, not implementation merely because the model can describe them.
3. **Cards are data.** The engine must never branch on a card ID to implement one card’s behavior. Add a general effect primitive instead.
4. **No runtime text parsing.** Card `text` is display/reference data; behavior comes from typed AST fields.
5. **Use typed identities and references.** Stable card identity, in-play object lifetime, ability/effect lifetime, and event provenance must remain distinct.
6. **Keep the engine deterministic and headless.** UI, networking, and AI must layer on top of the core API.
7. **Fail loudly on unsupported behavior.** Do not silently reduce an ability to a no-op.

## Set verification

- Treat the coverage matrix as a claim to revalidate, not as proof by itself. Measure the target set with `scripts/docker-run.sh cargo run -q -p lorcana-cli -- gaps --set N`; a completed set has zero `Pending` and zero `Encoded` cards under fresh evidence.
- Before closing a set, run `import-set --set N --check` and the offline `crosscheck --set N`. Error-level snapshot drift blocks closure. Reminder-text findings remain warnings unless `--strict` is explicitly requested; record them rather than silently allowlisting them.
- Regenerate `docs/set-N-status.md`, confirm all batch changes are complete, and use the `verify-set-complete` skill. Set 3 must close before Set 4 work begins.
- Until `enforce-per-set-verification` lands, only Set 1's matrix has full membership/status enforcement in the ordinary test gate. For Sets 2–4, explicitly inspect fresh evidence and dangling references; do not claim `cargo test` already validates their matrices.

## Documentation discipline

- Update the relevant design document whenever schema, timing, cost, state, or test behavior changes.
- Do not copy large rules text into the repo. Summarize the meaning and link the official source.
- Prefer links to official rules and set notes over third-party wikis.

## Code intelligence (CodeGraph)

A CodeGraph MCP server (`codegraph_search`, `codegraph_context`, `codegraph_callers`, `codegraph_callees`, `codegraph_impact`, `codegraph_node`, `codegraph_files`, `codegraph_status`) indexes this workspace. For structural questions — where a symbol is defined, what calls it, what a change would break — query the graph first instead of grepping; results come from a full AST parse. The index lives in the git-ignored `.codegraph/` directory and is per-machine: if the server reports "not initialized", rebuild it with `codegraph init` (see [CodeGraph](https://github.com/Cleboost/codegraph-rs)).

## Quality gates

Before finishing work, run:

```bash
./scripts/check.sh
```

This machine has no Rust toolchain; run all cargo commands through the dev container instead: `scripts/docker-run.sh ./scripts/check.sh` (see [`docs/docker.md`](docs/docker.md)).

That must pass:

- `openspec validate --all --strict --no-interactive`
- `rustfmt`
- Clippy with warnings denied
- card formatting and trainable-vocabulary checks
- all workspace tests
- rustdoc build with warnings denied

Add or update tests for changed behavior and bug fixes. When a bug is found, always capture it with a regression test; where practical, write the failing test before the fix. A bug fix without a regression test is incomplete. Follow the review checklist in [`docs/rust-guidelines.md`](docs/rust-guidelines.md).

## Build artifacts

`target/` is not self-cleaning: macOS incremental builds accumulate one `target/debug/build/<crate>/<hash>/out` generation per rebuild, and stale generations are never pruned. The dev profile keeps these small (`debug = "line-tables-only"`), but if `target/` grows large, run `cargo clean` and rebuild. See the dev profile note in [`docs/testing.md`](docs/testing.md).
