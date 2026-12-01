## A Whole New World

- id: `a-whole-new-world`
- status: Authored
- draft (Effects): `PhasedForEachPlayer(players: All, phases: [Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: Iterated, card_type: Any), quantity: AllMatching, chooser: Specific(Iterated))), Draw(player: Iterated, count: Fixed(7))])`
- ability (static): static — A character with cost 5 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Each player discards their hand and draws 7 cards.
- official clarification: Q: What happens if someone plays A Whole New World when all players have fewer than 7 cards left in their deck?
A: The active player resolves first, so that player would lose the game.

## Aladdin – Heroic Outlaw

- id: `aladdin-heroic-outlaw`
- status: Authored
- keywords: Shift (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: Banisher), effect: Sequence([GainLore(player: You, amount: Fixed(2)), ForEachPlayer(players: AllOpponents, effect: LoseLore(player: Iterated, amount: Fixed(2)))]), guard: Some(Predicate(ControllerIsActive)), resolution_condition: Some(Predicate(ControllerIsActive))))`
- ability (triggered): DARING EXPLOIT — During your turn, whenever this character banishes another character in a challenge, you gain 2 lore and each opponent loses 2 lore.

## Aladdin – Prince Ali

- id: `aladdin-prince-ali`
- status: Authored
- keywords: Ward (authored)

## Aladdin – Street Rat

- id: `aladdin-street-rat`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: ForEachPlayer(players: AllOpponents, effect: LoseLore(player: Iterated, amount: Fixed(1)))))`
- ability (triggered): IMPROVISE — When you play this character, each opponent loses 1 lore.

## Anna – Heir to Arendelle

- id: `anna-heir-to-arendelle`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: CanReady, amount: Resolved(Fixed(0)), operation: Set, duration: DuringNextTurnOfTargetController)]), guard: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Elsa", mode: PrintedName)))))), resolution_condition: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Elsa", mode: PrintedName))))))))`
- ability (triggered): LOVING HEART — When you play this character, if you have a character named Elsa in play, choose an opposing character. The chosen character doesn't ready at the start of their next turn.
- official clarification: Q: Say I have an Elsa in play and I choose a ready character for Anna - Heir to Arendelle's ability Loving Heart. If that chosen character is exerted later in the turn, will they stay exerted during the start of the next turn?
A: Yes, the chosen character will stay exerted by Anna's effect.

## Ariel – On Human Legs

- id: `ariel-on-human-legs`
- status: Authored
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Prevent(target: Source, permission: SingSongs)))`
- ability (static): VOICELESS — This character can't ⟳ to sing songs.

## Ariel – Spectacular Singer

- id: `ariel-spectacular-singer`
- status: Authored
- keywords: Singer (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([LookAt(from: TopOfDeck(count: 4, owner: You), quantity: AllMatching, chooser: Controller, bind: "looked"), Select(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Song, filter_group: Some("looked")), quantity: UpTo(1), visibility: PrivateToChooser), bind: "taken"), Reveal(from: Group("taken"), visibility: Public), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("taken")), quantity: AllMatching), destination: Hand, placement: Top, destination_owner: EffectController), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked"), group: Some(GroupFilter(group: "taken", require_member: false))), quantity: AllMatching), destination: Deck, placement: Bottom, destination_owner: EffectController)])))`
- ability (triggered): MUSICAL DEBUT — When you play this character, look at the top 4 cards of your deck. You may reveal a song card and put it into your hand. Put the rest on the bottom of your deck in any order.

## Ariel – Whoseit Collector

- id: `ariel-whoseit-collector`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CardPlayed(kind: Item, player: You), effect: Optional(effect: Ready(target: Source), bind_outcome: None)))`
- ability (triggered): LOOK AT THIS STUFF — Whenever you play an item, you may ready this character.

## Aurora – Briar Rose

- id: `aurora-briar-rose`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(2)), operation: Subtract, duration: ThisTurn)])))`
- ability (triggered): DISARMING BEAUTY — When you play this character, chosen character gets -2 ¤ this turn.

## Aurora – Dreaming Guardian

- id: `aurora-dreaming-guardian`
- status: Authored
- keywords: Shift (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Query(CardQuery(zone: Play, owner: You, card_type: Character, exclude: Some(Source))), keyword: Ward)))`
- ability (static): PROTECTIVE EMBRACE — Your other characters gain Ward. (Opponents can't choose them except to challenge.)

## Be Our Guest

- id: `be-our-guest`
- status: Authored
- draft (Effects): `Sequence([LookAt(from: TopOfDeck(count: 4, owner: You), quantity: AllMatching, chooser: Controller, bind: "looked"), Select(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Character, filter_group: Some("looked")), quantity: UpTo(1), visibility: PrivateToChooser), bind: "taken"), Reveal(from: Group("taken"), visibility: Public), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("taken")), quantity: AllMatching), destination: Hand, placement: Top, destination_owner: EffectController), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked"), group: Some(GroupFilter(group: "taken", require_member: false))), quantity: AllMatching), destination: Deck, placement: Bottom, destination_owner: EffectController)])`
- ability (static): static — A character with cost 2 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Look at the top 4 cards of your deck. You may reveal a
character card and put it into your hand. Put the rest
on the bottom of your deck in any order.

## Be Prepared

- id: `be-prepared`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: AllMatching), bind: "chosen"), Banish(target: Referenced(Binding("chosen")))])`
- ability (static): static — A character with cost 7 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Banish all characters.

## Beast – Hardheaded

- id: `beast-hardheaded`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Item), quantity: Exactly(1)), bind: "chosen"), Banish(target: Referenced(Binding("chosen")))]), bind_outcome: None)))`
- ability (triggered): BREAK — When you play this character, you may banish chosen item.

## Beast – Wolfsbane

- id: `beast-wolfsbane`
- status: Authored
- keywords: Rush (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character, state: Some(Damaged)), quantity: AllMatching), bind: "exerted"), Exert(target: Binding("exerted"))])))`
- ability (triggered): ROAR — When you play this character, exert all opposing damaged characters.

## Beast's Mirror

- id: `beasts-mirror`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "show_me", cost: All([ExertSource, Ink(Fixed(3))]), effect: If(condition: Predicate(ValueComparison(left: Count(Query(CardQuery(zone: Hand, owner: You, card_type: Any))), op: Equal, right: Fixed(0))), then_effect: Draw(player: You, count: Fixed(1)), else_effect: None)))`
- ability (activated): SHOW ME — If you have no cards in your hand, draw a card.

## Befuddle

- id: `befuddle`
- status: Pending
- effect: Return chosen character or item with cost 2 or less to
their player's hand.
- errata history: Card Text
Printed text:
Return a character or item with cost 2 or less to their player's hand.
Updated text:
Return chosen character or item with cost 2 or less to their player's hand.

## Belle – Inventive Engineer

- id: `belle-inventive-engineer`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: CreatePaymentReduction(amount: Fixed(1), kind: Some(Item), duration: ThisTurn)))`
- ability (triggered): TINKER — Whenever this character quests, you pay 1 ⬡ less for the next item you play this turn.

## Belle – Strange but Special

- id: `belle-strange-but-special`
- status: Authored
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: AdditionalInk(player: You, amount: 1), condition: Some(Predicate(ControllerIsActive))))`
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Characteristic(target: Source, characteristic: Lore, operation: Add, amount: Fixed(4)), condition: Some(Predicate(ValueComparison(left: Count(Query(CardQuery(zone: Inkwell, owner: You, card_type: Any))), op: GreaterOrEqual, right: Fixed(10))))))`
- ability (static): READ A BOOK — During your turn, you may ink an additional card.
- ability (static): MY FAVORITE PART! — While you have 10 or more cards in your inkwell, this character gets +4 ◊.
- official clarification: Q: When I use Belle - Strange but Special's Read a Book ability, can I place any card into my inkwell or does it need to have the inkwell icon?
A: Belle's Read A Book ability only allows you to put another card into your inkwell; it doesn't override any other rules of the normal process of adding a card to your inkwell. The card must have the inkwell icon and you must show it to all players before putting it in your inkwell.

## Break

- id: `break`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Item), quantity: Exactly(1)), bind: "chosen"), Banish(target: Referenced(Binding("chosen")))])`
- effect: Banish chosen item.

