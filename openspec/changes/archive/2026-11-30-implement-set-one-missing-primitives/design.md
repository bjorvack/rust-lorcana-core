# Design

## Context

The engine already has typed expressions, explicit resolution continuations, payment planning, generated payment modifiers for static configuration, zone visibility, modifiers, trigger contexts, nested actions, and duration checkpoints. Set 1 authoring exposed gaps where the model or runtime lacks a general primitive. The card catalog itself is not the primary deliverable here; this change supplies the missing machinery that later card batches consume.

Relevant constraints remain: cards are data, runtime behavior must not branch on card IDs, unsupported configured behavior must fail loudly, and all timing follows Comprehensive Rules 2.3.0. Every bug or semantic correction starts with a regression test.

This revision is based on a card-by-card review of the 36 currently Pending Set 1 entries in `cards/sets/set-1-triage.md` and the corresponding rules seams in Comprehensive Rules 2.3.0. One of those cards, Robin Hood – Unrivaled Archer, appears implementable with existing primitives; the other 35 require at least one primitive family in this change.

## Rules findings that constrain the design

- **Cost is not amount paid.** Payment modifiers alter the total amount paid, not the printed cost of the card (CR 1.5.4, CR 4.3.5, CR 4.3.6). Cost filters in queries and triggers must therefore read the card's cost even when a payment reduction or free play was used. This is decisive for Stitch – Rock Star.
- **Prevention wins.** An effect preventing an action supersedes rules and effects allowing it (CR 1.2.2). Quest limiters are checked during quest declaration (CR 4.5.1.2); challenge requirements and limiters are checked during challenge declaration (CR 4.6.4.3).
- **Challenge roles are established at declaration.** The challenging character, challenged object, challenging player, and challenged player are distinct references (CR 4.6.1-4.6.2). “Challenges” and “is challenged” triggers are added after declaration and resolve before damage (CR 4.6.4-4.6.5).
- **Banished cards can remain referenceable.** A card leaving play becomes a new card in its destination zone, but effects may still refer to it (CR 7.1.6). Leave-play triggers see the cards leaving together (CR 7.4.3). CR 4.6.9's Marshmallow/Cheshire Cat example confirms victim-side challenge-banish timing.
- **Static effects are not all the same.** Applied statics affect objects present when the effect resolves; continuous statics can affect later-entering objects or game rules while active (CR 6.4.2.1-6.4.2.3). These must not share one implicit target-capture behavior.
- **Durations can be controller-relative.** “During their next turn” refers to the affected object's controller, not simply “the opponent” or the current active player. Duration semantics come from CR 6.1.13 and turn-boundary ordering from CR 3.4.
- **Floating triggers are rules objects outside the bag.** Steal from the Rich is the explicit CR 6.2.7.1 example: the generated trigger exists for its duration and creates a bag instance each time its condition occurs.
- **Additional inking is not direct insertion.** Additional ink permissions adjust the once-per-turn inking action (CR 4.2.3.1, CR 7.5.5); direct effect insertion does not count toward that action and does not require the inkwell symbol (CR 4.2.3.2, CR 7.5.6).
- **Owner-relative operations matter.** A card shuffled into “its player's deck” uses the card owner's deck, and the owner performs the physical shuffle decision described by CR 1.4.3.
- **Reckless is rules behavior, not merely a displayed keyword.** Once granted, it prevents questing and constrains ending the turn while ready and able to challenge (CR 8.7.1-8.7.4).

## Pending-card blocker matrix

Seam abbreviations:

- **EXPR** — `crates/lorcana-core/src/expression/{values,effects,ability,cost}.rs`
- **RES** — `crates/lorcana-core/src/resolution/machine.rs`
- **STATE** — `crates/lorcana-core/src/state/{game,eval,modifier,payment,queue,zone}.rs`
- **TURN** — `crates/lorcana-core/src/turn/{machine,command}.rs` and `crates/lorcana-core/src/state/planner.rs`

