# Design

## Context

Both items are completions, not new families. The charge refusal and its
test landed with `extend-draft-templates-locations` (which documented the
floor drop 89→88 and named the correct pattern); the `EventAtLocation`
render gap was the location-templates agent's handoff note. Charge's
committed encoding is the precedent the oracle needs; the renderer
requirement in the main spec already claims the grammar's covered subset,
so the render arm is implementation, not new contract.

## Decisions

### D1 — One change, two completions, one sitting

Same file surface (`draft_templates.rs` + oracle tests; `grammar_render.rs`
+ its test), same gate, both small. Sequenced strictly after
`extend-draft-templates-modal-effects` (which owns the same files in its
own delegation) to honor the one-writer-per-file rule.

### D2 — The double-grant pattern binds once, grants twice

`Sequence[Select(bind), GrantKeyword(k1, v1), GrantKeyword(k2, v2)]`
mirrors charge's committed encoding exactly — the selection is shared, the
grants are separate effects reading the same binding. The template
matches both orders of the printed keywords (canonicalized by the
collector) and refuses when values don't fill the typed holes.

## Risks / Trade-offs

- The render arm grows the round-trip gate's covered set — intended; the
  gate's minimum-coverage floor only ratchets up.

## Migration Plan

Templates + arm + tests in one sitting; apply rides the next
orchestrator `draft --apply` run.

## Open Questions

- None.