## Captain Hook – Captain of the Jolly Roger

- id: `captain-hook-captain-of-the-jolly-roger`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Action, name: Some(NameFilter(name: "Fire the Cannons!", mode: PrintedName))), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): DOUBLE THE POWDER! — When you play this character, you may return an action card named Fire the Cannons! from your discard to your hand.

## Captain Hook – Forceful Duelist

- id: `captain-hook-forceful-duelist`
- status: Authored
- keywords: Challenger (authored)

## Captain Hook – Ruthless Pirate

- id: `captain-hook-ruthless-pirate`
- status: Authored
- keywords: Rush (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Query(CardQuery(zone: Play, owner: Opponent, card_type: Character, keyword: Some(Evasive))), keyword: Reckless), condition: Some(Predicate(SourceState(Exerted)))))`
- ability (static): YOU COWARD! — While this character is exerted, opposing characters with Evasive gain Reckless. (They can't quest and must challenge if able.)

## Captain Hook – Thinking a Happy Thought

- id: `captain-hook-thinking-a-happy-thought`
- status: Pending
- keywords: Shift, Challenger (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: PreventChallenge(challenger: CardQuery(zone: Play, owner: Any, card_type: Character, cost: Some(PrintedCostFilter(op: LessOrEqual, value: 3))), protected: Source)))`
- ability (static): STOLEN DUST — Characters with cost 3 or less can't challenge this character.

## Cheshire Cat – Not All There

- id: `cheshire-cat-not-all-there`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: DefenderVictim), effect: Banish(target: Referenced(TriggeringChallengeBanisher))))`
- ability (triggered): LOSE SOMETHING? — When this character is challenged and banished, banish the challenging character.
- official clarification: Q: Are abilities on characters that occur when they're banished in a challenge considered to happen during the challenge?
A: Abilities on characters that occur when they are banished in a challenge happen during that challenge.
Example: Marshmallow - Persistent Guardian has an ability that reads, "When this character is banished in a challenge, you may return this card to your hand," and Cheshire Cat - Not All There has an ability that reads, "When this character is challenged and banished, banish the challenging character."
If a player challenges and banishes Cheshire Cat with Marshmallow, the Cheshire Cat's ability would banish Marshmallow during the challenge, allowing the challenging player to return Marshmallow to their hand.

## Chief Tui – Respected Leader

- id: `chief-tui-respected-leader`
- status: Authored
- keywords: Support (authored)
- errata history: Support
The correct wording is "another chosen character's ¤."

## Cinderella – Gentle and Kind

- id: `cinderella-gentle-and-kind`
- status: Authored
- keywords: Singer (authored)
- draft (Abilities): `Activated(ActivatedAbility(id: "a_wonderful_dream", cost: ExertSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character, classifications: Some(["Princess"])), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(3)))])))`
- ability (activated): A WONDERFUL DREAM — Remove up to 3 damage from chosen Princess character.

## Coconut Basket

- id: `coconut-basket`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CardPlayed(kind: Character, player: You), effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(2)))]), bind_outcome: None)))`
- ability (triggered): CONSIDER THE COCONUT — Whenever you play a character, you may remove up to 2 damage from chosen character.

## Control Your Temper!

- id: `control-your-temper`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(2)), operation: Subtract, duration: ThisTurn)])`
- effect: Chosen character gets -2 ¤ this turn.

## Cruella De Vil – Miserable as Usual

- id: `cruella-de-vil-miserable-as-usual`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: DefenderVictim), effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): YOU'LL BE SORRY! — When this character is challenged and banished, you may return chosen character to their player's hand.

## Cut to the Chase

- id: `cut-to-the-chase`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Rush, duration: ThisTurn)])`
- effect: Chosen character gains Rush this turn. (They can
challenge the turn they're played.)

## Develop Your Brain

- id: `develop-your-brain`
- status: Authored
- draft (Effects): `Sequence([LookAt(from: TopOfDeck(count: 2, owner: You), quantity: AllMatching, chooser: Controller, bind: "looked"), Select(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked")), quantity: UpTo(1), visibility: PrivateToChooser), bind: "taken"), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("taken")), quantity: AllMatching), destination: Hand, placement: Top, destination_owner: EffectController), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked"), group: Some(GroupFilter(group: "taken", require_member: false))), quantity: AllMatching), destination: Deck, placement: Bottom, destination_owner: EffectController)])`
- effect: Look at the top 2 cards of your deck. Put one into your
hand and the other on the bottom of the deck.
- official clarification: Q: What happens if a card tells me to perform an action and I can't do everything it tells me to do?
A: If a card says to perform an action, do as much as you can to fulfill the requirements. This does NOT apply to actions that are part of a cost.
Example: Develop Your Brain says "Look at the top 2 cards of your deck. Put one into your hand and the other on the bottom of the deck." If you only have one card left in your deck, you look at that card and then put it in your hand.

## Dinglehopper

- id: `dinglehopper`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "straighten_hair", cost: ExertSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(1)))])))`
- ability (activated): STRAIGHTEN HAIR — Remove up to 1 damage from chosen character.

## Do It Again!

- id: `do-it-again`
- status: Authored
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Action), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)`
- effect: Return an action card from your discard to your hand.

## Donald Duck – Musketeer

- id: `donald-duck-musketeer`
- status: Authored
- keywords: Bodyguard (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Query(CardQuery(zone: Play, owner: You, card_type: Character, classifications: Some(["Musketeer"]))), keyword: Evasive), condition: Some(Predicate(ControllerIsActive))))`
- ability (static): STAY ALERT! — During your turn, your Musketeer characters gain Evasive. (They can challenge characters with Evasive.)

## Donald Duck – Strutting His Stuff

- id: `donald-duck-strutting-his-stuff`
- status: Authored
- keywords: Ward (authored)

## Dr. Facilier – Agent Provocateur

- id: `dr-facilier-agent-provocateur`
- status: Pending
- keywords: Shift (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: AnotherControlledVictim), effect: Optional(effect: MoveReferencedCards(reference: TriggeringCard, destination: Hand, placement: Top, destination_owner: CardOwner, reveal: false, enter_exerted: false), bind_outcome: None)))`
- ability (triggered): INTO THE SHADOWS — Whenever one of your other characters is banished in a challenge, you may return that card to your hand.
- official clarification: Q. If I control Dr. Facilier - Agent Provocateur and one of my Floodborn characters who used their Shift ability to be played on top of another card is banished in a challenge, do all cards in the stack go back to my hand?
A. No. Because the stack of cards all go to your discard pile first and become separate cards, you could only return the top card of the stack to your hand.

## Dr. Facilier – Charlatan

- id: `dr-facilier-charlatan`
- status: Authored
- keywords: Challenger (authored)

## Dr. Facilier – Remarkable Gentleman