| Pending card | Exact wording anchor | Missing primitive(s) | Primary seam | CR anchors | Regression focus |
|---|---|---|---|---|---|
| Anna – Heir to Arendelle | “doesn't ready at the start of their next turn” | generated `CanReady` rule modifier; controller-aware next-turn duration | EXPR, STATE, TURN | CR 6.1.13, CR 1.2.2, ready-step ordering in CR 3.2 | chosen character stays exerted only through its controller's next ready step |
| Befuddle | “character or item with cost 2 or less” | printed-cost query filter | EXPR, RES | CR 1.5.4, CR 4.3.5 | cost-3 card played at a discount remains illegal |
| Belle – Inventive Engineer | “1 ⬡ less for the next item you play this turn” | generated next-play payment modifier | STATE, TURN | CR 4.3.6 | non-item does not consume; matching item consumes once |
| Belle – Strange but Special | “you may ink an additional card” | additional normal-inking permission | TURN, STATE | CR 4.2.3.1, CR 7.5.5 | one extra ink action; replaying Belle does not reset the turn count; two copies permit a third card |
| Captain Hook – Thinking a Happy Thought | “Characters with cost 3 or less can't challenge this character” | relational challenge limiter using challenger printed cost and protected target | EXPR, STATE, TURN | CR 4.6.4.3, CR 1.2.2 | low-cost character cannot target Hook but can target another legal object |
| Dr. Facilier – Agent Provocateur | “one of your other characters is banished in a challenge … return that card” | victim-side challenge-banish filter; post-zone-change triggering-card reference | EXPR, RES, STATE | CR 7.1.6, CR 7.4.3, CR 4.6.9 | victim returns to hand; banisher does not; effect banishment does not trigger |
| Dr. Facilier's Cards | “less for the next action you play this turn” | generated next-play payment modifier scoped by card kind | STATE, TURN | CR 4.3.6 | character play does not consume; action consumes once |
| Elsa – Ice Surfer | “Whenever you play a character named Anna … can't quest for the rest of this turn” | name-filtered play trigger; generated `CanQuest` this-turn modifier | EXPR, RES, STATE, TURN | CR 4.3.4, CR 4.5.1.2, CR 6.1.13.4 | Anna triggers; another character does not; Elsa cannot quest that turn |
| Elsa – Spirit of Winter | “They can't ready at the start of their next turn” | generated `CanReady` rule modifier; controller-aware duration | EXPR, STATE, TURN | CR 6.1.13, CR 3.2 | both selected targets skip only their controller's next ready step |
| Flynn Rider – Charming Rogue | “Whenever this character is challenged, the challenging player chooses and discards” | defender-side challenge trigger; challenging-player reference | EXPR, RES, TURN | CR 4.6.1-4.6.2, CR 4.6.5, CR 7.3.4 | trigger resolves before damage and correct player discards |
| Frying Pan | “Chosen character can't challenge during their next turn” | generated `CanChallenge` rule modifier; controller-aware duration | EXPR, STATE, TURN | CR 4.6.4.3, CR 6.1.13 | target cannot declare a challenge during its next turn only |
| Gantu – Galactic Federation Captain | “Characters with cost 2 or less can't challenge your characters” | relational challenge limiter scoped to a protected-object query | EXPR, STATE, TURN | CR 4.6.4.3, CR 1.2.2 | low-cost challenger rejected against your characters, not opposing unprotected objects |
| Genie – Powers Unleashed | “you may play an action with cost 5 or less for free” | effect-initiated free play; cost-bounded candidate restriction | EXPR, RES, STATE, TURN | CR 1.5.5.3, CR 4.3.2, CR 1.2.2 | no partial state on decline; prevention still forbids illegal action plays |
| Gramma Tala – Storyteller | “When this character is banished … into your inkwell facedown and exerted” | general source-banished trigger; post-zone source-card reference; explicit exerted inkwell movement | EXPR, RES, STATE | CR 7.1.6, CR 7.5.6, CR 6.3.3 example | effect banishment and challenge banishment both trigger; ink enters facedown/exerted |
| Iago – Loud-Mouthed Parrot | “gains Reckless during their next turn” | generated keyword grant with controller-aware duration | EXPR, STATE, TURN | CR 6.1.13, CR 8.7.1-8.7.4 | Reckless quest/challenge behavior exists only during the affected controller's next turn |
| Jasper – Common Crook | “chosen opposing character can't quest during their next turn” | generated `CanQuest` rule modifier; controller-aware duration | EXPR, STATE, TURN | CR 4.5.1.2, CR 6.1.13 | target cannot quest next turn but can quest before expiry if otherwise legal |
| John Silver – Alien Pirate | “When you play this character and whenever he quests” | independent trigger clauses sharing an effect; generated keyword grant duration | EXPR, RES, STATE | CR 6.2.6, CR 8.7 | play and quest each independently create the same effect |
| Just in Time | “You may play a character with cost 5 or less for free” | optional effect-initiated free play with printed-cost restriction | EXPR, RES, STATE, TURN | CR 1.5.5.3, CR 4.3.2 | candidate legality uses printed cost; declining causes no mutation |
| Lantern | “less for the next character you play this turn” | generated next-play payment modifier scoped by card kind | STATE, TURN | CR 4.3.6 | non-character does not consume; matching free character consumes |
| LeFou – Bumbler | “If you have a character named Gaston in play, you pay 1 ⬡ less to play this character” | conditional self-referential payment modifier evaluated from a non-Play zone | EXPR, STATE, TURN | CR 4.3.6 example | discount applies only to LeFou and only while Gaston is in play |
| Let It Go | “into their player's inkwell facedown and exerted” | owner-relative inkwell destination; explicit exerted movement | EXPR, RES, STATE | CR 7.5.6, CR 7.5.4 | opposing character enters its owner's inkwell facedown/exerted |
| Mad Hatter – Gracious Host | “Whenever this character is challenged” | defender-side challenge trigger precision | EXPR, RES, TURN | CR 4.6.1-4.6.2, CR 4.6.5 | being challenged triggers; challenging another object does not |
| Magic Broom – Bucket Brigade | “shuffle a card from any discard into its player's deck” | owner-relative shuffle destination and actor | EXPR, RES, STATE | CR 1.4.3, CR 7.2 | opponent-owned discard card enters opponent's deck, not controller's deck |
| Marshmallow – Persistent Guardian | “When this character is banished in a challenge … return this card” | victim/self challenge-banish trigger; post-zone self-card reference | EXPR, RES, STATE | CR 4.6.9, CR 7.1.6 | official Cheshire Cat interaction ordering; return card after banishment |
| Maurice – World-Famous Inventor | “2 ⬡ less for the next item you play this turn” | generated next-play payment modifier; item trigger already exists | STATE, TURN | CR 4.3.6 | non-item does not consume; next item receives exactly 2 reduction |
| Mickey Mouse – Artful Rogue | “Whenever you play an action … can't quest during their next turn” | generated `CanQuest` rule modifier; action trigger already exists | EXPR, STATE, TURN | CR 4.5.1.2, CR 6.1.13 | action play creates restriction only for chosen target's next turn |
| Mickey Mouse – Detective | “top card of your deck into your inkwell facedown and exerted” | explicit exerted inkwell movement without reveal | EXPR, RES, STATE | CR 7.5.6, CR 7.5.4 | card enters privately facedown/exerted and cannot pay before readying |
| Mickey Mouse – Wayward Sorcerer | “You pay 1 ⬡ less to play Broom characters” plus “return that card” | continuous static payment modifier; victim post-zone reference | EXPR, STATE, TURN, RES | CR 4.3.6, CR 7.1.6 | discount applies while Mickey is in play; Broom victim returns, non-Broom does not |
| Mulan – Imperial Soldier | “your other characters get +1 ◊ this turn” | applied query-scoped modifier distinct from continuous statics | EXPR, RES, STATE | CR 6.4.2.1-6.4.2.2, CR 6.6.1 | characters entering after resolution do not receive the applied bonus |
| Musketeer Tabard | “one of your characters with Bodyguard is banished” | general banishment trigger filtered by ownership and effective keyword | EXPR, RES, STATE | CR 7.4.3, CR 8.3 | any banishment cause triggers; non-Bodyguard and opposing characters do not |
| One Jump Ahead | “top card of your deck into your inkwell facedown and exerted” | explicit exerted inkwell movement without reveal | EXPR, RES, STATE | CR 7.5.6, CR 7.5.4 | top deck card is not revealed and enters facedown/exerted |
| Robin Hood – Unrivaled Archer | “if an opponent has more cards in their hand than you” | no new primitive identified; existing conditional comparison should encode it | EXPR, RES | CR 6.2.4 | encode outside this primitive change and prove positive/negative hand-count behavior |
| Scar – Shameless Firebrand | “ready your characters with cost 3 or less. They can't quest for the rest of this turn” | printed-cost query over mass targets; generated `CanQuest` this-turn modifier | EXPR, RES, STATE, TURN | CR 4.5.1.2, CR 6.1.13.4 | only cost ≤3 characters ready and exactly those objects are quest-restricted |
| Steal from the Rich | “Whenever one of your characters quests this turn” | floating trigger scoped to controlled characters and this-turn duration | EXPR, RES, STATE | CR 6.2.7.1 | every qualifying quest creates a bag instance until end of turn |
| Stitch – Rock Star | “Whenever you play a character with cost 2 or less” | cost-filtered play trigger; triggering-card reference; printed-cost independence from payment | EXPR, RES, STATE | CR 4.3.5-4.3.6, CR 6.2 | cost-3 character reduced to cost 2 payment does not trigger |
| The Beast is Mine! | “Chosen character gains Reckless during their next turn” | generated keyword grant with controller-aware duration | EXPR, STATE, TURN | CR 6.1.13, CR 8.7 | Reckless behavior starts/ends at affected controller's turn boundary |

