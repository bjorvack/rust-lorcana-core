# Design

## Context

Selection, binding and condition semantics are specified in `docs/expression-semantics.md` and proven by the golden matrix. `ConditionExpr` is `All | Any | Not | Predicate` (`values.rs:563`). `TriggeredAbility` has optional `id`, `guard` and `resolution_condition` (`ability.rs:50`). `AbilityId` is required only on activated abilities. `CardDefinition.text` is a single string (`schema.rs:545`).

## Goals / Non-Goals

**Goals:**
- Shorter, more reviewable card data with identical loaded semantics.
- Make ownership words visible by name in card files.
- Every ability individually addressable by name in tests, grants and diagnostics.

**Non-Goals:**
- Changing any resolved game behavior or any rules interpretation.
- Parsing `text`; reminder text is generated from typed data only.

## Decisions

1. **Named selectors are sugar resolved at load time.** The loader expands them to `CardQuery`, so the engine and golden matrix are untouched. A closed enum of selectors; anything else stays an explicit `CardQuery`. Alternative: YAML-style anchors/includes; rejected, RON has none and a macro layer is a second language.
2. **Inline selection for single-target effects.** The effect field accepts `Select(selection)` directly, which already exists for damage. The loader treats it as an implicit single-use binding. `bind` stays for multi-step reuse (looked, taken, chosen-play).
3. **One `condition` with `ConditionTiming`.** `Intervening` evaluates the same condition at queue and at resolution (the CR intervening-if reading). On current data all 8 abilities with both fields carry identical expressions (Mulan – Imperial Soldier only differs in field order), so every one migrates to `Intervening`. Any future card with different expressions is listed in the migration report and either map to two explicit conditions or are reviewed. Alternative: keep both fields and add lint for duplicates; rejected, drift stays possible.
4. **Ability `name` is required; `id` is derived from it** (slug) unless set explicitly, preserving existing grant references (`you_got_a_problem`). Keyword abilities use keyword names.
5. **Per-ability `text`; keyword reminder text generated.** `CardDefinition.text` is replaced by per-ability text, and a `rules_text()` view assembles the full card text for display. The display text remains audit data; the audit from `fix-card-data-text-fidelity` reads the assembled view.
6. **Schema version 2 with explicit migration** per the existing additive-evolution requirement. The migrator is a CLI command that deserialises v1, rewrites to v2 types, and fails unless the loaded semantic registry is equal after expansion.

7. **Multiple triggers on one ability.** `TriggerExpr` has no alternative form today, so "when you play this character and whenever he quests" is encoded as two abilities with duplicated effects. `triggers: Vec<TriggerExpr>` keeps each occurrence an independent trigger opportunity (existing requirement "Alternative triggers are independent") while letting one named ability own both. The usage policy applies per ability, matching the printed single ability.
8. **Sing derived from song kind.** Every song can be sung under the singing rules mapped in `docs/rules-map.md` (confirm the exact CR section during implementation), so the loader adds the Sing option for `song: true`; an explicit Sing option becomes a validation error. Non-Sing play options stay explicit.

9. **Engine-synthesised keyword abilities.** `is_support_trigger` (`expression/keyword.rs:145`) recognises the synthesised Support ability by structural equality, including `id: None` and absent guard/resolution fields. Required names and the merged `condition` field change that shape, so Support detection must switch to an explicit marker (e.g. an `origin: Keyword(Support)` field) instead of structural equality.
10. **Unencoded placeholders instead of absent abilities.** `AbilityExpr::Unencoded { name, kind, text }` and `EffectExpr::Unencoded { text }` hold the ability name and kind (triggered, activated, static, replacement) declared by the research source. Behaviour:
    - The loader accepts placeholders, so a set that is still being encoded can be loaded and tested.
    - Validation reports every placeholder with a stable `unencoded-ability` diagnostic naming the card and ability. `lorcana-cli validate` lists them and exits non-zero with `--strict`; the completeness gate uses strict mode for completed sets.
    - Game setup rejects a deck containing any definition with a placeholder, with a typed error naming the card and ability. The engine never receives a placeholder, so it can't turn into a silent no-op (design invariant 7).
    - Replacing a placeholder requires an encoded ability with the same `name`, so the mapping from printed ability to encoding stays checkable.
    Alternative: keep relying on the printed-text audit from `fix-card-data-text-fidelity`. Rejected as the primary mechanism because it infers structure from display text; it stays as an independent cross-check in tests.

## Risks / Trade-offs

- Large mechanical diff; mitigated by doing it after formatting and by the equality gate.
- Intervening-vs-two-conditions mapping could hide a deliberate difference. Mitigated by the per-card migration report reviewed against official text.
- Two schema versions coexist briefly; the loader rejects v1 once the migration lands (no dual support).