- id: `dr-facilier-remarkable-gentleman`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CardPlayed(kind: Song, player: You), effect: Optional(effect: Sequence([LookAt(from: TopOfDeck(count: 2, owner: You), quantity: AllMatching, chooser: Controller, bind: "looked"), Select(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked")), quantity: Exactly(1), visibility: PrivateToChooser), bind: "top_card"), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("top_card")), quantity: AllMatching), destination: Deck, placement: Top, destination_owner: EffectController), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked"), group: Some(GroupFilter(group: "top_card", require_member: false))), quantity: AllMatching), destination: Deck, placement: Bottom, destination_owner: EffectController)]), bind_outcome: None)))`
- ability (triggered): DREAMS MADE REAL — Whenever you play a song, you may look at the top 2 cards of your deck. Put one on the top of your deck and the other on the bottom.
- official clarification: Q: If I play the action Friends on the Other Side while I have Dr. Facilier - Remarkable Gentleman in play, will I draw the 2 cards from my deck before resolving his Dreams Made Real ability?
A: Dr. Facilier's effect will not occur until after you fully resolve the text on Friends on the Other Side.

## Dr. Facilier's Cards

- id: `dr-faciliers-cards`
- status: Pending
- draft (Abilities): `Activated(ActivatedAbility(id: "the_cards_will_tell", cost: ExertSource, effect: CreatePaymentReduction(amount: Fixed(1), kind: Some(Action), duration: ThisTurn)))`
- ability (activated): THE CARDS WILL TELL — You pay 1 ⬡ less for the next action you play this turn.

## Dragon Fire

- id: `dragon-fire`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Banish(target: Referenced(Binding("chosen")))])`
- effect: Banish chosen character.

## Elsa – Ice Surfer

- id: `elsa-ice-surfer`
- status: Pending
- ability (triggered): THAT'S NO BLIZZARD — Whenever you play a character named Anna, ready this character. This character can't quest for the rest of this turn.

## Elsa – Snow Queen

- id: `elsa-snow-queen`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "freeze", cost: ExertSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Exert(target: Binding("chosen"))])))`
- ability (activated): FREEZE — Exert chosen opposing character.

## Elsa – Spirit of Winter

- id: `elsa-spirit-of-winter`
- status: Pending
- keywords: Shift (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: UpTo(2)), bind: "chosen"), Exert(target: Binding("chosen")), ApplyModifier(target: Binding("chosen"), characteristic: CanReady, amount: Resolved(Fixed(0)), operation: Set, duration: DuringNextTurnOfTargetController)])))`
- ability (triggered): DEEP FREEZE — When you play this character, exert up to 2 chosen characters. They can't ready at the start of their next turn.
- official clarification: Q: If I use Elsa - Spirit of Winter's ability Deep Freeze to exert 2 characters, can those characters be readied with an ability or effect such as Fan the Flames on their next turn?
A: Characters exerted with the ability Deep Freeze can be readied by Fan the Flames and similar abilities.

## Eye of the Fates

- id: `eye-of-the-fates`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "see_the_future", cost: ExertSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Lore, amount: Resolved(Fixed(1)), operation: Add, duration: ThisTurn)])))`
- ability (activated): SEE THE FUTURE — Chosen character gets +1 ◊ this turn.

## Fan the Flames

- id: `fan-the-flames`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Ready(target: Binding("chosen")), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: ThisTurn)])`
- effect: Ready chosen character. They can't quest for the rest
of this turn.
- official clarification: Q: If I use Elsa - Spirit of Winter's ability Deep Freeze to exert 2 characters, can those characters be readied with an ability or effect such as Fan the Flames on their next turn?
A: Characters exerted with the ability Deep Freeze can be readied by Fan the Flames and similar abilities.

## Fire the Cannons!

- id: `fire-the-cannons`
- status: Authored
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(2)))`
- effect: Deal 2 damage to chosen character.

## Fishbone Quill

- id: `fishbone-quill`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "go_ahead_and_sign", cost: ExertSource, effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Hand, owner: You, card_type: Any), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner)))`
- ability (activated): GO AHEAD AND SIGN — Put any card from your hand into your inkwell facedown.
- official clarification: Q: If I use the ability of Fishbone Quill to put a card from my hand into my inkwell, should I show my opponent the card I choose?
A: No. If an ability lets you put any card into an inkwell (regardless of whether it has an inkwell icon), you don't show the card to opponents.

## Flotsam – Ursula's Spy

- id: `flotsam-ursulas-spy`
- status: Authored
- keywords: Rush (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Query(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Jetsam", mode: PrintedName)))), keyword: Rush)))`
- ability (static): DEXTEROUS LUNGE — Your characters named Jetsam gain Rush.

## Flynn Rider – Charming Rogue

- id: `flynn-rider-charming-rogue`
- status: Pending
- ability (triggered): HERE COMES THE SMOLDER — Whenever this character is challenged, the challenging player chooses and discards a card.
- official clarification: Q: I have 2 cards in my hand. My Jafar - Keeper of Secrets challenges an opposing Flynn Rider - Charming Rogue. When do I use Flynn Rider's Here Comes the Smolder ability? How much damage will Flynn Rider take from the challenge, considering Jafar's ability Hidden Wonders?
A: You use Flynn Rider - Charming Rogue's Here Comes the Smolder ability as soon as he's chosen for an opposing character's challenge. This means the challenging player must discard a card before any damage from the challenge is dealt to either character. In this case, you'll have to discard 1 of your 2 cards, so you'll have 1 card left. Jafar - Keeper of Secret's ability increases his Strength by the amount equal to the number of cards in your hand, so Jafar will have 1 Strength when he deals damage to Flynn Rider.

## Freeze

- id: `freeze`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Exert(target: Binding("chosen"))])`
- effect: Exert chosen opposing character.
- official clarification: Q: If I use Freeze and choose to exert my opponent's The Queen - Wicked and Vain, will The Queen's exert ability I Summon Thee allow me to draw a card?
A: No. When an ability has a cost, the card's player must pay that cost in order to use the ability. If another effect exerts The Queen, you don't get to draw the card from I Summon Thee. Additionally, you won't be able to use that ability until The Queen is readied.

## Friends on the Other Side

- id: `friends-on-the-other-side`
- status: Authored
- draft (Effects): `Draw(player: You, count: Fixed(2))`
- ability (static): static — A character with cost 3 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Draw 2 cards.

## Frying Pan

- id: `frying-pan`
- status: Pending
- draft (Abilities): `Activated(ActivatedAbility(id: "clang", cost: BanishSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: CanChallenge, amount: Resolved(Fixed(0)), operation: Set, duration: DuringNextTurnOfTargetController)])))`
- ability (activated): CLANG! — Chosen character can't challenge during their next turn.

## Gantu – Galactic Federation Captain

- id: `gantu-galactic-federation-captain`
- status: Pending
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: PreventChallenge(challenger: CardQuery(zone: Play, owner: Any, card_type: Character, cost: Some(PrintedCostFilter(op: LessOrEqual, value: 2))), protected: Query(CardQuery(zone: Play, owner: You, card_type: Character)))))`
- ability (static): UNDER ARREST — Characters with cost 2 or less can't challenge your characters.

## Gaston – Arrogant Hunter

- id: `gaston-arrogant-hunter`
- status: Authored
- keywords: Reckless (authored)

## Genie – On the Job

- id: `genie-on-the-job`
- status: Authored
- keywords: Evasive (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): DISAPPEAR — When you play this character, you may return chosen character to their player's hand.

## Genie – Powers Unleashed

- id: `genie-powers-unleashed`
- status: Pending
- keywords: Shift, Evasive (authored)
- ability (triggered): PHENOMENAL COSMIC POWER! — Whenever this character quests, you may play an action with cost 5 or less for free.

## Goofy – Daredevil

- id: `goofy-daredevil`
- status: Authored
- keywords: Evasive (authored)

