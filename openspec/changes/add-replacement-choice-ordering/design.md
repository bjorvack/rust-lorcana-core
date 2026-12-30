# Design

## Context

The rewrite seam today: proposed events carry `ProposedEventFacts`;
applicable rewrites are collected and applied one per pass in a fixed
order (victim-own first, then definition id — the round-3 era decision,
recorded as a tracked limitation at `docs/engine-model.md:740-745` with
the CR 6.5.3 citation). The main spec's replacements requirement already
claims affected-player choice and no duplicate stacking; only the two
happy-path scenarios existed, which is how the implementation gap survived
review. This change sharpens the requirement's scenarios and implements
them. The SN10 Rapunzel – Ready for Adventure ruling is the canonical
case: two instances of one replacement on one event, the player chooses,
the other ceases.

## Goals / Non-Goals

- Goals: choice among applicants (distinct effects and duplicate
  instances), duplicates cease without side effects, self-replacement
  first unchanged, scriptable + loud-when-unscripted choices.
- Non-Goals: no change to what makes a replacement applicable; no new
  replacement kinds; no change to node-scoped partial replacement; no
  rework of the damage-rewrite collection order for the single-applicant
  case (it stays deterministic).

## Decisions

### D1 — The choice happens per rewrite pass, at the affected player

When the applicant set for a proposed event has more than one entry, the
machine offers a typed choice to the event's affected player (the same
chooser machinery scenarios already script). The chosen rewrite applies;
the remaining applicants re-evaluate against the rewritten event — an
applicant whose expectation no longer matches silently drops (CR 6.5.7.2
semantics: replacements apply to the event as it now exists), and
duplicate instances of the same effect cease rather than re-offer.

### D2 — Duplicates cease, receipts untouched

A ceasing duplicate instance is removed from the applicant set without
consuming receipts, recording history, or emitting events — "ceases to
exist" (CR 6.5.8) means it never applied. This matters for
receipt-counting replacements (once-per-turn-style) where a phantom
application would corrupt later gating.

### D3 — Single-applicant stays silent

One applicable rewrite applies without a choice — the common case keeps
its current latency and determinism, and no existing committed scenario
gains a choice step. Only the multi-applicant path introduces the
interaction, which is why this can land without touching the set-2
scenarios except the new Rapunzel regression.

### D4 — Order memory is the choice, not a sort key

The fixed victim-own-then-id order remains only as the *presentation*
order of the choice (stable, deterministic prompt). The applied order is
whatever the player chose; tests assert the chosen outcome, not a sorted
one.

## Risks / Trade-offs

- Combinatorial offering when many replacements stack on one event —
  bounded in practice (Lorcana replacement density is low; the SN10 case
  is two instances); no optimization until a real corpus case needs it.
- Scenario scripts gain a choice kind — the runner's closed-format rule
  means the mode/choice operation must exist before the regression
  scenario lands; the engine choice machinery is the same one modal
  effects already script.

## Migration Plan

Land semantics + tests in one change; the committed corpus gains exactly
one new scenario (Rapunzel). `docs/engine-model.md`'s tracked-limitation
note flips to implemented with citations. No fixture or vocab impact
expected (no new EffectExpr variants — the seam is in the machine).

## Open Questions

- Whether the choice prompt needs an explicit "in which order" shape for
  3+ applicants or pairwise selection suffices — resolved at
  implementation against the existing choice types; CR 6.5.3's
  "first, then others in turn order" phrasing suggests sequential
  selection is the faithful reading.
