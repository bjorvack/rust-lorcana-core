# Golden expression matrix

This document proves the [expression vocabulary](expression-semantics.md) against the highest-risk official card interactions. It is the acceptance gate described in [testing.md](testing.md#8-golden-expression-matrix): runtime behavior must not be expanded past the expression proof until every case below can be expressed with the shared vocabulary. If a case would require a runtime branch on a card identifier, the vocabulary is insufficient and a general primitive must be extended first.

The rules baseline is [Comprehensive Rules 2.3.0](https://lorcana.gg/rules/comprehensive-rules/) (October 2026) plus current official English card text and errata. Card texts are quoted from the [official card gallery](https://cards.disneylorcana.com/en-US/) or official set release notes; only the short ability text relevant to the case is quoted. Rules meaning is summarized here; the linked official sections govern.

## Case format

Every case records the same seven fields:

| Field | Content |
| --- | --- |
| Official text | Current official English text of the card or keyword |
| Rules meaning | What the official rules require, with rule references |
| Expression sketch | A typed sketch using only the shared vocabulary |
| Resolution/event trace | The ordered decisions, effects, bindings, and events |
| Expected result | The observable outcome a correct engine must produce |
| Official reference | Current CR sections and official sources |
| Regression scenario | The future test, with bindings and observable assertions |

Trace notation: `Decision:` is a player choice, `Effect:` is a resolving clause, `Event:` is a recorded event, `Binding:` is a named binding written into resolution context, and `Check:` is a game-state check or rule test.

## Shared timing and binding model

The cases share one timing model and one binding discipline. Sketches below rely only on these conventions plus the vocabulary in [expression-semantics.md](expression-semantics.md).

### When values are evaluated

| Evaluation time | Applies to | Golden cases |
| --- | --- | --- |
| Queue time | Trigger conditions with `AtTrigger` or `Intervening` timing: is the ability allowed to trigger at all | Port Authority (receipt is *not* checked here) |
| Choice time | Selection legality and eligibility from current state | Support target, I2I singer set, Thomas O'Malley reveals |
| Resolution time | Conditions with `AtResolution` or `Intervening` timing, plus triggered and activated effect values, calculated once and stored | Support amount, Rapunzel draw count, Ursula lore lost |
| Continuous | Static-ability modifiers, recalculated while active | Not exercised by a golden case; see [expression-semantics.md](expression-semantics.md#current-resolved-once-continuous-and-historical-values) |
| Historical | Event queries over recorded provenance | Intense Research ink-drop payment, I2I singer count |

A triggered or activated effect resolves its values once ([CR 6.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-8)); a static ability keeps counting for as long as it applies. A stored resolved value never re-derives from later state.

### Binding discipline

- **Selected is not affected.** Selections record what was chosen; effects record what actually changed. Later clauses that depend on the outcome use the affected binding ([expression-semantics.md](expression-semantics.md#why-selected-is-not-affected)).
- **Costs produce bindings.** A completed payment record is available to the effect that follows it ([costs-and-payments.md](costs-and-payments.md#cost-produced-context)). I2I, Merlin's Wand, and Intense Research all read payment context.
- **Per-player clauses bind per player.** Effects that act on several players resolve per clause in turn order ([CR 6.7.6](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-6)) and each player's outcome is collected into a typed group for later aggregation.
- **Optional and modal effects record outcomes**, not just success or failure: declined, chosen-but-ineffective, and effective are distinct ([CR 6.1.4](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-4), [CR 6.1.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-4-2)).

### Identity across zones

References follow the card instance, not the location: `CardInstanceId` persists across zones while `ObjectInstanceId` is one lifetime in play ([engine-model.md](engine-model.md#identifiers-and-object-lifetimes)). A card leaving play becomes a new object but may still be referenced ([CR 7.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-6)); a characteristic from a former in-play state is read as last-known information ([CR 6.7.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-7)). Generated modifiers, floating triggers, and payment modifiers are effect instances that outlive the resolving clause, with typed durations ([CR 6.1.13](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13)).

### Failure behavior

Any sketch below that reaches an unsupported expression variant must fail validation or execution with a typed error. No case relies on a card identifier branch, printed-text parsing, or a silent no-op.

## Requirement-to-source map

Every `expression-language` requirement traces to a governing design section. Gaps discovered while writing the cases are listed in the last column, resolved in [Vocabulary gaps](#vocabulary-gaps-and-required-primitive-extensions), and encoded as normative requirements of the owning capability specs.

| Requirement | Governing design source | Covered by golden case | Gap |
| --- | --- | --- | --- |
| Typed expression vocabulary | [Core expression families](expression-semantics.md#core-expression-families) | all | — |
| Selection scope and quantities | [Selections](expression-semantics.md#selections), [Quantities](expression-semantics.md#quantities) | 1, 2, 4, 5, 11 | — |
| Typed references | [References](expression-semantics.md#references), [Identifiers](engine-model.md#identifiers-and-object-lifetimes) | 4, 5, 6, 8 | G7 |
| Selected versus affected objects | [Why selected is not affected](expression-semantics.md#why-selected-is-not-affected) | 2, 11, 12 | — |
| Value timing categories | [Value timing](expression-semantics.md#current-resolved-once-continuous-and-historical-values) | 1, 2, 3, 9 | — |
| Signed characteristic preservation | [Negative characteristics](expression-semantics.md#negative-characteristics) | 1 | — |
| Condition algebra and independent triggers | [Conditions](expression-semantics.md#conditions), [Trigger semantics](expression-semantics.md#trigger-semantics) | 5, 11 | — |
| Ordered effect execution | [Sequencing](expression-semantics.md#sequencing), [Costs inside effects](costs-and-payments.md#costs-inside-effects) | 8, 11 | — |
| Phased per-player iteration | [Proven vocabulary extensions](expression-semantics.md#proven-vocabulary-extensions) | 7 | G1 |
| Per-player binding groups | [Proven vocabulary extensions](expression-semantics.md#proven-vocabulary-extensions) | 3, 7 | G5 |
| Reference-derived name matching | [Proven vocabulary extensions](expression-semantics.md#proven-vocabulary-extensions) | 6 | G2 |
| Observable usage exhaustion | [Proven vocabulary extensions](expression-semantics.md#proven-vocabulary-extensions) | 10 | G4 |
| Conditional value evaluation | [Proven vocabulary extensions](expression-semantics.md#proven-vocabulary-extensions) | 7, 9 | G8 |
| Optional and modal outcomes | [Optional effects](expression-semantics.md#optional-effects) | 11 | — |
| Ability categories | [Ability kinds](expression-semantics.md#ability-kinds) | 1, 3, 6, 10, 12 | — |
| Trigger timing distinctions | [Trigger semantics](expression-semantics.md#trigger-semantics) | 10 | G4 |
| Typed durations | [Durations](expression-semantics.md#durations) | 1, 5, 6, 12 | — |
| Typed keywords and granted abilities | [Keywords and granted abilities](expression-semantics.md#keywords-and-granted-abilities) | 1 | — |
| Event query provenance | [Event queries](expression-semantics.md#event-queries), [Events](engine-model.md#events) | 3, 5, 9 | — |
| Golden expression matrix gate | [Golden expression matrix](expression-semantics.md#golden-expression-matrix) | this document | — |

## The twelve cases

### 1. Support target eligibility

**Official text.** [CR 8.13.1](https://lorcana.gg/rules/comprehensive-rules/#r-8-13-1): Support means "Whenever this character quests, you may add this character's Strength to another chosen character's Strength this turn." Current card example, Nick Wilde – Toy Drive Officer (Hyperia City): "Support (Whenever this character quests, you may add their {S} to another chosen character's {S} this turn.)"

**Rules meaning.** Support is a triggered ability, so its number is counted once as it resolves ([CR 6.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-8)). The choice happens during resolution, from the current board state; "another" excludes the source itself ([CR 6.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-6)). The added amount is the source's *current* Strength at that moment, including modifiers, and is then stored: later Strength changes to the source do not change the bonus. The modifier ends at the End-of-Turn Phase ([CR 3.4.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-3-4-1-2) names Support as the example). Amount and target are independent inputs: eligibility is evaluated from current state at choice time, and the amount snapshot is taken once.

**Expression sketch.**

```text
TriggeredAbility {
    trigger: OnEvent(CharacterQuested { card: Source })
    effect: Optional(Sequence([
        SelectCards {
            query: CardQuery { zone: Play, card_type: Character, exclude: Source },
            quantity: Exactly(1),
            chooser: Controller,
            bind: "boosted",
        },
        ApplyModifier {
            target: Binding("boosted"),
            characteristic: Strength,
            amount: Resolved(Stat(Strength, Source)),
            operation: Add,
            duration: ThisTurn,
        },
    ]))
}
```

The `Resolved(...)` wrapper marks the one-shot evaluation; the query's `exclude: Source` encodes "another". Effective gameplay values are clamped from preserved raw values, so a source whose raw modified Strength is negative contributes 0.

**Resolution/event trace.**

1. `Effect:` quest declared; lore gained before triggers resolve.
2. `Event:` `CharacterQuested{ card: Support character }` queued into the bag.
3. `Decision:` controller accepts the optional ability and chooses one character from the current board, excluding the source.
4. `Binding:` `boosted = [chosen]`; amount computed once from the source's current modified Strength.
5. `Event:` `ModifierApplied{ target: chosen, Strength +N, duration: ThisTurn }`.
6. `Check:` End-of-Turn Phase expires the modifier after end-of-turn triggers resolve.

**Expected result.** The chosen character gains exactly the source's modified Strength at resolution. If the source later gains or loses Strength, the stored bonus is unchanged. The bonus expires at the official end-of-turn checkpoint.

**Official reference.** [CR 8.13.1](https://lorcana.gg/rules/comprehensive-rules/#r-8-13-1), [CR 6.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-6), [CR 6.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-8), [CR 3.4.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-3-4-1-2); Nick Wilde – Toy Drive Officer in the [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).

**Regression scenario.** Quest a Support character holding a temporary +2 {S} modifier while at printed 3 {S}; assert the target receives +5 and that a subsequent Strength change to the source leaves the stored +5 intact. Assert one `ModifierApplied` event with amount 5 and one expiry event at the end-of-turn checkpoint.

### 2. Rapunzel – Gifted with Healing

**Official text.** "Gleam and Glow — When you play this character, remove up to 3 damage from one of your characters. Draw a card for each 1 damage removed this way." (The First Chapter, [official card gallery](https://cards.disneylorcana.com/en-US/).)

**Rules meaning.** "Up to 3" is an optional-quantity removal whose legal maximum is also bounded by the damage actually present. "For each 1 damage removed this way" is counted once during resolution ([CR 6.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-8)) from the *actual* removal, not from the configured maximum. The draw clause is a separate sequential clause that consumes the removal outcome.

**Expression sketch.** This is the pattern already sketched in [card-schema.md](card-schema.md#example-character-ability):

```text
Sequence([
    RemoveDamage {
        target: Choose { query: CardQuery { zone: Play, owner: You, card_type: Character },
                         quantity: Exactly(1) },
        amount: UpTo(Fixed(3)),
        bind: "damage_removed",
    },
    Draw { count: ActualOutcome(binding: "damage_removed", metric: AmountRemoved) },
])
```

**Resolution/event trace.**

1. `Effect:` Rapunzel enters play; the on-play trigger joins the bag ([CR 4.3.4.1](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-4-1)).
2. `Decision:` choose one of your characters and an amount from 0 to min(3, damage on it).
3. `Event:` `DamageRemoved{ target, amount: actual }`; `Binding:` `damage_removed = actual`.
4. `Effect:` draw `actual` cards, one `CardDrawn` event each.
5. `Check:` game-state check after the ability resolves.

**Expected result.** 2 damage present, 2 chosen: draw 2. 2 damage present, 0 chosen: draw 0. 1 damage present, 1 chosen: draw 1. The draw count always equals the actual removal, never 3.

**Official reference.** [CR 6.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-8), [CR 4.3.4.1](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-4-1); official card gallery text.

**Regression scenario.** Three variants (0, partial, maximum removal); assert `CardDrawn` event count equals the bound `damage_removed` in each, including the zero-removal case where the target is still selected but nothing changes.

### 3. Ursula – Power Hungry

**Official text.** "IT'S TOO EASY! — When you play this character, each opponent loses 1 lore. You may draw a card for each 1 lore lost this way." (The First Chapter 59/204, [official card gallery](https://cards.disneylorcana.com/en-US/).)

**Rules meaning.** A player at 0 lore does not lose any lore ([CR 1.11.1](https://lorcana.gg/rules/comprehensive-rules/#r-1-11-1)), so the configured amount (1 per opponent) and the actual loss can differ per player. "For each 1 lore lost this way" aggregates the actual per-player losses ([CR 6.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-8)). The draw is optional and its count derives from the collected outcomes.

**Expression sketch.**

```text
Sequence([
    ForEachPlayer {
        players: AllOpponents,
        effect: LoseLore { player: Iterated, amount: Fixed(1), bind: "lore_lost" },
    },
    Optional(Draw { count: Sum(projection: BoundValue("lore_lost"), group: AllOpponents) }),
])
```

`ForEachPlayer` writes each player's actual loss into the `"lore_lost"` group; a player who lost 0 because of the floor contributes 0, not an absence.

**Resolution/event trace.**

1. `Effect:` Ursula enters play; on-play trigger joins the bag.
2. `Effect:` for each opponent in turn order: propose losing 1 lore.
3. `Check:` [CR 1.11.1](https://lorcana.gg/rules/comprehensive-rules/#r-1-11-1) floor; an opponent at 0 lore loses 0.
4. `Event:` `LoreLost{ player, amount: actual }` per opponent; `Binding:` per-player group updated.
5. `Decision:` controller accepts or declines the optional draw.
6. `Effect:` draw `Sum(group)` cards.

**Expected result.** Opponent A at 0 lore and opponent B at 3 lore: A loses 0, B loses 1, the optional draw is 1. Both at 1 or more: the optional draw is 2. Declining draws nothing.

**Official reference.** [CR 1.11.1](https://lorcana.gg/rules/comprehensive-rules/#r-1-11-1), [CR 6.1.8](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-8), [CR 6.7.6](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-6); official card gallery text.

**Regression scenario.** With one opponent at 0 lore, assert a `LoreLost{ amount: 0 }` record exists for them and the draw count is 1, not 2. With both opponents at 1+ lore, assert 2 draws when accepted and 0 when declined.

### 4. Ariel – Spectacular Singer

**Official text.** "MUSICAL DEBUT — When you play this character, look at the top 4 cards of your deck. You may reveal a song card and put it into your hand. Put the rest on the bottom of your deck in any order." (The First Chapter 2/204, current effective text.)

**Rules meaning.** The look-at forms the earlier group. Revealed cards can come only from that group ([CR 6.1.14.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-14-1)), and later actions in the same effect operate only on the earlier group's cards ([CR 6.1.14.3](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-14-3)). "The rest" is the earlier group minus the cards moved to hand — not a fresh query of the deck's top cards. The chooser orders the remainder.

**Expression sketch.**

```text
Sequence([
    LookAt {
        group: TopOfDeck(4),
        visibility: PrivateTo(Controller),
        bind: "looked_at",
    },
    Optional(MoveCards {
        from: Binding("looked_at"),
        selection: Choose { query: Filter(Binding("looked_at"), card_type: Song),
                            quantity: Exactly(1) },
        destination: Hand,
        bind: "taken",
    }),
    MoveCards {
        from: RemainderOf("looked_at", minus: "taken"),
        destination: BottomOfDeck,
        order: Chosen(Controller),
    },
])
```

**Resolution/event trace.**

1. `Effect:` look at the top 4 cards; `Binding:` `looked_at` (private to the controller).
2. `Decision:` optional reveal-and-take of one song from the group.
3. `Event:` declined — `taken = {}`, so `Effect:` all 4 cards to the bottom; or accepted — `Event:` `CardMoved{ song: deck → hand }`, `Binding:` `taken`, then `Effect:` the remaining 3 to the bottom.
4. `Check:` game-state check; a deck with fewer than 4 cards forms a smaller group.

**Expected result.** The bottom-of-deck move always covers exactly `looked_at \ taken`. Declining sends all looked-at cards to the bottom; accepting sends exactly one song to hand.

**Official reference.** [CR 6.1.14.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-14-1), [CR 6.1.14.3](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-14-3); official card gallery text.

**Regression scenario.** Assert the zone events form a partition: exactly the complement of `taken` moves to the deck bottom, and declining moves all four. Include a three-card-deck variant to pin group formation.

### 5. I2I

**Official text.** "Sing Together 9 (Any number of your or your teammates' characters with total cost 9 or more may {E} to sing this song for free.) Each player draws 2 cards and gains 2 lore. If 2 or more characters sang this song, ready them. They can't quest for the rest of this turn." (Fabled 130/204; official [Fabled set notes](https://disneylorcana.com/en/news/2025/08/2025-8-release-notes-fabled/).)

**Rules meaning.** Singing is an alternate cost ([CR 5.4.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-5-4-4-2), [CR 8.12](https://lorcana.gg/rules/comprehensive-rules/#r-8-12)); the characters exerted to sing are payment, and the payment record is available to the effect. "If 2 or more characters sang this song" is a conditional clause checked when the effect resolves ([CR 6.1.16.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-16-2); the trigger-timing analog for triggered abilities is [CR 6.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-6-2-4)); with only one singer the ready clause and the quest restriction do not happen at all, so a singer readied later in the turn may still quest (official Q&A). With two or more, "them" is the singing set: the same references are readied and then restricted for the rest of the turn.

**Expression sketch.**

```text
PlayOption {
    kind: Sing,
    cost: ExertSingers { quantity: AnyNumber, aggregate: Sum(Stat(Cost)) >= Fixed(9) },
    bindings: { "singers": selected singers },
}
Effect:
Sequence([
    ForEachPlayer { players: All, effect: Draw(Fixed(2)) },
    ForEachPlayer { players: All, effect: GainLore(Fixed(2)) },
    If(
        condition: Count(PaymentBinding("singers")) >= Fixed(2),
        then: Sequence([
            Ready(Binding("singers")),
            ApplyModifier { target: Binding("singers"), characteristic: CanQuest,
                            operation: Deny, duration: ThisTurn },
        ]),
    ),
])
```

The singer set comes from the payment record, not from a fresh board query, so the later clauses reference exactly the characters that paid.

**Resolution/event trace.**

1. `Decision:` choose singers; the aggregate constraint accepts the complete set only if their total cost is 9 or more ([CR 8.12.2](https://lorcana.gg/rules/comprehensive-rules/#r-8-12-2)).
2. `Event:` singers exerted as payment; `Binding:` `singers` written into the payment record.
3. `Effect:` each player draws 2, in turn order; each player gains 2 lore.
4. `Check:` singer count against 2.
5. One singer: neither clause happens; two or more: `Event:` singers readied, `Event:` `ModifierApplied{ CanQuest denied, duration: ThisTurn }` on the singing set.
6. `Check:` End-of-Turn Phase expires the restriction.

**Expected result.** Sung with one singer: no ready, no restriction; readying that singer later in the turn allows questing. Sung with two or more: all singers readied and none of them may quest for the rest of the turn.

**Official reference.** [CR 5.4.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-5-4-4-2), [CR 8.12](https://lorcana.gg/rules/comprehensive-rules/#r-8-12), [CR 6.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-6-2-4), [CR 6.1.16.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-16-2), [CR 3.4.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-3-4-1-2); [Fabled set notes](https://disneylorcana.com/en/news/2025/08/2025-8-release-notes-fabled/) card-specific Q&A.

**Regression scenario.** Two tests: one singer (assert no `ModifierApplied` and that a later ready enables questing) and two singers (assert ready events for exactly the singing set, the `CanQuest` denial, and expiry at the end-of-turn checkpoint).

### 6. Merlin's Wand

**Official text.** "MAGIC TOUCH — {E}, Reveal 2 cards with the same name in your hand — You pay 1 {I} less for the next card you play with that name this turn." (Hyperia City; [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).)

**Rules meaning.** The reveal is part of the activated ability's cost, so the revealed cards are payment context. "With that name" must be resolved against the bound cards' names: the official Q&A rules that revealing a multi-named card plus any card sharing *any* of its names satisfies the cost. The produced payment modifier ("next card you play with that name") is a floating, consumption-based effect: it applies to the first matching play, is consumed by it, and expires at the end of the turn if unused. Payment modifiers reduce the amount paid without rewriting the card's printed cost ([costs-and-payments.md](costs-and-payments.md#separate-declaration-quote-and-plan)).

**Expression sketch.**

```text
ActivatedAbility {
    cost: All([
        ExertSource,
        Reveal { from: Hand(Controller),
                 constraint: SharedName { quantity: Exactly(2) },
                 bind: "revealed" },
    ]),
    effect: CreatePaymentModifier {
        reduction: Ink(Fixed(1)),
        applies_to: NextCardPlayed { name_match: AnyNameOf(Binding("revealed")) },
        duration: UntilConsumed { fallback: ThisTurn },
    },
}
```

`AnyNameOf(binding)` matches a played card when any of the played card's names equals any name of any bound card, which encodes the multi-name ruling without card-specific logic.

**Resolution/event trace.**

1. `Decision:` activate the ability; select two same-named cards in hand.
2. `Event:` `CardsRevealed{ cards }` (public); `Binding:` `revealed` in the payment record.
3. `Event:` `PaymentModifierCreated{ reduction: 1 ink, match: AnyNameOf(revealed), duration: UntilConsumed }` — an effect instance, not a field on the Wand.
4. Later play announcement of a matching card: `Check:` name match against the bound names; total cost reduced by 1 ([CR 4.3.2.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-3)).
5. `Event:` modifier consumed. A non-matching play does not consume it; the End-of-Turn Phase expires an unused modifier.

**Expected result.** The next card played sharing any name with the revealed cards costs 1 less; other plays are unaffected and leave the modifier active; the modifier is gone after its first matching use or at end of turn.

**Official reference.** [CR 4.3.2.3](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-3), [CR 6.1.13](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13); [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/) card-specific Q&A (Winnie the Pooh & Piglet – Hunny Mages).

**Regression scenario.** Reveal a multi-named card plus a card sharing one of its names; play that multi-named card and assert the total cost is reduced by 1 and the modifier is consumed. Assert a non-matching play leaves it active and an unused modifier expires at end of turn.

### 7. Thomas O'Malley – Savvy Vagabond

**Official text.** "LUCKY BREAK — Whenever this character quests, each player reveals the top card of their deck. Put the card with the highest cost revealed this way, or each card tied for highest cost, into its player's hand. Put the rest on the bottom of their players' decks." (Hyperia City; [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).)

**Rules meaning.** When several players act at the same time on a multi-part effect, each part completes for all players in turn order before the next part begins ([CR 6.7.6.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-6-1), whose example is this exact card). All reveals happen first, in turn order; then the disposition happens, in turn order. The highest-cost comparison spans all revealed cards; on a tie every tied card goes to its player's hand (official Q&A). Each clause resolves per player against that player's own card and zones ("its player's hand", "their players' decks"). Reveals are public.

**Expression sketch.**

```text
TriggeredAbility {
    trigger: OnEvent(CharacterQuested { card: Source }),
    effect: PhasedForEachPlayer {
        order: TurnOrder,
        phases: [
            Reveal { from: TopOfDeck(1), visibility: Public, per_player_bind: "revealed" },
            MoveCards {
                from: PerPlayer(Binding("revealed")),
                destination: Conditional(
                    condition: Stat(Cost, PerPlayer("revealed"))
                               == Max(Stat(Cost, Group("revealed"))),
                    then: Hand(Owner),
                    else: BottomOfDeck(Owner, order: Chosen(Owner)),
                ),
            },
        ],
    },
}
```

**Resolution/event trace.** (Two players; active player P1.)

1. `Event:` P1 reveals their top card (cost 6); `Event:` P2 reveals their top card (cost 5). Phase 1 complete for all players.
2. `Binding:` group `revealed` with per-player entries; shared maximum computed as 6.
3. Phase 2, in turn order: P1's card has the highest cost → `Event:` P1's card to P1's hand; P2's card does not → `Event:` P2's card to the bottom of P2's deck.
4. Tie variant: both reveal cost 5 → maximum 5 → both cards move to their players' hands.
5. `Check:` game-state check only after the whole effect resolves ([CR 6.7.6](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-6)).

**Expected result.** Event order is reveal(P1), reveal(P2), move(P1), move(P2) — phase-interleaved, not player-completed. Tied cards each go to their own player's hand; the rest go to their players' decks.

**Official reference.** [CR 6.7.6](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-6), [CR 6.7.6.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-6-1); [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/) "Act at Same Time" changes and tie Q&A.

**Regression scenario.** Assert the four-event order above for a 6/5 pair, and the two-hand outcome for a 5/5 tie. The assertion on interleaving order is the load-bearing part: a per-player-complete implementation fails it.

### 8. The Black Cauldron + Belle – Apprentice Inventor

**Official text.** The Black Cauldron (Whispers in the Well): "THE CAULDRON CALLS — {E}, 1 {I} — Put a character card from your discard under this item faceup. / RISE AND JOIN ME! — {E}, 1 {I} — This turn, you may play characters from under this item." Belle – Apprentice Inventor (Hyperia City): "WHAT A MESS — During your turn, you may banish chosen item of yours to play this character for free." (Both from the [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).)

**Rules meaning.** Belle sits under the Cauldron: in the Play zone but not in play. Her What a Mess is a sequential play permission: banishing the item is the cost, and "for free" ignores all other costs ([CR 6.1.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-5-1), [CR 1.5.5.3](https://lorcana.gg/rules/comprehensive-rules/#r-1-5-5-3), [CR 6.1.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-7)). Paying the cost banishes the Cauldron; the card leaves play and its whole stack dissolves to the discard, Belle included ([CR 7.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-6)). Because the announced card changed zones during its own play process, it is played from the zone it changed to ([CR 4.3.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2)) — from the discard — and then enters play. This is the official clarification added for this exact interaction.

**Expression sketch.**

```text
PlayOption {
    kind: Free,
    permission: During(ControllerTurn),
    cost: Banish(Choose { query: CardQuery { zone: Play, owner: You, card_type: Item },
                          quantity: Exactly(1) }),
}
```

The play process keeps the announced card as a `CardInstanceId` and re-derives its zone at the play step, so the mid-process move is transparent to the option.

**Resolution/event trace.**

1. `Decision:` announce playing Belle via What a Mess; reveal her from her current zone — under the Cauldron ([CR 4.3.2.1](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-1)).
2. `Decision:` choose The Black Cauldron as the banish cost; costs are paid in any order but in full ([CR 4.3.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-4)).
3. `Event:` `Banished{ The Black Cauldron }`; the stack dissolves and `Event:` `ZoneTransitionBatch{ Belle: under item → discard }` ([CR 7.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-6)).
4. `Check:` the announced card's current zone is the discard; the play continues from there ([CR 4.3.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2)).
5. `Effect:` play for free — no ink is paid.
6. `Event:` `CardEnteredPlay{ Belle }` with a fresh `ObjectInstanceId`; on-play triggers join the bag.

**Expected result.** The play completes: the Cauldron is banished, Belle passes through the discard inside the same play process, and enters play as a new object with no carried-over state. The payment succeeded, so nothing rolls back.

**Official reference.** [CR 4.3.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2), [CR 4.3.2.1](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-1), [CR 6.1.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-5-1), [CR 6.1.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-7), [CR 7.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-6); [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/) "Black Cauldron Update".

**Regression scenario.** Assert the exact event sequence `Banished(Cauldron)`, `ZoneTransition(Belle → discard)`, `PlayedFrom(discard)`, `EnteredPlay(Belle)`; assert the new object instance has no damage, modifiers, or exertion carried over from the stack.

### 9. Intense Research

**Official text.** "Look at the top 2 cards of your deck, then put one into your hand and the rest on the bottom of your deck in any order. If you removed an ink drop to play this action, look at the top 5 cards of your deck instead." (Hyperia City; [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).)

**Rules meaning.** The "instead" clause is a replacement effect, and replacement effects may replace an event *partially* ([CR 6.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-1)): per the official Q&A, only the look-at count is replaced and the put-one-in-hand and put-the-rest clauses happen as normal in both modes. The condition reads payment history: whether an ink drop was removed *to play this action* — payment purpose, not merely that an ink drop was removed somewhere ([CR 4.3.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-4)). "One" and "the rest" refer to the looked-at group ([CR 6.1.14.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-14-1)).

**Expression sketch.** The replaced node is a pure value, so a conditional value reproduces the official behavior without replacement machinery:

```text
Sequence([
    LookAt {
        group: TopOfDeck(Conditional(
            condition: WasPaymentUsed { payment: InkDrop, purpose: PlayAction(ThisCard) },
            then: Fixed(5),
            else: Fixed(2),
        )),
        visibility: PrivateTo(Controller),
        bind: "looked_at",
    },
    MoveCards { from: Binding("looked_at"),
                selection: Choose { query: Binding("looked_at"), quantity: Exactly(1) },
                destination: Hand, bind: "taken" },
    MoveCards { from: RemainderOf("looked_at", minus: "taken"),
                destination: BottomOfDeck, order: Chosen(Controller) },
])
```

A node-scoped partial replacement primitive (rewriting one effect node) remains the general mechanism for replacements that rewrite non-value clauses; this case only needs the value form (see gap G3).

**Resolution/event trace.**

1. `Event:` play announced; total cost paid with, say, one exerted ink card plus one removed ink drop; `Event:` `InkDropRemoved{ purpose: PlayAction(IntenseResearch) }`.
2. `Effect:` the action enters the Play zone and resolves ([CR 4.3.3.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-3-2)); the count query evaluates against the payment record → 5.
3. `Binding:` `looked_at` = top 5 cards (private).
4. `Decision:` one card to hand; `Event:` `CardMoved`; the remaining 4 to the bottom.
5. Without ink-drop payment the count query returns false and the group is 2 cards; the following clauses are identical.

**Expected result.** With an ink-drop payment: 5 cards looked at, exactly one to hand, four to the bottom. Without: 2 and 1. The put-one and put-the-rest clauses are unaffected by the replacement in both modes.

**Official reference.** [CR 6.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-1), [CR 4.3.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2-4), [CR 6.1.14.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-14-1); [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/) card-specific Q&A.

**Regression scenario.** Run the action once with an ink drop in the payment and once without; assert the look-at group size (5 or 2), and in both runs assert exactly one card to hand with the complement on the bottom.

### 10. Port Authority – Center Hub

**Official text.** "WELCOME TO TOWN — Once during your turn, whenever a character moves here, each player gets 1 ink drop and gains 1 lore." (Hyperia City location; [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).)

**Rules meaning.** "Once" is a duration word: the ability "checks to see if it has fully resolved previously. If it has, it resolves with no effect" ([CR 6.1.13.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13-2)). The check happens at resolution, not when the trigger is queued: if two characters move here at the same time, the ability triggers and joins the bag twice; the first instance fulfills the "once" condition and resolves successfully; the second resolves with no effect (official Q&A). Each ability instance checks its own receipt ([CR 6.1.13.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13-2)).

**Expression sketch.**

```text
TriggeredAbility {
    trigger: CharacterMovedToLocation { location: Source, player: None },
    usage_policy: OncePerPeriod { period: ControllerTurn },
    effect: ForEachPlayer { players: All, effect: Sequence([
        GainInkDrop(Fixed(1)),
        GainLore(Fixed(1)),
    ]) },
}
```

The trigger vocabulary exists (`TriggerExpr::CharacterMovedToLocation`,
matching the movement event's destination and player scope); the ink-drop
clause still waits for the effect layer, and the once-per-turn receipt
needs its usage-policy work.

The usage receipt is consumed only by a successful full resolution; queueing does not consume it, and an exhausted receipt produces an explicit no-effect resolution.

**Resolution/event trace.**

1. `Event:` two characters move to Port Authority simultaneously (for example via Russell – Junior Wilderness Explorer); two trigger instances join the bag.
2. `Effect:` first instance resolves from the bag; `Check:` receipt unused → resolve: `Event:` each player gets 1 ink drop and gains 1 lore; receipt consumed.
3. `Effect:` second instance resolves; `Check:` receipt used → resolves with no effect, recorded as `ResolvedNoEffect{ reason: UsageExhausted }`.
4. `Check:` game-state check after the bag empties.

**Expected result.** Per turn: exactly one effective resolution — each player gets one ink drop and one lore total, not per moved character. The second instance is an observable no-effect resolution, not an untriggered ability and not a declined option.

**Official reference.** [CR 6.1.13.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13-2), [CR 1.13](https://lorcana.gg/rules/comprehensive-rules/#r-1-13), [CR 7.7](https://lorcana.gg/rules/comprehensive-rules/#r-7-7); [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/) card-specific Q&A.

**Regression scenario.** Assert two `TriggerAdded` events, one effective resolution granting each player 1 ink drop and 1 lore, and one `ResolvedNoEffect{ reason: UsageExhausted }`. A variant that declines nothing (the effect has no optional parts) pins that the receipt is spent by resolution, not by queueing.

### 11. Minnie Mouse – Urban Visionary

**Official text.** "ALL BY DESIGN — At the end of your turn, if this character is exerted, you may look at the cards in your inkwell and then you may return one to your hand. If you do either, exert all cards in your inkwell." (Hyperia City; [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/).)

**Rules meaning.** With multiple "may" instances, each is an independent choice affecting only the parts that immediately follow it ([CR 6.1.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-4-2), added in CR 2.3.0). Per the official Q&A, the two options are independent — looking without returning, and returning without looking, are both legal — and the exert-all clause follows "if you do either". Declining both means the whole ability resolves with no effect and the inkwell is not exerted. The "if this character is exerted" condition is checked when the ability resolves ([CR 6.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-6-2-4)). Looking at the inkwell is possible only because the effect instructs it; normally no player may look at inkwell cards ([CR 7.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-7-5-4)). The returned card is chosen from the inkwell regardless of whether it was looked at, so the return's selection does not depend on the look binding.

**Expression sketch.**

```text
TriggeredAbility {
    trigger: AtEvent(EndOfTurn { player: Controller }),
    condition: Exerted(Source),
    condition_timing: AtResolution,
    effect: Sequence([
        Optional(LookAt { group: Inkwell(Controller), visibility: PrivateTo(Controller),
                          bind: "look_outcome" }),
        Optional(MoveCards { from: Inkwell(Controller),
                             selection: Choose { query: Inkwell(Controller), quantity: Exactly(1) },
                             destination: Hand, bind: "return_outcome" }),
        If(condition: Or(Chosen("look_outcome"), Chosen("return_outcome")),
           then: Exert { target: All(Inkwell(Controller)) }),
    ]),
}
```

`Chosen(binding)` is true for accepted options whether or not they changed state — the accepted-but-ineffective outcome must still satisfy "if you do either" (see [Optional effects](expression-semantics.md#optional-effects)).

**Resolution/event trace.** (Minnie exerted at end of turn.)

1. `Check:` resolution condition — Minnie is exerted.
2. `Decision:` look at the inkwell (private view); `Binding:` `look_outcome.chosen`.
3. `Decision:` return one inkwell card to hand; `Event:` `CardMoved{ inkwell → hand }`; `Binding:` `return_outcome`.
4. `Check:` either option accepted → `Event:` all inkwell cards exerted (already-exerted cards are unaffected but included).
5. Both declined: no exert; the ability resolves with no effect.

**Expected result.** Exert-all happens exactly when at least one option was accepted, including look-only and return-only lines; declining both exerts nothing. The look never exposes inkwell contents outside the choosing player's private view.

**Official reference.** [CR 6.1.4](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-4), [CR 6.1.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-4-2), [CR 6.2.4](https://lorcana.gg/rules/comprehensive-rules/#r-6-2-4), [CR 7.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-7-5-4), [CR 3.4.1.1](https://lorcana.gg/rules/comprehensive-rules/#r-3-4-1-1); [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/) card-specific Q&A.

**Regression scenario.** Four-variant test (both, look-only, return-only, neither) asserting exert-all presence or absence per line, plus a private-view assertion: the public event log records that a look occurred but contains no inkwell card identities.

### 12. Moana – Of Motunui

**Official text (current).** "WE CAN FIX IT — Whenever this character quests, you may ready your other exerted Princess characters. If you do, they can't quest for the rest of this turn." (Fabled 20/204 printing; [Fabled set notes](https://disneylorcana.com/en/news/2025/08/2025-8-release-notes-fabled/).) The First Chapter printing (14/204) printed the older wording "…you may ready your other Princess characters. They can't quest for the rest of this turn."

**Rules meaning.** The two printings differ mechanically: the older wording readies every other Princess character and restricts all of them as an independent second clause ([CR 6.2.5](https://lorcana.gg/rules/comprehensive-rules/#r-6-2-5) pattern), while the current wording restricts only exerted characters and ties the restriction to the ready outcome with "If you do". Current official text governs play ([docs/index.md](index.md#baseline)); a mechanically meaningful wording change is a distinct gameplay definition, and printings reference a definition through their source-text revision ([card-schema.md](card-schema.md#errata-and-printings)). Deck-copy limits still use the full name across printings. The current wording's selection has no per-card choice: the ability readies *all* other exerted Princess characters when accepted (official Q&A), and "they" is the affected set — the characters actually readied ([expression-semantics.md](expression-semantics.md#why-selected-is-not-affected)).

**Expression sketch** (current definition):

```text
TriggeredAbility {
    trigger: OnEvent(CharacterQuested { card: Source }),
    effect: Optional(Sequence([
        Ready {
            target: AllMatching { query: CardQuery { zone: Play, owner: Controller,
                                     classification: Princess, state: Exerted, exclude: Source } },
            bind: "readied",
        },
        ApplyModifier { target: AffectedBy("readied"), characteristic: CanQuest,
                        operation: Deny, duration: ThisTurn },
    ])),
}
```

The older wording, if it were ever configured as its own historical definition, is the same shape with `state: Exerted` removed from the query and the modifier targeting `AllMatching(...)` independently instead of `AffectedBy("readied")`. The engine must never blend the two: the definition comes from the printing's source-text revision.

**Resolution/event trace.** (Board: Moana, one ready Princess, one exerted Princess.)

1. `Event:` `CharacterQuested{ Moana }`; trigger joins the bag.
2. `Decision:` accept the optional ability — all other *exerted* Princess characters are readied; the ready Princess is not a legal member of the group.
3. `Event:` `CardReadied{ exerted Princess }`; `Binding:` `readied`.
4. `Event:` `ModifierApplied{ CanQuest denied, duration: ThisTurn }` on the readied set only.
5. Declining applies no modifier; the End-of-Turn Phase expires it otherwise.

**Expected result.** Under the current definition only the exerted Princess is readied and only she is restricted; the ready Princess may quest. Deck legality treats TFC and Fabled printings as the same named card for copy limits while the gameplay definition follows the current text revision.

**Official reference.** [CR 6.2.5](https://lorcana.gg/rules/comprehensive-rules/#r-6-2-5), [CR 3.4.1.2](https://lorcana.gg/rules/comprehensive-rules/#r-3-4-1-2); [Fabled set notes](https://disneylorcana.com/en/news/2025/08/2025-8-release-notes-fabled/) (current text, reprint rules, and Q&A); [card-schema.md](card-schema.md#errata-and-printings) for the definition/printing model.

**Regression scenario.** With a mixed board, assert exactly the exerted other Princess is readied and restricted, and that declining leaves both unrestricted. A schema-level test asserts that printings with different source-text revisions resolve to distinct gameplay definitions while sharing the full name for copy limits.

## Vocabulary gaps and required primitive extensions

Writing the cases surfaced eight places where the documented vocabulary needs a general extension before implementation. None of them requires card-specific runtime code.

| Gap | Case | Required general primitive |
| --- | --- | --- |
| G1 — Phased per-player resolution | 7 | `ForEachPlayer` must support phase-ordered resolution: all players perform part 1 in turn order before any player performs part 2 ([CR 6.7.6.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-7-6-1)). Add an explicit phase list (or an ordering flag) to the per-player iteration primitive. |
| G2 — Reference-derived name matching | 6 | Name matching modes (`PrintedName`, `AnyName`) need a reference-derived form: `AnyNameOf(binding)` matches a card whose any name equals any name of a bound card, covering dual-named cards. |
| G3 — Node-scoped partial replacement | 9 | [CR 6.5.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-5-1) allows partial replacement. Value-level conditionals cover Intense Research, but the `Replace` primitive needs a documented node-scoping mechanism for replacements that rewrite non-value effect nodes. |
| G4 — Usage-receipt outcome observability | 10 | A trigger exhausted by its "once" receipt must resolve with an explicit, observable `ResolvedNoEffect{ reason: UsageExhausted }` outcome, distinct from not triggering and from a declined option. |
| G5 — Per-player binding groups | 3, 7 | `ForEachPlayer` outcomes must collect into a typed per-player group that `Sum`/`Max` can aggregate and that supports owner-relative destinations ("its player's hand"). |
| G6 — Private-zone look events | 11 | `LookAt` into a zone that normally cannot be looked at ([CR 7.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-7-5-4)) needs an explicit visibility override, and its event record must carry occurrence without card identities in public views. |
| G7 — Announced-card zone re-derivation | 8 | The play process must re-derive the announced card's zone from its `CardInstanceId` at the play step, so a card that changes zones during its own play process is played from the new zone ([CR 4.3.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-3-2)). |
| G8 — Conditional value source | 7, 9 | Value and parameter positions need a typed conditional source, `Conditional(condition, then, else)`, distinct from the effect-level `If`, so a destination or count can branch on a condition without misusing effect machinery. |

Each extension is carried as a normative requirement of its owning OpenSpec capability: G1, G2, G4, G5, and G8 in `expression-language`; G1's execution ordering and G3 in `effect-resolution`; G6 in `runtime-state`; and G7 in `turn-actions`.

## Design-invariant review

Each case was reviewed against the project invariants. Findings were resolved by extending the general primitives above, not by special-casing a card.

| Case | Card-ID branch | Silent no-op | Printed-text parsing | Hidden-information leak |
| --- | --- | --- | --- | --- |
| 1 Support | none | none — amount stored even when 0 | none | none — public board state only |
| 2 Rapunzel | none | none — zero removal is a legal recorded outcome | none | none |
| 3 Ursula | none | none — zero-floor loss recorded as amount 0 | none | none |
| 4 Ariel | none | none — decline path recorded | none | look-at is private to the chooser; bottom-of-deck order chosen by the owner |
| 5 I2I | none | none — one-singer line explicitly resolves without the restriction clauses | none | reveals are public by rule |
| 6 Merlin's Wand | none | none — modifier consumption and expiry are observable | none — names come from card definitions, not text | reveal is public by rule |
| 7 Thomas O'Malley | none | none — both dispositions recorded per player | none | reveals are public by rule |
| 8 Cauldron + Belle | none | none — full event chain recorded | none | discard is a public zone |
| 9 Intense Research | none | none — both count modes produce a full trace | none | look-at is private to the chooser |
| 10 Port Authority | none | none — exhausted receipt is an explicit outcome | none | ink drop counts are public |
| 11 Minnie | none | none — both-declined line is an explicit no-effect resolution | none | G6: private look event carries no card identities |
| 12 Moana | none — wording revision selects a definition, not a branch | none | none — definition selection uses print metadata, never parsed text | none |