## Goals / Non-Goals

**Goals:**

- Add the missing primitive families in small, independently testable batches.
- Keep expression additions typed, additive, serde-versioned by the existing schema validation, and visible in the primitive inventory.
- Route effect-initiated plays through existing turn-action, payment, stack, trigger, and bag machinery rather than implementing a parallel play path.
- Give generated ongoing operations stable identity, provenance, and duration independent of card object lifetimes where required.
- Model rule permissions and prevention at the turn-action/transition seams defined by the Comprehensive Rules.
- Distinguish applied static target capture from continuous target-scope evaluation.
- Provide enough tests for each primitive family that Set 1 card encoding can consume it safely.

**Non-Goals:**

- Completing every remaining Set 1 card or marking catalog cards `Encoded` in this change.
- Implementing later-set-only mechanics unless they are the same primitive needed by Set 1.
- Runtime parsing of card text or wording-driven behavior in the engine.
- UI, networking, or AI decision logic.
- A general replacement-effect engine. No currently Pending Set 1 card requires one; if later analysis finds one, it should be specified separately from these concrete primitives.

## Decisions

### Implement primitive families, not card-shaped patches

Work proceeds by primitive family: trigger predicates and references, static/rule modifiers, generated operations and durations, cost-bounded queries, payment modifiers, effect plays, zone movement/reveal, then final blocker verification. Each family starts with a failing focused regression test using synthetic cards or minimal Set 1 fixtures. A card-specific implementation or a partial no-op is not acceptable.

