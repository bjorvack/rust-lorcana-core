# Future compatibility

The project implements Set 1 first, but foundational assumptions must not block later official mechanics. This document records those constraints without asking for premature implementation.

## General rule

Adding a later mechanic should extend the vocabulary or runtime capabilities. It should not require rewriting identity, zone, stack, effect, payment, or trigger fundamentals.

## Multiple inks

Use an ink collection:

```ron
inks: [Steel]
inks: [Amber, Ruby]
```

Requirements:

- at least one ink;
- no duplicate inks;
- set-based comparisons;
- distinct counting where effects ask for “different ink types”;
- deck legality requires every card ink to be included in the deck’s selected inks.

The official dual-ink rules are described in the [Dual-Ink Cards announcement](https://disneylorcana.com/en/news/2025/02/2025-2-10_dual-ink/).

Deck construction should be a separate policy, not scattered checks:

```text
FormatRules
├── minimum deck size
├── maximum copies per full name
├── maximum distinct inks
└── card-specific deck-building modifiers
```

## Dual-named characters

A dual-named character is one card, one target, and one stack.

Use:

```ron
name: "Sulley & Boo",
also_named: ["Sulley", "Boo"],
```

Requirements:

- match by `name` plus `also_named`;
- do not parse `&`;
- preserve special cases such as Chip ’n’ Dale;
- distinguish printed-name matching from any-name matching;
- derive full name from printed name plus version;
- keep deck-copy limits based on full name.

The official [Attack of the Vine set notes](https://disneylorcana.com/en/news/2026/07/disney-lorcana-tcg-set-release-notes-attack-of-the-vine/) confirm that dual-named characters still count as one character.

## Generalized Shift

Do not encode Shift as `Shift(u8)`.

Conceptual model:

```text
ShiftAbility
├── cost: CostExpr
├── target_requirement: ShiftTargetRequirement
└── additional_behavior
```

Later requirements include:

- ink costs,
- discard costs,
- classification shift,
- universal shift,
- duo shift,
- combo shift,
- temporary shift,
- potato shift,
- combined Shift variants fulfilling all their conditions together (CR 8.10.9),
- shift onto non-characters,
- effects that override valid shift targets.

See [`costs-and-payments.md`](costs-and-payments.md#shift).

## General card stacks

A Shift stack must become a general stack model.

Requirements:

- ordered entries;
- top card supplies current characteristics;
- cards underneath retain identity but not rules text;
- entries may be faceup or facedown;
- Duo Shift can start with two underlying characters;
- a dual-named character counts as only one character for Duo Shift;
- stack movement is atomic by default;
- effects may later extract a specific card;
- Temporary Shift can remove one card from the middle;
- cards underneath become visible and gain destination state when the stack moves.

See [`engine-model.md`](engine-model.md#stacks).

## Boost

Boost is an official keyword (CR 2.3.0 §8.4) that no implemented set uses yet. Its cards must slot into the existing model without new fundamentals:

- Boost N {I} puts the top card of the deck facedown under the card, once per turn, at any time the player could use an activated ability (CR 8.4.1). The keyword represents a sequential effect with a specified duration — not an activated-ability instance and not a bag trigger.
- No player may look at the facedown card, including its owner (CR 8.4.2).
- A card under another card is not in play, and putting it there with Boost does not count as playing that card (CR 8.4.3) — so play triggers and play-option recording must not fire for it.
- Prerequisites from the card-stacks model above: an evaluated cards-under reference (the parsed `CardsUnder` reference is rejected as unsupported today) and stack-position/visibility query constraints.

The official Boost rules are in the [Comprehensive Rules 2.3.0](https://lorcana.gg/rules/comprehensive-rules/#r-8-4).

## Effects

The effect vocabulary should be extensible enough for later mechanics:

| Future behavior | Architectural consequence |
| --- | --- |
| Modal “choose one” or “choose both” | Explicit modal effects |
| Once-per-turn abilities | Usage limits attach to ability instances and check successful resolution |
| Delayed/floating triggers | Triggers exist independent of a card remaining in play |
| General replacement effects | Event-rewrite pipeline with partial scope |
| Damage that ignores Resist | Damage-event context and modifier eligibility |
| Playing from discard/deck | Play commands cannot assume hand origin |
| Sing Together | Multi-character alternate payments and teammates |
| Mandatory quest/challenge | General end-turn requirements, not Reckless-only flags |
| Cards beneath cards | Queries need stack-position and visibility constraints |
| Deck-building abilities | Some abilities function outside the game entirely |

## Deck-building rule modifiers

CR 1.10.1.3: "Some cards have abilities that adjust deck construction rules.
These abilities function outside of the game but apply only if that card
could be included in the deck in the first place." Three official cards fix
the shape:

- **Microbots** (set 6): "You may have any number of cards named Microbots
  in your deck." — a copy-limit override targeting the card's own full name.
- **Christopher Robin – Hunny Sage** (set 13): "You can have other Hunny
  characters in your deck regardless of ink type." — a classification-filtered
  ink exemption; the CR's example notes the card itself can only be included
  in an Amethyst/Sapphire deck, so its own ink check applies unmodified.
- **Donald Duck – Flustered Sorcerer** (set 7): "Opponents need 25 lore to
  win the game." — an in-play, player-scoped modification of the CR 1.8.1.1
  lore threshold, not a deck-construction rule.

The deck-construction forms are implemented in
`crates/lorcana-cards/src/legality.rs` as typed `DeckModification`s
(`CopyLimitOverride`, `InkExemption`) held in
`FormatRules::card_modifications`, keyed by the adjusting definition.
Application is a bounded fixed-point honoring the CR seed rule — an
adjustment applies only while its card is in the deck and passes every check
its own adjustments do not relax (a self copy-limit override relaxes the
copy-count seed; the ink seed always applies) — and reports
`rule-modifier-cycle` instead of looping when a chain does not converge.
None of the three cards are in Set 1 or Set 2, so the shipped modifier list
is empty; tests exercise the pipeline with synthetic definitions.

Later work, deliberately not built yet:

- **Definition-authored modifiers**: when the first real modification card
  is encoded, `CardDefinition` gains an additive `deck_modifications` field
  and `FormatRules` collects from definitions instead of the external map.
- **In-play scope** (Donald): the lore threshold becomes per-player state
  derived from active rule modifiers via the existing `add_rule_modifier`
  machinery; whether the threshold reverts when the source leaves play must
  be verified against current CR/official rulings at implementation time.
- **Cross-definition copy grouping**: errata siblings sharing one full name
  already group correctly (limits key on `full_name()`), but such
  definitions are not yet expressible through registry validation
  (`expected_id` requires the plain full-name slug); the legality side
  needs no change when they land.

## Locations

Locations are implemented (openspec change `add-location-cards`, CR 4.6.8
and CR 4.7): the `Location` kind carries move cost, willpower, and lore;
damage tracks against willpower and banishes at it; characters record
their location relation and lose it when either object leaves play; and
the move turn action pays the location's move cost through the payment
planner. Locations are not shoehorned into the character model.

Still open for location cards, and each failing loudly rather than
degrading:

- granted or location-only ability wordings that need vocabulary beyond
  the relation (activated abilities granted to characters, cards under a
  location, ink-drop generation, once-per-turn receipts),
- alternate and free move costs,
- multiplayer.

## Multiplayer

The initial runtime supports two players, but state should use:

- ordered `PlayerId`s,
- active-player cursor,
- turn-order-based bag passing,
- teammates only when multiplayer is implemented.

Do not assume “the other player is the only opponent.”

## Counters

Official counters include damage and ink drops. The model should distinguish:

- counter type,
- placement zone,
- visibility,
- removal or movement,
- whether removal counts as paying ink.

For example, removing an ink drop to pay an ink cost is not the same as removing two ink drops as a Shift cost.

## Printings and errata

Separate gameplay definitions from physical printings. A printing is
authored as a `PrintingEntry` in its set's printings file; the set number
joins from the set manifest the file is named after:

```text
CardDefinitionId
PrintingEntry (in cards/sets/set-N-printings.ron)
├── definition reference
├── collector number
├── language
├── rarity
└── (joined) set, from the set manifest
```

A reprint usually shares a gameplay definition, but errata can create a new definition. Full name, not definition ID, controls deck-copy limits.

When older Set 1 text and later reprint wording differ, record the authoritative interpretation explicitly instead of silently merging them.

## Rules versions

The baseline is current Comprehensive Rules 2.3.0 and current official card text. Older set notes can be useful research evidence, but they are not automatically current truth.

For example, free-play and Shift behavior changed with Comprehensive Rules 2.0. Older release-note answers must be checked against the current rules before becoming regression expectations.

## Later-set keyword extensibility

Keywords should be typed instances, not strings parsed from text. New keywords can be added without changing the fundamental ability model.

Keyword effects may need hooks into:

- selection,
- challenge legality,
- damage calculation,
- end-turn requirements,
- readying,
- singing,
- target choice,
- play permission,
- deck construction.

These hooks should be explicit rule modifiers, not card-specific branches.