## Goofy – Musketeer

- id: `goofy-musketeer`
- status: Authored
- keywords: Bodyguard (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: You, card_type: Character, classifications: Some(["Musketeer"])), quantity: AllMatching), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(2)))]), bind_outcome: None)))`
- ability (triggered): AND TWO FOR TEA! — When you play this character, you may remove up to 2 damage from each of your Musketeer characters.

## Grab Your Sword

- id: `grab-your-sword`
- status: Authored
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: AllMatching)), amount: Exactly(Fixed(2)))`
- ability (static): static — A character with cost 5 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Deal 2 damage to each opposing character.

## Gramma Tala – Storyteller

- id: `gramma-tala-storyteller`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanished(filter: BanishedCardFilter(source: Source)), effect: Optional(effect: MoveReferencedCards(reference: TriggeringCard, destination: Inkwell, placement: Top, destination_owner: CardOwner, reveal: false, enter_exerted: true), bind_outcome: None)))`
- ability (triggered): I WILL BE WITH YOU — When this character is banished, you may put this card into your inkwell facedown and exerted.
- official clarification: Q. When more than one effect happens at the same time, what order do they resolve in?
A. If multiple effects of yours happen at the same time during your turn, you choose the order in which they occur, then resolve the effects in that order. After that, each other player resolves their effects in turn, starting with the player to your left.
Example: If you have Dr. Facilier - Agent Provocateur in play and your Gramma Tala - Storyteller is challenged and banished, you choose whether to return the Gramma Tala card to your hand or put it into your inkwell.

## Hades – Infernal Schemer

- id: `hades-infernal-schemer`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): IS THERE A DOWNSIDE TO THIS? — When you play this character, you may put chosen opposing character into their player's inkwell facedown.

## Hades – King of Olympus

- id: `hades-king-of-olympus`
- status: Authored
- keywords: Shift (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Characteristic(target: Source, characteristic: Lore, operation: Add, amount: Count(Query(CardQuery(zone: Play, owner: You, card_type: Character, classifications: Some(["Villain"]), exclude: Some(Source)))))))`
- ability (static): SINISTER PLOT — This character gets +1 ◊ for each other Villain character you have in play.

## Hades – Lord of the Underworld

- id: `hades-lord-of-the-underworld`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Character), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)))`
- ability (triggered): WELL OF SOULS — When you play this character, return a character card from your discard to your hand.

## Hakuna Matata

- id: `hakuna-matata`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: You, card_type: Character), quantity: AllMatching), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(3)))])`
- ability (static): static — A character with cost 4 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Remove up to 3 damage from each of your characters.

## Hans – Thirteenth in Line

- id: `hans-thirteenth-in-line`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Optional(effect: DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(1))), bind_outcome: None)))`
- ability (triggered): STAGE A LITTLE ACCIDENT — Whenever this character quests, you may deal 1 damage to chosen character.

## He's Got a Sword!

- id: `hes-got-a-sword`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(2)), operation: Add, duration: ThisTurn)])`
- effect: Chosen character gets +2 ¤ this turn.

## Healing Glow

- id: `healing-glow`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(2)))])`
- effect: Remove up to 2 damage from chosen character.

## HeiHei – Boat Snack

- id: `heihei-boat-snack`
- status: Authored
- keywords: Support (authored)
- errata history: Support
The correct wording is "another chosen character's ¤."

## Hercules – True Hero

- id: `hercules-true-hero`
- status: Authored
- keywords: Bodyguard (authored)

## Iago – Loud-Mouthed Parrot

- id: `iago-loud-mouthed-parrot`
- status: Pending
- draft (Abilities): `Activated(ActivatedAbility(id: "you_got_a_problem", cost: ExertSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Reckless, duration: DuringNextTurnOfTargetController)])))`
- ability (activated): YOU GOT A PROBLEM? — Chosen character gains Reckless during their next turn. (They can't quest and must challenge if able.)

## If It's Not Baroque

- id: `if-its-not-baroque`
- status: Authored
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Item), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)`
- effect: Return an item card from your discard to your hand.

## Jafar – Keeper of Secrets

- id: `jafar-keeper-of-secrets`
- status: Authored
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Characteristic(target: Source, characteristic: Strength, operation: Add, amount: Count(Query(CardQuery(zone: Hand, owner: You, card_type: Any))))))`
- ability (static): HIDDEN WONDERS — This character gets +1 ¤ for each card in your hand.
- official clarification: Q: I have 2 cards in my hand. My Jafar - Keeper of Secrets challenges an opposing Flynn Rider - Charming Rogue. When do I use Flynn Rider's Here Comes the Smolder ability? How much damage will Flynn Rider take from the challenge, considering Jafar's ability Hidden Wonders?
A: You use Flynn Rider - Charming Rogue's Here Comes the Smolder ability as soon as he's chosen for an opposing character's challenge. This means the challenging player must discard a card before any damage from the challenge is dealt to either character. In this case, you'll have to discard 1 of your 2 cards, so you'll have 1 card left. Jafar - Keeper of Secret's ability increases his Strength by the amount equal to the number of cards in your hand, so Jafar will have 1 Strength when he deals damage to Flynn Rider.

## Jafar – Wicked Sorcerer

- id: `jafar-wicked-sorcerer`
- status: Authored
- keywords: Challenger (authored)

## Jasmine – Queen of Agrabah

- id: `jasmine-queen-of-agrabah`
- status: Authored
- keywords: Shift (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: You, card_type: Character), quantity: AllMatching), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(2)))]), bind_outcome: None)))`
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: You, card_type: Character), quantity: AllMatching), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(2)))]), bind_outcome: None)))`
- ability (triggered): CARETAKER — When you play this character and whenever she quests, you may remove up to 2 damage from each of your characters.

## Jasper – Common Crook

- id: `jasper-common-crook`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: DuringNextTurnOfTargetController)])))`
- ability (triggered): PUPPYNAPPING — Whenever this character quests, chosen opposing character can't quest during their next turn.

## Jetsam – Ursula's Spy

- id: `jetsam-ursulas-spy`
- status: Authored
- keywords: Evasive (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Query(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Flotsam", mode: PrintedName)))), keyword: Evasive)))`
- ability (static): SINISTER SLITHER — Your characters named Flotsam gain Evasive.

## John Silver – Alien Pirate

- id: `john-silver-alien-pirate`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Reckless, duration: DuringNextTurnOfTargetController)])))`
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Reckless, duration: DuringNextTurnOfTargetController)])))`
- ability (triggered): PICK YOUR FIGHTS — When you play this character and whenever he quests, chosen opposing character gains Reckless during their next turn. (They can't quest and must challenge if able.)

## Just in Time

- id: `just-in-time`
- status: Pending
- draft (Effects): `Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Hand, owner: You, card_type: Character, cost: Some(PrintedCostFilter(op: LessOrEqual, value: 5))), quantity: Exactly(1)), bind: "chosenplay"), PlayCards(cards: Binding("chosenplay"), player: You, cost: Free, restrictions: EffectPlayRestrictions(kind: Some(Character), printed_cost: Some(PrintedCostFilter(op: LessOrEqual, value: 5))))]), bind_outcome: None)`
- effect: You may play a character with cost 5 or less for free.

## Kuzco – Temperamental Emperor

- id: `kuzco-temperamental-emperor`
- status: Authored
- keywords: Ward (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: DefenderVictim), effect: Optional(effect: Banish(target: Referenced(TriggeringChallengeBanisher)), bind_outcome: None)))`
- ability (triggered): NO TOUCHY! — When this character is challenged and banished, you may banish the challenging character.

## Lady Tremaine – Wicked Stepmother

- id: `lady-tremaine-wicked-stepmother`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Action), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): DO IT AGAIN! — When you play this character, you may return an action card from your discard to your hand.

## Lantern

- id: `lantern`
- status: Pending
- draft (Abilities): `Activated(ActivatedAbility(id: "birthday_lights", cost: ExertSource, effect: CreatePaymentReduction(amount: Fixed(1), kind: Some(Character), duration: ThisTurn)))`
- ability (activated): BIRTHDAY LIGHTS — You pay 1 ⬡ less for the next character you play this turn.
- official clarification: Q: Say I have Stitch - Rock Star in play and a cost 3 character in my hand. If I use Lantern so I can pay 1 ⬡ less to play that character, can I then exert them to draw a card?
A: It's not the cost of the character you play that's reduced by Lantern; it's the amount you have to pay. The new character's cost would still be 3, so they wouldn't qualify to be a fan of Stitch.

## LeFou – Bumbler

- id: `lefou-bumbler`
- status: Pending
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: PaymentReduction(target: ThisCard, amount: Fixed(1)), condition: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Gaston", mode: PrintedName))))))))`
- ability (static): LOYAL — If you have a character named Gaston in play, you pay 1 ⬡ less to play this character.