Alternative considered: encode the remaining cards one at a time and add whatever branch each needs. Rejected because it violates the shared-primitive invariant and would distribute timing and provenance bugs across card-specific code.

### Extend expressions additively and validate loudly

New trigger predicates, query constraints, participant/card references, rule permissions, relational limiter shapes, durations, and effect operations are added as typed variants or explicit fields with backward-compatible defaults where possible. Semantic validation rejects malformed references, impossible target scopes, duplicate source costs, and unsupported combinations. Runtime execution returns the existing typed unsupported/error path rather than silently skipping a clause.

Alternative considered: reuse loose strings or generic key/value payloads. Rejected because it undermines typed validation, replay stability, primitive inventory generation, and the no-runtime-text-parsing rule.

### Keep printed cost and payment amount separate

Queries, trigger filters, and effect-play restrictions use the card definition's cost. Payment modifiers produce a quoted amount paid and may be consumed by a matching play, including a free play, but never mutate the card definition or printed cost. This preserves the Stitch/Lantern interaction described by CR 4.3.6 and the official clarification: reducing payment does not make a cost-3 character a cost-2 character.

Alternative considered: compute effective cost after reductions. Rejected because CR 1.5.4 and CR 4.3.5 explicitly separate cost from amount paid.

### Centralize generated ongoing operations in state

Payment modifiers, continuous modifiers, applied modifiers, rule modifiers, floating triggers, delayed triggers, and similar generated operations need a common state representation or coordinated sibling representations with stable generated-effect identity, source provenance, controller, target scope, creation event, duration, and consumption state. Expiry is evaluated at existing duration checkpoints before game-state checks.

