# Rules map

This document maps the official Comprehensive Rules to the engine’s design concepts. It is a navigation aid, not a replacement for the official document.

The authoritative source is [Comprehensive Rules 2.3.0](https://files.disneylorcana.com/CRUpdate_EN_Oct-2026.pdf). The searchable HTML mirror at [lorcana.gg](https://lorcana.gg/rules/comprehensive-rules/) is useful for stable anchors, but the official PDF remains the governing document.

The engine-facing verdict record for this baseline is [`rules-conformance-2-3-0.md`](rules-conformance-2-3-0.md) (audit of 2026-12-30: verdict table, ranked follow-ups, and open items). Re-run the currency check with the `check-rules-currency` skill; each run writes its own per-version record.

## Concepts

| Official rules area | Engine concept | Design notes |
| --- | --- | --- |
| CR 1.1–1.4, players and cards | Game setup, player model, card identity | Multiplayer-safe player model; stable card identity. See [`engine-model.md`](engine-model.md#identifiers-and-object-lifetimes). |
| CR 1.5, costs | `CostExpr`, payment plan, payment modifiers | See [`costs-and-payments.md`](costs-and-payments.md). |
| CR 1.6, abilities | Triggered, activated, static, replacement, keyword | See [`expression-semantics.md`](expression-semantics.md#ability-kinds). |
| CR 1.7, timing and illegal actions | Action validation and atomic rollback | Illegal actions do not commit events. |
| CR 1.8, game-state checks | Checkpointed fixpoint | See [`engine-model.md`](engine-model.md#game-state-checks). |
| CR 1.9, damage | Damage events, modifiers, causation | Deal/put/remove/move are distinct operations. |
| CR 1.10–1.13, materials, lore, drawing, counters | State counters, lore totals, zone-aware draw | Drawing is not the same as putting into hand. |
| CR 2, gameplay stages | Setup, in-game, cleanup | Setup and mulligans are deterministic commands. |
| CR 3, turn structure | Turn phases and step boundaries | See [`engine-model.md`](engine-model.md#turn-and-checkpoint-model). |
| CR 4, turn actions | Command handlers and additional costs | Quest, challenge, move, ink, play, and activated ability are explicit processes. |
| CR 5, cards and card types | `CardKind`, stats, stacks, zones | See [`card-schema.md`](card-schema.md). |
| CR 6, abilities and effects | Effect AST and resolution pipeline | See [`expression-semantics.md`](expression-semantics.md). |
| CR 7, zones | Zone model and transitions | See [`engine-model.md`](engine-model.md#zones). |
| CR 8, keywords | Keyword instances and grant effects | See [`expression-semantics.md`](expression-semantics.md#keywords-and-granted-abilities). |
| CR 9, multiplayer | Ordered players and turn-order cursors | Not implemented initially, but the player model should not assume exactly two players. |
| CR 10, casual variants | Format policy | Not in the initial runtime scope. |

## High-risk official semantics

The following sections require explicit model support because a naive implementation is likely to be wrong.

### Game-state checks

Official rule [CR 1.8.1](https://lorcana.gg/rules/comprehensive-rules/#r-1-8-1) defines when checks occur and what they resolve. The engine must not banish or win immediately during arbitrary internal state mutation. Results occur only at defined checkpoints, and checks repeat until stable before pending triggered abilities resolve.

### Bag ordering

Official rule [CR 7.7](https://lorcana.gg/rules/comprehensive-rules/#r-7-7) defines the bag as a resolution process, not a conventional stack. The active player chooses among their own pending abilities, continues until they have none, and then passes the bag in turn order. New triggers may join later bag checks.

### Trigger timing

Official rules [CR 6.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-2) distinguish:

- whether an ability triggers,
- whether a secondary condition is checked when the ability resolves,
- alternative triggers,
- compound triggers,
- floating triggers,
- delayed triggers.

These must not all be encoded as a single boolean condition.

### Effects and nested play

Official rules [CR 6.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-7) define how effects resolve and when nested card plays occur. A nested action’s effect waits until its parent effect has finished but resolves before older bag triggers. This requires explicit continuations and bag barriers.

### Zones and stacks

Official rules [CR 5.1](https://lorcana.gg/rules/comprehensive-rules/#r-5-1) and [CR 7](https://lorcana.gg/rules/comprehensive-rules/#r-7-1) define when a card is in play, what is public or private, and what happens on zone changes. A card underneath another card is in the Play zone but is not considered in play.

Stack movement is normally an atomic multi-card transition. See [`engine-model.md`](engine-model.md#stacks).

### Inkwell knowledge tiers

Official rules [CR 4.2.1.1](https://lorcana.gg/rules/comprehensive-rules/#r-4-2-1-1), [CR 4.2.3.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-2-3-2), and [CR 7.5.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-5-6) tier the knowledge of inkwell card faces, and [CR 7.5.4](https://lorcana.gg/rules/comprehensive-rules/#r-7-5-4) forbids free inspection even by the owner. A player's view therefore reports an inkwell card's identity only through the tiers: a card inked by the turn action is public (its ink is announced); a card an effect put into the inkwell from a hand stays known to that hand's owner; a card inked from any other zone is known only to viewers who saw it in its source zone, which the ink event's provenance records. Exertion is public status (CR 7.5.4), so the view reports it for every viewer. Deck faces are count-only knowledge even to the owner (CR 7.2.2); the view redacts them unless a look effect set the card's visibility, and the knowledge ends when the card moves.

### Challenges

Official rules [CR 4.6](https://lorcana.gg/rules/comprehensive-rules/#r-4-6) split challenges into declaration and damage steps. Triggers from declaration resolve before damage. Damage is simultaneous. Removing a participant before damage prevents that damage. Readying a challenger does not remove it from the challenge.

The declaration step fixes four distinct participant references: the challenging character, the challenged object, the challenging player, and the challenged player. “Challenges” and “is challenged” are therefore different trigger predicates, not one boolean challenge participation flag. Challenge-banishment provenance is separate again: it records which character's challenge damage banished which victim since the last game-state check.

**The challenged character must be exerted (verified against the official text).** CR 2.3.0, [CR 4.6.4.2](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-4-2): “Second, the player chooses an exerted opposing character to be challenged.” Ready defenders are not challengeable, and CR 4.6.4.1 fixes the challenger's own requirements (in play since the beginning of the Set step, ready). The engine rejects a challenge against a ready defender with that rule as its basis, and the `ChallengeReadyCharacters` permission grant waives exactly this requirement for card wordings that restate the permission; the Bodyguard limiter uses the same answer to decide which Bodyguards count as challengeable. An earlier draft of `add-web-client-facade-surface` suspected standard play allowed ready defenders; the official wording settled the question, so the exerted requirement stays and no runtime change was made.

Characters can also challenge locations ([CR 4.6.8](https://lorcana.gg/rules/comprehensive-rules/#r-4-6-8)). Locations are neither ready nor exerted, so the exerted-defender requirement does not apply to them and they can be challenged at any time during the Main Phase. A location has no Strength and deals no damage to the challenger, but it takes damage and is banished when damage equals or exceeds its willpower. The Bodyguard limiter names characters only (CR 8.3.3), so it never forces a Bodyguard check for a location defender.

### Locations and movement

Official rules [CR 4.7](https://lorcana.gg/rules/comprehensive-rules/#r-4-7) define moving a character and [CR 3.2.2.2](https://lorcana.gg/rules/comprehensive-rules/#r-3-2-2) location lore. The engine stores the character-to-location relation on the character object and clears it whenever either object leaves play, so a banished location leaves its characters in play but unlocated (CR 5.6.6). A move pays the location's move cost through the payment planner, targets only the active player's own locations (CR 4.7.1), and is a no-op that pays nothing when the character is already at the chosen location (CR 4.7.2); there is no once-per-turn or ready restriction on moving. Locations gain their controller lore during the Set step as a rule, not a triggered ability. Alternate and free move costs, and location ability wordings that need vocabulary beyond the relation (granted abilities, cards under a location, ink-drop generation), are deliberately unimplemented and fail loudly.

### Zone-change identity

Official rule [CR 7.1.6](https://lorcana.gg/rules/comprehensive-rules/#r-7-1-6) makes a card leaving play become a new card in its destination zone, while still allowing effects to refer to it. The engine therefore keeps object identity, card identity, and post-zone provenance distinct. A post-zone reference is zone-specific: once another effect moves that card away from the reference's expected zone, the later reference does not chase it through further zones.

### Durations

Official rules [CR 6.1.13](https://lorcana.gg/rules/comprehensive-rules/#r-6-1-13) and [CR 3.4](https://lorcana.gg/rules/comprehensive-rules/#r-3-4) define when “this turn”, “next turn”, “until”, “while”, and “during” effects end. The engine must use typed expiry events rather than a single cleanup flag.

## Official set notes used in design research

These are reference links only. Later rules revisions may supersede older wording.

- [The First Chapter Set Notes](https://cdn.ravensburger.com/lorcana/s1-set-notes-en)
- [Fabled Set Notes](https://disneylorcana.com/en/news/2025/08/2025-8-release-notes-fabled/)
- [Whispers in the Well Set Notes](https://disneylorcana.com/en/news/2025/11/2025-10_release-notes/)
- [Winterspell Set Notes](https://disneylorcana.com/en/news/2026/02/winterspell-release-notes/)
- [Attack of the Vine Set Notes](https://disneylorcana.com/en/news/2026/07/disney-lorcana-tcg-set-release-notes-attack-of-the-vine/)
- [Hyperia City Set Notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/)
- [Official Dual-Ink Cards announcement](https://disneylorcana.com/en/news/2025/02/2025-2-10_dual-ink/)

For card examples, use the [official card gallery](https://cards.disneylorcana.com/en-US/) and current official text. Lorcast was used only as a research inventory tool and is not authoritative.