## LeFou – Instigator

- id: `lefou-instigator`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Ready(target: Binding("chosen")), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: ThisTurn)])))`
- ability (triggered): FAN THE FLAMES — When you play this character, ready chosen character. They can't quest for the rest of this turn.

## Let It Go

- id: `let-it-go`
- status: Pending
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner, enter_exerted: true)`
- ability (static): static — A character with cost 5 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Put chosen character into their player's inkwell facedown and
exerted.

## Mad Hatter – Gracious Host

- id: `mad-hatter-gracious-host`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ChallengeDeclared(participation: Defender), effect: Optional(effect: Draw(player: You, count: Fixed(1)), bind_outcome: None)))`
- ability (triggered): TEA PARTY — Whenever this character is challenged, you may draw a card.

## Magic Broom – Bucket Brigade

- id: `magic-broom-bucket-brigade`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Search(from: Zone(zone: Discard, owner: Any), query: CardQuery(zone: Discard, owner: Any, card_type: Any), quantity: Exactly(1), reveal: false, destination: Deck, placement: Top, destination_owner: CardOwner, enter_exerted: false, bind: Some("shuffled")), Shuffle(zone: Deck, owner: BoundCardOwners("shuffled"))]), bind_outcome: None)))`
- ability (triggered): SWEEP — When you play this character, you may shuffle a card from any discard into its player's deck.
- official clarification: Q: If I have 2 copies of Mickey Mouse - Wayward Sorcerer in play, will my Magic Broom - Bucket Brigade cost 1 ⬡ less or 2 ⬡ less?
A: Your Magic Broom will cost 2 ⬡ less, 1 ⬡ for each copy of Mickey Mouse - Wayward Sorcerer.

## Magic Golden Flower

- id: `magic-golden-flower`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "healing_pollen", cost: BanishSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(3)))])))`
- ability (activated): HEALING POLLEN — Remove up to 3 damage from chosen character.

## Magic Mirror

- id: `magic-mirror`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "speak", cost: All([ExertSource, Ink(Fixed(4))]), effect: Draw(player: You, count: Fixed(1))))`
- ability (activated): SPEAK! — Draw a card.

## Maleficent – Monstrous Dragon

- id: `maleficent-monstrous-dragon`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Banish(target: Referenced(Binding("chosen")))]), bind_outcome: None)))`
- ability (triggered): DRAGON FIRE — When you play this character, you may banish chosen character.

## Maleficent – Sorceress

- id: `maleficent-sorceress`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Draw(player: You, count: Fixed(1)), bind_outcome: None)))`
- ability (triggered): CAST MY SPELL! — When you play this character, you may draw a card.

## Marshmallow – Persistent Guardian

- id: `marshmallow-persistent-guardian`
- status: Pending
- ability (triggered): DURABLE — When this character is banished in a challenge, you may return this card to your hand.
- official clarification: Q: Are abilities on characters that occur when they're banished in a challenge considered to happen during the challenge?
A: Abilities on characters that occur when they are banished in a challenge happen during that challenge.
Example: Marshmallow - Persistent Guardian has an ability that reads, "When this character is banished in a challenge, you may return this card to your hand," and Cheshire Cat - Not All There has an ability that reads, "When this character is challenged and banished, banish the challenging character."
If a player challenges and banishes Cheshire Cat with Marshmallow, the Cheshire Cat's ability would banish Marshmallow during the challenge, allowing the challenging player to return Marshmallow to their hand.

## Maui – Hero to All

- id: `maui-hero-to-all`
- status: Authored
- keywords: Rush, Reckless (authored)

## Maurice – World-Famous Inventor

- id: `maurice-world-famous-inventor`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: CreatePaymentReduction(amount: Fixed(2), kind: Some(Item), duration: ThisTurn)))`
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CardPlayed(kind: Item, player: You), effect: Optional(effect: Draw(player: You, count: Fixed(1)), bind_outcome: None)))`
- ability (triggered): GIVE IT A TRY — Whenever this character quests, you pay 2 ⬡ less for the next item you play this turn.
- ability (triggered): IT WORKS! — Whenever you play an item, you may draw a card.

## Maximus – Palace Horse

- id: `maximus-palace-horse`
- status: Authored
- keywords: Bodyguard, Support (authored)

## Maximus – Relentless Pursuer

- id: `maximus-relentless-pursuer`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(2)), operation: Subtract, duration: ThisTurn)])))`
- ability (triggered): HORSE KICK — When you play this character, chosen character gets -2 ¤ this turn.

## Megara – Pulling the Strings

- id: `megara-pulling-the-strings`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(2)), operation: Add, duration: ThisTurn)])))`
- ability (triggered): WONDER BOY — When you play this character, chosen character gets +2 ¤ this turn.

## Merlin – Self-Appointed Mentor

- id: `merlin-self-appointed-mentor`
- status: Authored
- keywords: Support (authored)
- errata history: Support
The correct wording is "another chosen character's ¤."

## Mickey Mouse – Artful Rogue

- id: `mickey-mouse-artful-rogue`
- status: Pending
- keywords: Shift (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CardPlayed(kind: Action, player: You), effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: DuringNextTurnOfTargetController)])))`
- ability (triggered): MISDIRECTION — Whenever you play an action, chosen opposing character can't quest during their next turn.

## Mickey Mouse – Brave Little Tailor

- id: `mickey-mouse-brave-little-tailor`
- status: Authored
- keywords: Evasive (authored)

## Mickey Mouse – Detective

- id: `mickey-mouse-detective`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner, enter_exerted: true), bind_outcome: None)))`
- ability (triggered): GET A CLUE — When you play this character, you may put the top card of your deck into your inkwell facedown and exerted.
- official clarification: Q: If a card from the top of the deck is put into my inkwell by an effect like Mickey Mouse - Detective's ability Got a Clue, can I check what that card is before it goes facedown?
A: No. Cards put into an inkwell from any location where the card's information isn't known, such as the top of a deck, can't be looked at by either player.

## Mickey Mouse – Musketeer