Alternative considered: store only the data needed by each current card. Rejected because Steal from the Rich, Lantern-style reductions, object-linked durations, and delayed triggers share the same lifetime/provenance problem; separate minimal stores would diverge.

### Model applied and continuous generated statics explicitly

Generated effects carry whether their targets are captured once at resolution or continuously evaluated. Characteristic modifiers worded as applying to objects generally capture their target set at resolution, while continuous game-rule or game-state effects can affect later-entering objects. This follows CR 6.4.2.1-6.4.2.3 and prevents Mulan-style bonuses from incorrectly applying to characters played afterward.

Alternative considered: infer behavior only from duration text. Rejected because duration and target-capture semantics are separate axes.

### Evaluate rule modifiers at rules-defined seams

Rule modifiers are typed permissions/preventions rather than fake numeric characteristics. Quest prevention is consulted during quest declaration, challenge prevention during challenge declaration, and readying prevention during the ready step. Prevention supersedes permission under CR 1.2.2. Generated keyword grants such as Reckless reuse the same legality machinery rather than duplicating behavior.

Alternative considered: encode `CanQuest`, `CanChallenge`, and `CanReady` as ordinary numeric modifiers. Rejected because they are rule gates with different evaluation timing, target relationships, and failure behavior.

### Represent relational challenge limiters as pair predicates

Restrictions such as “characters with cost 3 or less can't challenge this character” cannot be evaluated from either object alone. The challenge legality seam evaluates a typed relation over the proposed challenging object and challenged object, with access to printed cost, effective keywords, ownership, and the protected target scope.

Alternative considered: precompute protected or forbidden object sets continuously. Rejected because the restriction depends on the declared pair and can be scoped differently on each side, as Gantu demonstrates.

### Reuse the normal play pipeline for effect-initiated plays

Effects that allow or instruct a player to play a card construct a typed nested play action with restrictions (card selection, cost mode, permissions, and expiry). They enter the existing nested-action/barrier path and quote/plan through the payment algebra. Free play is represented as a play option/payment mode, not by rewriting the printed cost. Declining or having no legal candidate produces no partial payment or zone transition.

Alternative considered: directly move the selected card into play and manually fire events. Rejected because it would bypass cost legality, trigger ordering, stack state, replacement/replay behavior, and payment provenance.

### Make static abilities continuous and source-aware

Static abilities evaluate from current state whenever characteristics, legality, payments, or permissions are queried. Source-aware targeting uses a typed source/self target, distinct from a name query, so duplicate copies do not affect each other. Dynamic amounts are recalculated rather than snapshotted unless the expression explicitly uses a resolved-once value.

Alternative considered: instantiate static modifiers once when the source enters play. Rejected because hand-size, item-count, classification-count, conditional modifiers, and conditional payment discounts must respond continuously to state changes.

### Preserve post-zone-change references as provenance

Trigger contexts may retain a typed reference to the card involved in the triggering zone transition. Resolution can use that reference to find the card in the destination zone when text says “that card” or “this card.” This does not preserve the old in-play object identity; if the card enters play again, it is a new object under CR 7.1.6.

Alternative considered: retain the old object ID and move it between zones. Rejected because object lifetime identity is deliberately separate from stable card-instance identity.

### Represent zone state and visibility explicitly

Movement effects carry destination placement plus explicit visibility and readiness/exertion when the destination supports those states. Reveal remains a separate operation/provenance concept even when it is bundled into movement, because looking at a hidden card, revealing it publicly, and changing zones have different visibility outcomes. Inkwell movement must support facedown/exerted entry without violating inkwell privacy.

Alternative considered: infer visibility and exertion from destination zone alone. Rejected because inkwell cards can be facedown and either ready or exerted, and reveal is event-scoped rather than identical to zone publicity.

### Model owner-relative operations explicitly

Zone operations that say “their player's” or “its player's” resolve ownership from the affected card. The effect controller selects cards only when card text says so; the physical owner/deck owner performs owner-relative manipulation where the rules require it. This is especially important for Magic Broom – Bucket Brigade.

Alternative considered: use the effect controller's zones for all movement. Rejected because it produces incorrect ownership and hidden-information behavior in multiplayer and even two-player games.

