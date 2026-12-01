# The First Chapter scope

This document defines the initial implementation scope and roadmap for Set 1.

## Set inventory

The First Chapter contains:

- **204 base gameplay cards**
- **12 Enchanted alternate-art printings**, requiring no additional gameplay logic
- **149 characters**
- **35 actions**, including **12 songs**
- **20 items**
- Nine keywords: **Bodyguard, Challenger, Evasive, Reckless, Rush, Shift, Singer, Support, Ward**

This inventory was derived from the [Lorcast Set 1 API](https://api.lorcast.com/v0/sets/1/cards) for research and cross-checked against the official card gallery and current rules baseline. Lorcast is not authoritative; official cards and rules are.

## Initial runtime scope

The first engine milestone supports:

- two-player games,
- characters, actions, songs, and items,
- inking,
- playing cards from hand,
- activated abilities,
- questing,
- challenging,
- basic effects,
- triggered abilities,
- static modifiers,
- the bag,
- game-state checks,
- durations,
- the nine Set 1 keywords,
- Shift stacks,
- singing.

It does not support:

- locations,
- multiplayer,
- teams,
- later-set keywords,
- multi-ink cards,
- ink-drop counters,
- Boost,
- Sing Together,
- UI,
- networking,
- AI.

See [`future-compatibility.md`](future-compatibility.md) for required model constraints.

## Milestone 1: Foundation and vertical slice

Build:

1. Workspace and crates.
2. Versioned RON schema and loader.
3. Structural and semantic validation.
4. Setup, Ready/Set/Draw, main phase, and end-of-turn processing.
5. Inking, playing cards, questing, challenging, and activated abilities.
6. Basic effect interpreter, choices, event log, bag, and game-state checks.
7. Temporary and continuous modifiers.
8. Representative definitions covering:
   - vanilla character,
   - chosen damage,
   - song and singing,
   - played trigger and temporary modifier,
   - exert-activated ability,
   - Shift and dynamic static lore,
   - actual amount removed driving card draw.

### Milestone 1 definition of done

- A deterministic integration scenario exercises playing, questing, challenging, an action, and triggered-effect resolution.
- Every included RON file validates.
- Invalid RON and invalid effect references have regression tests.
- Adding an existing effect pattern to a card requires no Rust change.
- No engine code matches on a card ID.
- Architecture, authoring guide, supported-rules matrix, and explicit unsupported scope are documented.

## Milestone 2: Complete Set 1 rules kernel

Add:

- all nine First Chapter keywords;
- full Shift state and stack behavior;
- Singer and song alternate costs;
- Bodyguard, Evasive, and challenge limiters;
- Reckless end-turn restrictions;
- floating triggers such as Steal from the Rich;
- multi-step zone manipulation and ordering choices;
- payment modifiers versus printed costs;
- self-replacement effects;
- last-known information and simultaneous leave-play behavior.

Representative regression scenarios should include:

- Dr. Facilier with Friends on the Other Side,
- Stitch – Rock Star with Lantern,
- Cheshire Cat and Marshmallow challenge timing,
- Shift preserving state and damage,
- Belle’s additional ink action,
- A Whole New World deck-exhaustion behavior.

## Milestone 3: Encode all 204 cards

Work in behavior families, testing each batch immediately:

1. Vanilla cards and simple stat modifiers.
2. Damage, healing, draw, discard, banish, ready, and exert.
3. Triggered and activated abilities.
4. Static and conditional abilities.
5. Deck inspection, reveal, ordering, and zone movement.
6. Free play, floating triggers, dynamic amounts, and replacements.

Maintain a card-coverage matrix with rule references, behavior families, and test coverage.

## Milestone 4: Catalog hardening

- Verify all 204 definitions against official English card text.
- Link the 12 Enchanted printings to existing gameplay definitions.
- Add replay determinism and game-state invariant tests.
- Report any untested non-vanilla ability.
- Run formatting, all tests, and warning-free Clippy.

## Card-content rules

- Use current official English card text.
- Do not invent a normalized interpretation where official printings or errata differ.
- If Set 1 wording and later reprint wording differ, record the interpretation explicitly before encoding.
- Prefer one file per base gameplay card.
- Do not create separate gameplay definitions for Enchanted alternate arts.
- Card files must be in the canonical layout produced by
  `lorcana-cli fmt` (the `fmt --check` gate enforces it). `fmt` only rewrites
  top-level `cards/*.ron`; `cards/sets/set-1.ron`, `set-1-coverage.ron`, and
  `set-1-drafts.ron` stay hand-formatted because they carry comments and
  provenance the formatter would drop, and test fixtures are never touched.
- Display-text fidelity is audited by
  `crates/lorcana-cards/tests/card_text_fidelity.rs` over
  `CardDefinition::rules_text()`: a hard ability-name
  count check (every ALL-CAPS printed ability name needs at least one
  encoded ability or effect) and an advisory word-to-field audit
  (`opposing`, `may`, `up to`, `your`, `another`/`other`) over
  reminder-stripped text. An audit hit is resolved by fixing the data or by
  recording a non-empty `interpretation` in `cards/sets/set-1-coverage.ron` —
  the interpretation doubles as the audit allowlist, so every exception
  carries a reason.

The catalog scaffold (`cards/` with the `set-1.ron` manifest and one file per
base gameplay card, plus the machine-checked coverage matrix at
`cards/sets/set-1-coverage.ron`) is generated from the Lorcast Set 1 API and
LorcanaJSON (official app data) by `scripts/generate-set-one-catalog.py` and
verified by `crates/lorcana-cards/tests/set_one_catalog.rs`. Generated
statistics, printings, and text are research data until the official-text
review (task 5.2). The script emits typed keyword instances (the nine Set 1
keywords with their printed values), song play options, and the manual-encoding worklist
`cards/sets/set-1-triage.md` (typed abilities, effects, clarifications, and
errata per card). High-confidence typed clauses can be auto-applied by
`scripts/apply-set-one-drafts.py`; unsupported or ambiguous abilities still
require hand encoding in behavior-family batches.

The encoding workflow is tool-assisted but human-gated:

- The worklist marks machine-drafted RON snippets for templatable ability
  and effect text as `draft:`. A regression test parses every draft block
  through the real effect and ability types, so a draft that no longer
  matches the schema fails CI. `Pending` → `Authored` means the typed
  mechanics data is present; `Authored` → `Encoded` still requires verified
  official text, linked behavior tests, and completion review (task 5.2).
- `lorcana-cli` is the development entry point: `show` inspects one
  definition, `triage` lists outstanding cards by behavior family,
  `gaps` reports unencoded or untested cards, and `primitives` prints the
  effect, trigger, cost, and play-option vocabulary as example RON
  generated from typed sample values.
- Text-pattern matching exists only in offline tooling; the engine never
  parses card text at runtime.

Templates are wording-keyed and set-agnostic: they match normalized
mechanics text, never set-specific data, so a template written for Set 1
carries into later sets unchanged (later sets reuse the same effect
wording and add keywords additively). Template extension is
coverage-driven — the generator reports unmatched text clusters — and
each template keeps an example fixture so it stays tested even when no
current card matches it.

The generation write model is append-only: once a card file exists, the
generator may add missing printing entries but never rewrites the
definition. Reviewed mechanics and recorded interpretations are
immutable; later-set reprints become additional printings and errata
create revision definitions instead of silently merging text. Cards of
unsupported kinds (locations) and cards using unimplemented vocabulary
(unknown keywords) are excluded from generation and reported, never
drafted. Multi-set parameterization of the generator is deferred until a
second set is encoded; the append-only rule is honored by construction
from the start.

## Set 1 golden cases

The first card-content batch should prove the AST on Set 1 examples such as:

| Card | Pattern |
| --- | --- |
| Rapunzel – Gifted with Healing | Actual damage removed drives draw |
| Ursula – Power Hungry | Actual lore lost and zero floor |
| Ariel – Spectacular Singer | “The rest” and deck ordering |
| Hades – King of Olympus | Shift plus dynamic lore |
| Stitch – Rock Star | Payment modifiers versus printed cost |
| Cheshire Cat – Not All There | Compound challenge trigger |
| Steal from the Rich | Floating trigger |
| Be Prepared | Simultaneous leave-play behavior |
| Moana – Of Motunui | Printing/version-sensitive interpretation |
| A Whole New World | Deck exhaustion and player-part effects |

## Completion criteria for Set 1

Set 1 is complete when:

- every base gameplay card is configured;
- every non-vanilla ability has at least one behavior test;
- every keyword has interaction tests;
- the supported-rules matrix has no unexplained gaps;
- all validation and replay tests pass;
- the full quality gate passes.