- id: `mickey-mouse-musketeer`
- status: Authored
- keywords: Bodyguard (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Characteristic(target: Query(CardQuery(zone: Play, owner: You, card_type: Character, classifications: Some(["Musketeer"]), exclude: Some(Source))), characteristic: Strength, operation: Add, amount: Fixed(1))))`
- ability (static): ALL FOR ONE — Your other Musketeer characters get +1 ¤.

## Mickey Mouse – Wayward Sorcerer

- id: `mickey-mouse-wayward-sorcerer`
- status: Pending
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: PaymentReduction(target: Cards(CardQuery(zone: Hand, owner: You, card_type: Any, classifications: Some(["Broom"]))), amount: Fixed(1))))`
- ability (static): ANIMATE BROOM — You pay 1 ⬡ less to play Broom characters.
- ability (triggered): CEASELESS WORKER — Whenever one of your Broom characters is banished in a challenge, you may return that card to your hand.
- official clarification: Q: If I have 2 copies of Mickey Mouse - Wayward Sorcerer in play, will my Magic Broom - Bucket Brigade cost 1 ⬡ less or 2 ⬡ less?
A: Your Magic Broom will cost 2 ⬡ less, 1 ⬡ for each copy of Mickey Mouse - Wayward Sorcerer.

## Moana – Chosen by the Ocean

- id: `moana-chosen-by-the-ocean`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character, name: Some(NameFilter(name: "Te Kā", mode: AnyName))), quantity: Exactly(1)), bind: "chosen"), Banish(target: Referenced(Binding("chosen")))]), bind_outcome: None)))`
- ability (triggered): THIS IS NOT WHO YOU ARE — When you play this character, you may banish chosen character named Te Kā.

## Moana – Of Motunui

- id: `moana-of-motunui`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: You, card_type: Character, classifications: Some(["Princess"]), exclude: Some(Source)), quantity: AllMatching), bind: "chosen"), Ready(target: Binding("chosen")), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: ThisTurn)]), bind_outcome: None)))`
- ability (triggered): WE CAN FIX IT — Whenever this character quests, you may ready your other Princess characters. They can't quest for the rest of this turn.
- official clarification: If Moana - Of Motunui quests, can I choose which princesses I ready? If I had Princesses already readied or I ready them with other effects later in the turn, can they quest that turn?
A: If you choose to use Moana's We Can Fix It ability to ready your other Princess characters, you must ready all of them. If you quest with Moana - Of Motunui, no other Princesses can quest for the rest of your turn, regardless of whether you chose to ready them with her ability or they are readied later in the turn.

## Mother Gothel – Selfish Manipulator

- id: `mother-gothel-selfish-manipulator`
- status: Authored
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Prevent(target: Query(CardQuery(zone: Play, owner: Opponent, card_type: Character)), permission: Quest), condition: Some(Predicate(SourceState(Exerted)))))`
- ability (static): SKIP THE DRAMA, STAY WITH MAMA — While this character is exerted, opposing characters can't quest.

## Mother Knows Best

- id: `mother-knows-best`
- status: Authored
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)`
- ability (static): static — A character with cost 3 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Return chosen character to their player's hand.

## Mulan – Imperial Soldier

- id: `mulan-imperial-soldier`
- status: Pending
- ability (triggered): LEAD BY EXAMPLE — During your turn, whenever this character banishes another character in a challenge, your other characters get +1 ◊ this turn.

## Musketeer Tabard

- id: `musketeer-tabard`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanished(filter: BanishedCardFilter(owner: Some(You), keyword: Some(Bodyguard))), effect: Optional(effect: Draw(player: You, count: Fixed(1)), bind_outcome: None)))`
- ability (triggered): ALL FOR ONE AND ONE FOR ALL — Whenever one of your characters with Bodyguard is banished, you may draw a card.

## One Jump Ahead

- id: `one-jump-ahead`
- status: Pending
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner, enter_exerted: true)`
- ability (static): static — A character with cost 2 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Put the top card of your deck into your inkwell facedown and
exerted.

## Part of Your World

- id: `part-of-your-world`
- status: Authored
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Character), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)`
- ability (static): static — A character with cost 3 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Return a character card from your discard to your hand.

## Pascal – Rapunzel's Companion

- id: `pascal-rapunzels-companion`
- status: Authored
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Source, keyword: Evasive), condition: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character, exclude: Some(Source)))))))`
- ability (static): CAMOUFLAGE — While you have another character in play, this character gains Evasive. (Only characters with Evasive can challenge them.)

## Peter Pan – Fearless Fighter

- id: `peter-pan-fearless-fighter`
- status: Authored
- keywords: Rush (authored)

## Peter Pan – Never Landing

- id: `peter-pan-never-landing`
- status: Authored
- keywords: Evasive (authored)

## Philoctetes – Trainer of Heroes

- id: `philoctetes-trainer-of-heroes`
- status: Authored
- keywords: Support (authored)
- errata history: Support
The correct wording is "another chosen character's ¤."

## Plasma Blaster

- id: `plasma-blaster`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "quick_shot", cost: All([ExertSource, Ink(Fixed(2))]), effect: DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(1)))))`
- ability (activated): QUICK SHOT — Deal 1 damage to chosen character.

## Poisoned Apple

- id: `poisoned-apple`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "take_a_bite", cost: All([Ink(Fixed(1)), BanishSource]), effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), If(condition: Predicate(CardExists(CardQuery(zone: Play, owner: Any, card_type: Character, classifications: Some(["Princess"]), filter_group: Some("chosen")))), then_effect: Banish(target: Referenced(Binding("chosen"))), else_effect: Some(Exert(target: Binding("chosen"))))])))`
- ability (activated): TAKE A BITE... — Exert chosen character. If a Princess character is chosen, banish her instead.

## Pongo – Ol' Rascal

- id: `pongo-ol-rascal`
- status: Authored
- keywords: Evasive (authored)

## Prince Eric – Dashing and Brave

- id: `prince-eric-dashing-and-brave`
- status: Authored
- keywords: Challenger (authored)

## Prince Phillip – Dragonslayer

- id: `prince-phillip-dragonslayer`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: ChallengerVictim), effect: Optional(effect: Banish(target: Referenced(TriggeringChallengeBanisher)), bind_outcome: None)))`
- ability (triggered): HEROISM — When this character challenges and is banished, you may banish the challenged character.

## Rafiki – Mysterious Sage

- id: `rafiki-mysterious-sage`
- status: Authored
- keywords: Rush (authored)

## Ransack

- id: `ransack`
- status: Authored
- draft (Effects): `Sequence([Draw(player: You, count: Fixed(2)), Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: You, card_type: Any), quantity: Exactly(2)))])`
- effect: Draw 2 cards, then choose and discard 2 cards.

## Rapunzel – Gifted with Healing

- id: `rapunzel-gifted-with-healing`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: You, card_type: Character), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(3)), bind: Some("damage_removed")), Draw(player: You, count: ActualOutcome(effect: 1, metric: AmountRemoved))])))`
- ability (triggered): GLEAM AND GLOW — When you play this character, remove up to 3 damage from one of your characters. Draw a card for each 1 damage removed this way.

## Rapunzel – Letting Down Her Hair

- id: `rapunzel-letting-down-her-hair`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: ForEachPlayer(players: AllOpponents, effect: LoseLore(player: Iterated, amount: Fixed(1)))))`
- ability (triggered): TANGLE — When you play this character, each opponent loses 1 lore.

## Reflection

- id: `reflection`
- status: Authored
- draft (Effects): `Sequence([LookAt(from: TopOfDeck(count: 3, owner: You), quantity: AllMatching, chooser: Controller, bind: "looked"), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked")), quantity: AllMatching), destination: Deck, placement: Top, destination_owner: EffectController)])`
- ability (static): static — A character with cost 1 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Look at the top 3 cards of your deck. Put them back on the
top of your deck in any order.

## Robin Hood – Unrivaled Archer

- id: `robin-hood-unrivaled-archer`
- status: Pending
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Source, keyword: Evasive), condition: Some(Predicate(ControllerIsActive))))`
- ability (triggered): FEED THE POOR — When you play this character, if an opponent has more cards in their hand than you, draw a card.
- ability (static): GOOD SHOT — During your turn, this character gains Evasive. (They can challenge characters with Evasive.)

## Scar – Mastermind

- id: `scar-mastermind`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(5)), operation: Subtract, duration: ThisTurn)])))`
- ability (triggered): INSIDIOUS PLOT — When you play this character, chosen opposing character gets -5 ¤ this turn.