## Implementation ordering consequences

1. Trigger/reference precision should precede card batches that depend on banishment and challenge wording.
2. Rule modifiers and controller-aware durations should be implemented together; individually they leave Anna, Elsa, Frying Pan, Iago, Jasper, John Silver, Mickey, and The Beast is Mine only partially correct.
3. Payment modifiers should precede effect-initiated free plays because cost quotation must already distinguish printed cost from amount paid.
4. Floating triggers can be implemented independently through the generated-operation state representation.
5. Inkwell movement can be implemented independently once explicit movement state is represented.
6. Robin Hood – Unrivaled Archer should be encoded in the card-content workflow without waiting for this change.

## Post-implementation blocker re-audit (groups 1–5 complete)

After groups 1–5 landed, the unmatched-wording report (regenerated catalog:
34 Pending) was re-audited card by card against the implemented primitives:

- **Covered by generated drafts** (template match on the exact wording):
  Anna, Belle – Inventive Engineer, Captain Hook – Thinking a Happy
  Thought, Dr. Facilier – Agent Provocateur, Dr. Facilier's Cards, Elsa –
  Spirit of Winter, Flynn Rider – Charming Rogue, Frying Pan, Gantu,
  Genie – Powers Unleashed, Gramma Tala, Iago, Jasper, John Silver,
  Just in Time, Lantern, LeFou, Let It Go, Mad Hatter – Gracious Host,
  Magic Broom – Bucket Brigade, Marshmallow, Maurice, Mickey Mouse –
  Artful Rogue, Mickey Mouse – Detective, Mickey Mouse – Wayward Sorcerer,
  Musketeer Tabard, One Jump Ahead, The Beast is Mine.
- **Encoded with existing primitives but no wording template** — these
  need manual typed encoding in the content workflow, not new engine
  vocabulary: Belle – Strange but Special (additional-ink static, now
  templated), Befuddle (cost-bounded return query), Elsa – Ice Surfer
  (name-filtered play trigger plus a this-turn quest restriction),
  Mulan – Imperial Soldier (applied query-scoped strength modifier),
  Scar – Shameless Firebrand (cost-bounded mass ready plus this-turn
  quest restriction), Steal from the Rich (floating trigger creation),
  Stitch – Rock Star (cost-filtered play trigger), and
  Robin Hood – Unrivaled Archer (hand-count comparison condition;
  its play trigger is now encoded in the card file).
- **Conditional banishment and replacement shapes**: no remaining Set 1
  wording needs conditional banishment or a replacement effect beyond the
  implemented `CreateReplacement`/event-rewrite machinery, so no general
  replacement primitive is required; if a later set exposes one, it should
  be specified separately from this change's concrete primitives.

No card is blocked on a missing primitive after groups 1–5.

## Risks / Trade-offs

- Trigger predicate breadth can overfit Set 1 wording → model event predicates from rules concepts (event kind, actor, object, cause, zone transition, classification) rather than sentence shapes.
- Generated-operation lifetimes interact with replacements, the bag, and turn boundaries → implement expiry at one shared checkpoint and add replay/invariant tests around turn transitions.
- Effect-initiated plays can recursively produce further effects or triggers → use the existing explicit continuation and step-limit machinery; never recurse through host-language calls.
- Static continuous evaluation can become expensive or circular → cache only where invalidation is exact, prohibit dependency cycles loudly, and keep evaluation deterministic.
- Controller-relative durations can be wrong in multiplayer if stored only as “opponent” → retain or derive the affected controller at application time and test multiplayer ordering.
- Reveal and private inspection can leak hidden information through snapshots or logs → extend view filtering and event provenance together, with visibility regression tests.
- The primitive surface may grow faster than Set 1 needs → implement only families tied to pending Set 1 cards, in dependency order.

## Migration Plan

1. Land each primitive family behind typed schema validation and regression tests.
2. Update the primitive inventory and relevant design docs in the same batch.
3. Regenerate card drafts only after a primitive family is complete; apply new encodings in the existing Set 1 content workflow rather than this primitive change.
4. Encode Robin Hood – Unrivaled Archer independently because no new primitive is required.
5. Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh` before completion.

Rollback is ordinary git reversion of the primitive batch; no persistent external data migration exists.