## Scar – Shameless Firebrand

- id: `scar-shameless-firebrand`
- status: Pending
- keywords: Shift (authored)
- ability (triggered): ROUSING SPEECH — When you play this character, ready your characters with cost 3 or less. They can't quest for the rest of this turn.

## Scepter of Arendelle

- id: `scepter-of-arendelle`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "command", cost: ExertSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Support, duration: ThisTurn)])))`
- ability (activated): COMMAND — Chosen character gains Support this turn. (Whenever they quest, you may add their ¤ to another chosen character's ¤ this turn.)

## Sebastian – Court Composer

- id: `sebastian-court-composer`
- status: Authored
- keywords: Singer (authored)

## Shield of Virtue

- id: `shield-of-virtue`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "fireproof", cost: All([ExertSource, Ink(Fixed(3))]), effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Ready(target: Binding("chosen")), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: ThisTurn)])))`
- ability (activated): FIREPROOF — Ready chosen character. They can't quest for the rest of this turn.

## Simba – Future King

- id: `simba-future-king`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Draw(player: You, count: Fixed(1)), Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: You, card_type: Any), quantity: Exactly(1)))]), bind_outcome: None)))`
- ability (triggered): GUESS WHAT? — When you play this character, you may draw a card, then choose and discard a card.

## Simba – Protective Cub

- id: `simba-protective-cub`
- status: Authored
- keywords: Bodyguard (authored)

## Simba – Returned King

- id: `simba-returned-king`
- status: Authored
- keywords: Challenger (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Source, keyword: Evasive), condition: Some(Predicate(ControllerIsActive))))`
- ability (static): POUNCE — During your turn, this character gains Evasive. (They can challenge characters with Evasive.)

## Simba – Rightful Heir

- id: `simba-rightful-heir`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: Banisher), effect: GainLore(player: You, amount: Fixed(1)), guard: Some(Predicate(ControllerIsActive)), resolution_condition: Some(Predicate(ControllerIsActive))))`
- ability (triggered): I KNOW WHAT I HAVE TO DO — During your turn, whenever this character banishes another character in a challenge, you gain 1 lore.
- official clarification: Q: If I banish a shifted Floodborn card in a challenge while I have a card that lets me gain 1 lore when I banish a character, how much lore do I gain?
A: No matter how many cards are in a shifted character's stack, they still count as a single character. Only the top card of a shifted character's stack is considered banished for the purpose of effects like this.
Example: If you banish a shifted character with Simba - Rightful Heir, you still gain only 1 lore from his ability I Know What I Have to Do.

## Smash

- id: `smash`
- status: Authored
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(3)))`
- effect: Deal 3 damage to chosen character.

## Stampede

- id: `stampede`
- status: Authored
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character, state: Some(Damaged)), quantity: Exactly(1))), amount: Exactly(Fixed(2)))`
- effect: Deal 2 damage to chosen damaged character.

## Starkey – Hook's Henchman

- id: `starkey-hooks-henchman`
- status: Authored
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Characteristic(target: Source, characteristic: Lore, operation: Add, amount: Fixed(1)), condition: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character, classifications: Some(["Captain"])))))))`
- ability (static): AYE AYE, CAPTAIN — While you have a Captain character in play, this character gets +1 ◊.

## Steal from the Rich

- id: `steal-from-the-rich`
- status: Pending
- effect: Whenever one of your characters quests this turn,
each opponent loses 1 lore.

## Stitch – Carefree Surfer

- id: `stitch-carefree-surfer`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Draw(player: You, count: Fixed(2)), bind_outcome: None), guard: Some(Predicate(ValueComparison(left: Count(Query(CardQuery(zone: Play, owner: You, card_type: Character, exclude: Some(Source)))), op: GreaterOrEqual, right: Fixed(2)))), resolution_condition: Some(Predicate(ValueComparison(left: Count(Query(CardQuery(zone: Play, owner: You, card_type: Character, exclude: Some(Source)))), op: GreaterOrEqual, right: Fixed(2))))))`
- ability (triggered): OHANA — When you play this character, if you have 2 or more other characters in play, you may draw 2 cards.

## Stitch – Rock Star

- id: `stitch-rock-star`
- status: Pending
- keywords: Shift (authored)
- ability (triggered): ADORING FANS — Whenever you play a character with cost 2 or less, you may exert them to draw a card.
- official clarification: Q: Say I have Stitch - Rock Star in play and a cost 3 character in my hand. If I use Lantern so I can pay 1 ⬡ less to play that character, can I then exert them to draw a card?
A: It's not the cost of the character you play that's reduced by Lantern; it's the amount you have to pay. The new character's cost would still be 3, so they wouldn't qualify to be a fan of Stitch.

## Stolen Scimitar

- id: `stolen-scimitar`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "slash", cost: ExertSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Conditional(condition: Predicate(CardExists(CardQuery(zone: Play, owner: Any, card_type: Character, name: Some(NameFilter(name: "Aladdin", mode: AnyName)), filter_group: Some("chosen")))), then_value: Fixed(2), else_value: Fixed(1))), operation: Add, duration: ThisTurn)])))`
- ability (activated): SLASH — Chosen character gets +1 ¤ this turn. If a character named Aladdin is chosen, he gets +2 ¤ instead.

## Sudden Chill

- id: `sudden-chill`
- status: Authored
- draft (Effects): `ForEachPlayer(players: AllOpponents, effect: Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: Iterated, card_type: Any), quantity: Exactly(1), chooser: Specific(Iterated), visibility: PrivateToChooser)))`
- ability (static): static — A character with cost 2 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Each opponent chooses and discards a card.

## Sword of Truth

- id: `sword-of-truth`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "final_enchantment", cost: BanishSource, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character, classifications: Some(["Villain"])), quantity: Exactly(1)), bind: "chosen"), Banish(target: Referenced(Binding("chosen")))])))`
- ability (activated): FINAL ENCHANTMENT — Banish chosen Villain character.

## Tamatoa – So Shiny!

- id: `tamatoa-so-shiny`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Item), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Item), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: Characteristic(target: Source, characteristic: Lore, operation: Add, amount: Count(Query(CardQuery(zone: Play, owner: You, card_type: Item))))))`
- ability (triggered): WHAT HAVE WE HERE? — When you play this character and whenever he quests, you may return an item card from your discard to your hand.
- ability (static): GLAM — This character gets +1 ◊ for each item you have in play.

## Tangle

- id: `tangle`
- status: Authored
- draft (Effects): `ForEachPlayer(players: AllOpponents, effect: LoseLore(player: Iterated, amount: Fixed(1)))`
- effect: Each opponent loses 1 lore.

## Te Kā – Heartless

- id: `te-ka-heartless`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: Banisher), effect: GainLore(player: You, amount: Fixed(2)), guard: Some(Predicate(ControllerIsActive)), resolution_condition: Some(Predicate(ControllerIsActive))))`
- ability (triggered): SEEK THE HEART — During your turn, whenever this character banishes another character in a challenge, you gain 2 lore.

## Te Kā – The Burning One

- id: `te-ka-the-burning-one`
- status: Authored
- keywords: Reckless (authored)

## The Beast is Mine!

- id: `the-beast-is-mine`
- status: Pending
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Reckless, duration: DuringNextTurnOfTargetController)])`
- effect: Chosen character gains Reckless during their next
turn. (They can't quest and must challenge if able.)

## The Queen – Wicked and Vain

- id: `the-queen-wicked-and-vain`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "i_summon_thee", cost: ExertSource, effect: Draw(player: You, count: Fixed(1))))`
- ability (activated): I SUMMON THEE — Draw a card.
- official clarification: Q: If I use Freeze and choose to exert my opponent's The Queen - Wicked and Vain, will The Queen's exert ability I Summon Thee allow me to draw a card?
A: No. When an ability has a cost, the card's player must pay that cost in order to use the ability. If another effect exerts The Queen, you don't get to draw the card from I Summon Thee. Additionally, you won't be able to use that ability until The Queen is readied.

## Tigger – Wonderful Thing

- id: `tigger-wonderful-thing`
- status: Authored
- keywords: Evasive (authored)

## Timon – Grub Rustler

- id: `timon-grub-rustler`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(1)))]), bind_outcome: None)))`
- ability (triggered): TASTES LIKE CHICKEN — When you play this character, you may remove up to 1 damage from chosen character.

## Tinker Bell – Giant Fairy

- id: `tinker-bell-giant-fairy`
- status: Authored
- keywords: Shift (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: AllMatching)), amount: Exactly(Fixed(1)))))`
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterBanishedInChallenge(participation: Banisher), effect: Optional(effect: DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(2))), bind_outcome: None), guard: Some(Predicate(ControllerIsActive)), resolution_condition: Some(Predicate(ControllerIsActive))))`
- ability (triggered): ROCK THE BOAT — When you play this character, deal 1 damage to each opposing character.
- ability (triggered): PUNY PIRATE! — During your turn, whenever this character banishes another character in a challenge, you may deal 2 damage to chosen opposing character.

## Tinker Bell – Most Helpful

- id: `tinker-bell-most-helpful`
- status: Authored
- keywords: Evasive (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Evasive, duration: ThisTurn)])))`
- ability (triggered): PIXIE DUST — When you play this character, chosen character gains Evasive this turn.

## Tinker Bell – Peter Pan's Ally

- id: `tinker-bell-peter-pans-ally`
- status: Authored
- keywords: Evasive (authored)
- draft (Abilities): `Static(StaticAbility(duration: IndefiniteWhileSourceInPlay, modifier: GrantKeyword(target: Query(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Peter Pan", mode: PrintedName)))), keyword: Challenger(1))))`
- ability (static): LOYAL AND DEVOTED — Your characters named Peter Pan gain Challenger +1. (They get +1 ¤ while challenging.)
- official clarification: Challenger is additive, meaning you add up all numerical instances of it for a combined
+N ¤ gain.
Example: If you have two of Tinker Bell - Peter Pan's Ally in play, each of them gives your Peter Pan characters Challenger +1, giving him a total of Challenger +2.

## Tinker Bell – Tiny Tactician

- id: `tinker-bell-tiny-tactician`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "battle_plans", cost: ExertSource, effect: Sequence([Draw(player: You, count: Fixed(1)), Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: You, card_type: Any), quantity: Exactly(1)))])))`
- ability (activated): BATTLE PLANS — Draw a card, then choose and discard a card.

## Ursula – Power Hungry

- id: `ursula-power-hungry`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([ForEachPlayer(players: AllOpponents, effect: LoseLore(player: Iterated, amount: Fixed(1)), per_player_bind: Some("lore_lost")), Optional(effect: Draw(player: You, count: Sum(projection: Cost, group: Binding("lore_lost"))), bind_outcome: None)])))`
- ability (triggered): IT'S TOO EASY! — When you play this character, each opponent loses 1 lore. You may draw a card for each 1 lore lost this way.

## Ursula's Cauldron

- id: `ursulas-cauldron`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "peer_into_the_depths", cost: ExertSource, effect: Sequence([LookAt(from: TopOfDeck(count: 2, owner: You), quantity: AllMatching, chooser: Controller, bind: "looked"), Select(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked")), quantity: Exactly(1), visibility: PrivateToChooser), bind: "top_card"), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("top_card")), quantity: AllMatching), destination: Deck, placement: Top, destination_owner: EffectController), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked"), group: Some(GroupFilter(group: "top_card", require_member: false))), quantity: AllMatching), destination: Deck, placement: Bottom, destination_owner: EffectController)])))`
- ability (activated): PEER INTO THE DEPTHS — Look at the top 2 cards of your deck. Put one on the top of your deck and the other on the bottom.

## Ursula's Shell Necklace

- id: `ursulas-shell-necklace`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CardPlayed(kind: Song, player: You), effect: Optional(effect: PayThen(cost: Ink(Fixed(1)), effect: Draw(player: You, count: Fixed(1))), bind_outcome: None)))`
- ability (triggered): NOW, SING! — Whenever you play a song, you may pay 1 ⬡ to draw a card.
- official clarification: Q: If one of my characters with a cost higher than 2 sings Be Our Guest while I have Ursula's Shell Necklace in play, can I apply the extra to pay the 1 ⬡ cost to use Ursula's Shell Necklace and draw a card?
A: No. The ink cost to use Ursula's Shell Necklace must be paid independently from the cost of playing the song.

## Vicious Betrayal

- id: `vicious-betrayal`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Conditional(condition: Predicate(CardExists(CardQuery(zone: Play, owner: Any, card_type: Character, classifications: Some(["Villain"]), filter_group: Some("chosen")))), then_value: Fixed(3), else_value: Fixed(2))), operation: Add, duration: ThisTurn)])`
- effect: Chosen character gets +2 ¤ this turn. If a Villain
character is chosen, they get +3 ¤ instead.

## White Rabbit's Pocket Watch

- id: `white-rabbits-pocket-watch`
- status: Authored
- draft (Abilities): `Activated(ActivatedAbility(id: "i_m_late", cost: All([ExertSource, Ink(Fixed(1))]), effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Rush, duration: ThisTurn)])))`
- ability (activated): I'M LATE! — Chosen character gains Rush this turn. (They can challenge the turn they're played.)

## Work Together

- id: `work-together`
- status: Authored
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Support, duration: ThisTurn)])`
- effect: Chosen character gains Support this turn. (Whenever
they quest, you may add their ¤ to another chosen
character's ¤ this turn.)
- errata history: FT
Correct Text:
Pacha: "Put your whole back into it!"
Kuzco: "This is my whole back!"

## You Have Forgotten Me

- id: `you-have-forgotten-me`
- status: Authored
- draft (Effects): `ForEachPlayer(players: AllOpponents, effect: Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: Iterated, card_type: Any), quantity: Exactly(2), chooser: Specific(Iterated), visibility: PrivateToChooser)))`
- effect: Each opponent chooses and discards 2 cards.

## Yzma – Alchemist

- id: `yzma-alchemist`
- status: Authored
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Sequence([LookAt(from: TopOfDeck(count: 1, owner: You), quantity: AllMatching, chooser: Controller, bind: "looked"), ChooseOne(modes: [MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked")), quantity: AllMatching), destination: Deck, placement: Top, destination_owner: EffectController), MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any, filter_group: Some("looked")), quantity: AllMatching), destination: Deck, placement: Bottom, destination_owner: EffectController)], chooser: Controller)])))`
- ability (triggered): YOU'RE EXCUSED — Whenever this character quests, look at the top card of your deck. Put it on either the top or the bottom of your deck.

## Zeus – God of Lightning

- id: `zeus-god-of-lightning`
- status: Authored
- keywords: Rush, Challenger (authored)
