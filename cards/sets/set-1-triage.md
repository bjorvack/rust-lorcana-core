## A Whole New World

- id: `a-whole-new-world`
- status: Pending
- draft (Effects): `PhasedForEachPlayer(players: All, phases: [Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: Iterated, card_type: Any), quantity: AllMatching)), Draw(player: Iterated, count: Fixed(7))])`
- ability (static): static — A character with cost 5 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Each player discards their hand and draws 7 cards.
- official clarification: Q: What happens if someone plays A Whole New World when all players have fewer than 7 cards left in their deck?
A: The active player resolves first, so that player would lose the game.

## Aladdin – Heroic Outlaw

- id: `aladdin-heroic-outlaw`
- status: Pending
- keywords: Shift (authored)
- ability (triggered): DARING EXPLOIT — During your turn, whenever this character banishes another character in a challenge, you gain 2 lore and each opponent loses 2 lore.

## Aladdin – Prince Ali

- id: `aladdin-prince-ali`
- status: Authored
- keywords: Ward (authored)

## Aladdin – Street Rat

- id: `aladdin-street-rat`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: LoseLore(player: Opponent, amount: Fixed(1))))`
- ability (triggered): IMPROVISE — When you play this character, each opponent loses 1 lore.

## Anna – Heir to Arendelle

- id: `anna-heir-to-arendelle`
- status: Pending
- ability (triggered): LOVING HEART — When you play this character, if you have a character named Elsa in play, choose an opposing character. The chosen character doesn't ready at the start of their next turn.
- official clarification: Q: Say I have an Elsa in play and I choose a ready character for Anna - Heir to Arendelle's ability Loving Heart. If that chosen character is exerted later in the turn, will they stay exerted during the start of the next turn?
A: Yes, the chosen character will stay exerted by Anna's effect.

## Ariel – On Human Legs

- id: `ariel-on-human-legs`
- status: Pending
- ability (static): VOICELESS — This character can't ⟳ to sing songs.

## Ariel – Spectacular Singer

- id: `ariel-spectacular-singer`
- status: Pending
- keywords: Singer (authored)
- ability (triggered): MUSICAL DEBUT — When you play this character, look at the top 4 cards of your deck. You may reveal a song card and put it into your hand. Put the rest on the bottom of your deck in any order.

## Ariel – Whoseit Collector

- id: `ariel-whoseit-collector`
- status: Pending
- ability (triggered): LOOK AT THIS STUFF — Whenever you play an item, you may ready this character.

## Aurora – Briar Rose

- id: `aurora-briar-rose`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(-2)), operation: Subtract, duration: ThisTurn)])))`
- ability (triggered): DISARMING BEAUTY — When you play this character, chosen character gets -2 ¤ this turn.

## Aurora – Dreaming Guardian

- id: `aurora-dreaming-guardian`
- status: Pending
- keywords: Shift (authored)
- ability (static): PROTECTIVE EMBRACE — Your other characters gain Ward. (Opponents can't choose them except to challenge.)

## Be Our Guest

- id: `be-our-guest`
- status: Pending
- ability (static): static — A character with cost 2 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Look at the top 4 cards of your deck. You may reveal a
character card and put it into your hand. Put the rest
on the bottom of your deck in any order.

## Be Prepared

- id: `be-prepared`
- status: Pending
- draft (Effects): `Banish(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: AllMatching)))`
- ability (static): static — A character with cost 7 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Banish all characters.

## Beast – Hardheaded

- id: `beast-hardheaded`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Banish(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Item), quantity: Exactly(1)))), bind_outcome: None)))`
- ability (triggered): BREAK — When you play this character, you may banish chosen item.

## Beast – Wolfsbane

- id: `beast-wolfsbane`
- status: Pending
- keywords: Rush (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character, state: Some(Damaged)), quantity: AllMatching), bind: "exerted"), Exert(target: Binding("exerted"))])))`
- ability (triggered): ROAR — When you play this character, exert all opposing damaged characters.

## Beast's Mirror

- id: `beasts-mirror`
- status: Pending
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
- ability (triggered): TINKER — Whenever this character quests, you pay 1 ⬡ less for the next item you play this turn.

## Belle – Strange but Special

- id: `belle-strange-but-special`
- status: Pending
- ability (static): READ A BOOK — During your turn, you may ink an additional card.
- ability (static): MY FAVORITE PART! — While you have 10 or more cards in your inkwell, this character gets +4 ◊.
- official clarification: Q: When I use Belle - Strange but Special's Read a Book ability, can I place any card into my inkwell or does it need to have the inkwell icon?
A: Belle's Read A Book ability only allows you to put another card into your inkwell; it doesn't override any other rules of the normal process of adding a card to your inkwell. The card must have the inkwell icon and you must show it to all players before putting it in your inkwell.

## Break

- id: `break`
- status: Pending
- draft (Effects): `Banish(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Item), quantity: Exactly(1))))`
- effect: Banish chosen item.

## Captain Hook – Captain of the Jolly Roger

- id: `captain-hook-captain-of-the-jolly-roger`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Action, name: Some(NameFilter(name: "Fire the Cannons!", mode: PrintedName))), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): DOUBLE THE POWDER! — When you play this character, you may return an action card named Fire the Cannons! from your discard to your hand.

## Captain Hook – Forceful Duelist

- id: `captain-hook-forceful-duelist`
- status: Authored
- keywords: Challenger (authored)

## Captain Hook – Ruthless Pirate

- id: `captain-hook-ruthless-pirate`
- status: Pending
- keywords: Rush (authored)
- ability (static): YOU COWARD! — While this character is exerted, opposing characters with Evasive gain Reckless. (They can't quest and must challenge if able.)

## Captain Hook – Thinking a Happy Thought

- id: `captain-hook-thinking-a-happy-thought`
- status: Pending
- keywords: Shift, Challenger (authored)
- ability (static): STOLEN DUST — Characters with cost 3 or less can't challenge this character.

## Cheshire Cat – Not All There

- id: `cheshire-cat-not-all-there`
- status: Pending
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
- status: Pending
- keywords: Singer (authored)
- ability (activated): A WONDERFUL DREAM — Remove up to 3 damage from chosen Princess character.

## Coconut Basket

- id: `coconut-basket`
- status: Pending
- ability (triggered): CONSIDER THE COCONUT — Whenever you play a character, you may remove up to 2 damage from chosen character.

## Control Your Temper!

- id: `control-your-temper`
- status: Pending
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(-2)), operation: Subtract, duration: ThisTurn)])`
- effect: Chosen character gets -2 ¤ this turn.

## Cruella De Vil – Miserable as Usual

- id: `cruella-de-vil-miserable-as-usual`
- status: Pending
- ability (triggered): YOU'LL BE SORRY! — When this character is challenged and banished, you may return chosen character to their player's hand.

## Cut to the Chase

- id: `cut-to-the-chase`
- status: Pending
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Rush, duration: ThisTurn)])`
- effect: Chosen character gains Rush this turn. (They can
challenge the turn they're played.)

## Develop Your Brain

- id: `develop-your-brain`
- status: Pending
- effect: Look at the top 2 cards of your deck. Put one into your
hand and the other on the bottom of the deck.
- official clarification: Q: What happens if a card tells me to perform an action and I can't do everything it tells me to do?
A: If a card says to perform an action, do as much as you can to fulfill the requirements. This does NOT apply to actions that are part of a cost.
Example: Develop Your Brain says "Look at the top 2 cards of your deck. Put one into your hand and the other on the bottom of the deck." If you only have one card left in your deck, you look at that card and then put it in your hand.

## Dinglehopper

- id: `dinglehopper`
- status: Pending
- ability (activated): STRAIGHTEN HAIR — Remove up to 1 damage from chosen character.

## Do It Again!

- id: `do-it-again`
- status: Pending
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Action), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)`
- effect: Return an action card from your discard to your hand.

## Donald Duck – Musketeer

- id: `donald-duck-musketeer`
- status: Pending
- keywords: Bodyguard (authored)
- ability (static): STAY ALERT! — During your turn, your Musketeer characters gain Evasive. (They can challenge characters with Evasive.)

## Donald Duck – Strutting His Stuff

- id: `donald-duck-strutting-his-stuff`
- status: Authored
- keywords: Ward (authored)

## Dr. Facilier – Agent Provocateur

- id: `dr-facilier-agent-provocateur`
- status: Pending
- keywords: Shift (authored)
- ability (triggered): INTO THE SHADOWS — Whenever one of your other characters is banished in a challenge, you may return that card to your hand.
- official clarification: Q. If I control Dr. Facilier - Agent Provocateur and one of my Floodborn characters who used their Shift ability to be played on top of another card is banished in a challenge, do all cards in the stack go back to my hand?
A. No. Because the stack of cards all go to your discard pile first and become separate cards, you could only return the top card of the stack to your hand.

## Dr. Facilier – Charlatan

- id: `dr-facilier-charlatan`
- status: Authored
- keywords: Challenger (authored)

## Dr. Facilier – Remarkable Gentleman

- id: `dr-facilier-remarkable-gentleman`
- status: Pending
- ability (triggered): DREAMS MADE REAL — Whenever you play a song, you may look at the top 2 cards of your deck. Put one on the top of your deck and the other on the bottom.
- official clarification: Q: If I play the action Friends on the Other Side while I have Dr. Facilier - Remarkable Gentleman in play, will I draw the 2 cards from my deck before resolving his Dreams Made Real ability?
A: Dr. Facilier's effect will not occur until after you fully resolve the text on Friends on the Other Side.

## Dr. Facilier's Cards

- id: `dr-faciliers-cards`
- status: Pending
- ability (activated): THE CARDS WILL TELL — You pay 1 ⬡ less for the next action you play this turn.

## Dragon Fire

- id: `dragon-fire`
- status: Pending
- draft (Effects): `Banish(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))))`
- effect: Banish chosen character.

## Elsa – Ice Surfer

- id: `elsa-ice-surfer`
- status: Pending
- ability (triggered): THAT'S NO BLIZZARD — Whenever you play a character named Anna, ready this character. This character can't quest for the rest of this turn.

## Elsa – Snow Queen

- id: `elsa-snow-queen`
- status: Pending
- ability (activated): FREEZE — Exert chosen opposing character.

## Elsa – Spirit of Winter

- id: `elsa-spirit-of-winter`
- status: Pending
- keywords: Shift (authored)
- ability (triggered): DEEP FREEZE — When you play this character, exert up to 2 chosen characters. They can't ready at the start of their next turn.
- official clarification: Q: If I use Elsa - Spirit of Winter's ability Deep Freeze to exert 2 characters, can those characters be readied with an ability or effect such as Fan the Flames on their next turn?
A: Characters exerted with the ability Deep Freeze can be readied by Fan the Flames and similar abilities.

## Eye of the Fates

- id: `eye-of-the-fates`
- status: Pending
- ability (activated): SEE THE FUTURE — Chosen character gets +1 ◊ this turn.

## Fan the Flames

- id: `fan-the-flames`
- status: Pending
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Ready(target: Binding("chosen")), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: ThisTurn)])`
- effect: Ready chosen character. They can't quest for the rest
of this turn.
- official clarification: Q: If I use Elsa - Spirit of Winter's ability Deep Freeze to exert 2 characters, can those characters be readied with an ability or effect such as Fan the Flames on their next turn?
A: Characters exerted with the ability Deep Freeze can be readied by Fan the Flames and similar abilities.

## Fire the Cannons!

- id: `fire-the-cannons`
- status: Pending
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(2)))`
- effect: Deal 2 damage to chosen character.

## Fishbone Quill

- id: `fishbone-quill`
- status: Pending
- ability (activated): GO AHEAD AND SIGN — Put any card from your hand into your inkwell facedown.
- official clarification: Q: If I use the ability of Fishbone Quill to put a card from my hand into my inkwell, should I show my opponent the card I choose?
A: No. If an ability lets you put any card into an inkwell (regardless of whether it has an inkwell icon), you don't show the card to opponents.

## Flotsam – Ursula's Spy

- id: `flotsam-ursulas-spy`
- status: Pending
- keywords: Rush (authored)
- ability (static): DEXTEROUS LUNGE — Your characters named Jetsam gain Rush.

## Flynn Rider – Charming Rogue

- id: `flynn-rider-charming-rogue`
- status: Pending
- ability (triggered): HERE COMES THE SMOLDER — Whenever this character is challenged, the challenging player chooses and discards a card.
- official clarification: Q: I have 2 cards in my hand. My Jafar - Keeper of Secrets challenges an opposing Flynn Rider - Charming Rogue. When do I use Flynn Rider's Here Comes the Smolder ability? How much damage will Flynn Rider take from the challenge, considering Jafar's ability Hidden Wonders?
A: You use Flynn Rider - Charming Rogue's Here Comes the Smolder ability as soon as he's chosen for an opposing character's challenge. This means the challenging player must discard a card before any damage from the challenge is dealt to either character. In this case, you'll have to discard 1 of your 2 cards, so you'll have 1 card left. Jafar - Keeper of Secret's ability increases his Strength by the amount equal to the number of cards in your hand, so Jafar will have 1 Strength when he deals damage to Flynn Rider.

## Freeze

- id: `freeze`
- status: Pending
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Exert(target: Binding("chosen"))])`
- effect: Exert chosen opposing character.
- official clarification: Q: If I use Freeze and choose to exert my opponent's The Queen - Wicked and Vain, will The Queen's exert ability I Summon Thee allow me to draw a card?
A: No. When an ability has a cost, the card's player must pay that cost in order to use the ability. If another effect exerts The Queen, you don't get to draw the card from I Summon Thee. Additionally, you won't be able to use that ability until The Queen is readied.

## Friends on the Other Side

- id: `friends-on-the-other-side`
- status: Pending
- draft (Effects): `Draw(player: You, count: Fixed(2))`
- ability (static): static — A character with cost 3 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Draw 2 cards.

## Frying Pan

- id: `frying-pan`
- status: Pending
- ability (activated): CLANG! — Chosen character can't challenge during their next turn.

## Gantu – Galactic Federation Captain

- id: `gantu-galactic-federation-captain`
- status: Pending
- ability (static): UNDER ARREST — Characters with cost 2 or less can't challenge your characters.

## Gaston – Arrogant Hunter

- id: `gaston-arrogant-hunter`
- status: Authored
- keywords: Reckless (authored)

## Genie – On the Job

- id: `genie-on-the-job`
- status: Pending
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
- status: Pending
- keywords: Bodyguard (authored)
- ability (triggered): AND TWO FOR TEA! — When you play this character, you may remove up to 2 damage from each of your Musketeer characters.

## Grab Your Sword

- id: `grab-your-sword`
- status: Pending
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: AllMatching)), amount: Exactly(Fixed(2)))`
- ability (static): static — A character with cost 5 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Deal 2 damage to each opposing character.

## Gramma Tala – Storyteller

- id: `gramma-tala-storyteller`
- status: Pending
- ability (triggered): I WILL BE WITH YOU — When this character is banished, you may put this card into your inkwell facedown and exerted.
- official clarification: Q. When more than one effect happens at the same time, what order do they resolve in?
A. If multiple effects of yours happen at the same time during your turn, you choose the order in which they occur, then resolve the effects in that order. After that, each other player resolves their effects in turn, starting with the player to your left.
Example: If you have Dr. Facilier - Agent Provocateur in play and your Gramma Tala - Storyteller is challenged and banished, you choose whether to return the Gramma Tala card to your hand or put it into your inkwell.

## Hades – Infernal Schemer

- id: `hades-infernal-schemer`
- status: Pending
- ability (triggered): IS THERE A DOWNSIDE TO THIS? — When you play this character, you may put chosen opposing character into their player's inkwell facedown.

## Hades – King of Olympus

- id: `hades-king-of-olympus`
- status: Pending
- keywords: Shift (authored)
- ability (static): SINISTER PLOT — This character gets +1 ◊ for each other Villain character you have in play.

## Hades – Lord of the Underworld

- id: `hades-lord-of-the-underworld`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Character), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)))`
- ability (triggered): WELL OF SOULS — When you play this character, return a character card from your discard to your hand.

## Hakuna Matata

- id: `hakuna-matata`
- status: Pending
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: You, card_type: Character), quantity: AllMatching), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(3)))])`
- ability (static): static — A character with cost 4 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Remove up to 3 damage from each of your characters.

## Hans – Thirteenth in Line

- id: `hans-thirteenth-in-line`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: Optional(effect: DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(1))), bind_outcome: None)))`
- ability (triggered): STAGE A LITTLE ACCIDENT — Whenever this character quests, you may deal 1 damage to chosen character.

## He's Got a Sword!

- id: `hes-got-a-sword`
- status: Pending
- draft (Effects): `Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(2)), operation: Add, duration: ThisTurn)])`
- effect: Chosen character gets +2 ¤ this turn.

## Healing Glow

- id: `healing-glow`
- status: Pending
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
- ability (activated): YOU GOT A PROBLEM? — Chosen character gains Reckless during their next turn. (They can't quest and must challenge if able.)

## If It's Not Baroque

- id: `if-its-not-baroque`
- status: Pending
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Item), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)`
- effect: Return an item card from your discard to your hand.

## Jafar – Keeper of Secrets

- id: `jafar-keeper-of-secrets`
- status: Pending
- ability (static): HIDDEN WONDERS — This character gets +1 ¤ for each card in your hand.
- official clarification: Q: I have 2 cards in my hand. My Jafar - Keeper of Secrets challenges an opposing Flynn Rider - Charming Rogue. When do I use Flynn Rider's Here Comes the Smolder ability? How much damage will Flynn Rider take from the challenge, considering Jafar's ability Hidden Wonders?
A: You use Flynn Rider - Charming Rogue's Here Comes the Smolder ability as soon as he's chosen for an opposing character's challenge. This means the challenging player must discard a card before any damage from the challenge is dealt to either character. In this case, you'll have to discard 1 of your 2 cards, so you'll have 1 card left. Jafar - Keeper of Secret's ability increases his Strength by the amount equal to the number of cards in your hand, so Jafar will have 1 Strength when he deals damage to Flynn Rider.

## Jafar – Wicked Sorcerer

- id: `jafar-wicked-sorcerer`
- status: Authored
- keywords: Challenger (authored)

## Jasmine – Queen of Agrabah

- id: `jasmine-queen-of-agrabah`
- status: Pending
- keywords: Shift (authored)
- ability (triggered): CARETAKER — When you play this character and whenever she quests, you may remove up to 2 damage from each of your characters.

## Jasper – Common Crook

- id: `jasper-common-crook`
- status: Pending
- ability (triggered): PUPPYNAPPING — Whenever this character quests, chosen opposing character can't quest during their next turn.

## Jetsam – Ursula's Spy

- id: `jetsam-ursulas-spy`
- status: Pending
- keywords: Evasive (authored)
- ability (static): SINISTER SLITHER — Your characters named Flotsam gain Evasive.

## John Silver – Alien Pirate

- id: `john-silver-alien-pirate`
- status: Pending
- ability (triggered): PICK YOUR FIGHTS — When you play this character and whenever he quests, chosen opposing character gains Reckless during their next turn. (They can't quest and must challenge if able.)

## Just in Time

- id: `just-in-time`
- status: Pending
- effect: You may play a character with cost 5 or less for free.

## Kuzco – Temperamental Emperor

- id: `kuzco-temperamental-emperor`
- status: Pending
- keywords: Ward (authored)
- ability (triggered): NO TOUCHY! — When this character is challenged and banished, you may banish the challenging character.

## Lady Tremaine – Wicked Stepmother

- id: `lady-tremaine-wicked-stepmother`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Action), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): DO IT AGAIN! — When you play this character, you may return an action card from your discard to your hand.

## Lantern

- id: `lantern`
- status: Pending
- ability (activated): BIRTHDAY LIGHTS — You pay 1 ⬡ less for the next character you play this turn.
- official clarification: Q: Say I have Stitch - Rock Star in play and a cost 3 character in my hand. If I use Lantern so I can pay 1 ⬡ less to play that character, can I then exert them to draw a card?
A: It's not the cost of the character you play that's reduced by Lantern; it's the amount you have to pay. The new character's cost would still be 3, so they wouldn't qualify to be a fan of Stitch.

## LeFou – Bumbler

- id: `lefou-bumbler`
- status: Pending
- ability (static): LOYAL — If you have a character named Gaston in play, you pay 1 ⬡ less to play this character.

## LeFou – Instigator

- id: `lefou-instigator`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), Ready(target: Binding("chosen")), ApplyModifier(target: Binding("chosen"), characteristic: CanQuest, amount: Resolved(Fixed(0)), operation: Set, duration: ThisTurn)])))`
- ability (triggered): FAN THE FLAMES — When you play this character, ready chosen character. They can't quest for the rest of this turn.

## Let It Go

- id: `let-it-go`
- status: Pending
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner)`
- ability (static): static — A character with cost 5 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Put chosen character into their player's inkwell facedown and
exerted.

## Mad Hatter – Gracious Host

- id: `mad-hatter-gracious-host`
- status: Pending
- ability (triggered): TEA PARTY — Whenever this character is challenged, you may draw a card.

## Magic Broom – Bucket Brigade

- id: `magic-broom-bucket-brigade`
- status: Pending
- ability (triggered): SWEEP — When you play this character, you may shuffle a card from any discard into its player's deck.
- official clarification: Q: If I have 2 copies of Mickey Mouse - Wayward Sorcerer in play, will my Magic Broom - Bucket Brigade cost 1 ⬡ less or 2 ⬡ less?
A: Your Magic Broom will cost 2 ⬡ less, 1 ⬡ for each copy of Mickey Mouse - Wayward Sorcerer.

## Magic Golden Flower

- id: `magic-golden-flower`
- status: Pending
- ability (activated): HEALING POLLEN — Remove up to 3 damage from chosen character.

## Magic Mirror

- id: `magic-mirror`
- status: Pending
- ability (activated): SPEAK! — Draw a card.

## Maleficent – Monstrous Dragon

- id: `maleficent-monstrous-dragon`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Banish(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)))), bind_outcome: None)))`
- ability (triggered): DRAGON FIRE — When you play this character, you may banish chosen character.

## Maleficent – Sorceress

- id: `maleficent-sorceress`
- status: Pending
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
- status: Pending
- ability (triggered): GIVE IT A TRY — Whenever this character quests, you pay 2 ⬡ less for the next item you play this turn.
- ability (triggered): IT WORKS! — Whenever you play an item, you may draw a card.

## Maximus – Palace Horse

- id: `maximus-palace-horse`
- status: Authored
- keywords: Bodyguard, Support (authored)

## Maximus – Relentless Pursuer

- id: `maximus-relentless-pursuer`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), ApplyModifier(target: Binding("chosen"), characteristic: Strength, amount: Resolved(Fixed(-2)), operation: Subtract, duration: ThisTurn)])))`
- ability (triggered): HORSE KICK — When you play this character, chosen character gets -2 ¤ this turn.

## Megara – Pulling the Strings

- id: `megara-pulling-the-strings`
- status: Pending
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
- ability (triggered): MISDIRECTION — Whenever you play an action, chosen opposing character can't quest during their next turn.

## Mickey Mouse – Brave Little Tailor

- id: `mickey-mouse-brave-little-tailor`
- status: Authored
- keywords: Evasive (authored)

## Mickey Mouse – Detective

- id: `mickey-mouse-detective`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner), bind_outcome: None)))`
- ability (triggered): GET A CLUE — When you play this character, you may put the top card of your deck into your inkwell facedown and exerted.
- official clarification: Q: If a card from the top of the deck is put into my inkwell by an effect like Mickey Mouse - Detective's ability Got a Clue, can I check what that card is before it goes facedown?
A: No. Cards put into an inkwell from any location where the card's information isn't known, such as the top of a deck, can't be looked at by either player.

## Mickey Mouse – Musketeer

- id: `mickey-mouse-musketeer`
- status: Pending
- keywords: Bodyguard (authored)
- ability (static): ALL FOR ONE — Your other Musketeer characters get +1 ¤.

## Mickey Mouse – Wayward Sorcerer

- id: `mickey-mouse-wayward-sorcerer`
- status: Pending
- ability (static): ANIMATE BROOM — You pay 1 ⬡ less to play Broom characters.
- ability (triggered): CEASELESS WORKER — Whenever one of your Broom characters is banished in a challenge, you may return that card to your hand.
- official clarification: Q: If I have 2 copies of Mickey Mouse - Wayward Sorcerer in play, will my Magic Broom - Bucket Brigade cost 1 ⬡ less or 2 ⬡ less?
A: Your Magic Broom will cost 2 ⬡ less, 1 ⬡ for each copy of Mickey Mouse - Wayward Sorcerer.

## Moana – Chosen by the Ocean

- id: `moana-chosen-by-the-ocean`
- status: Pending
- ability (triggered): THIS IS NOT WHO YOU ARE — When you play this character, you may banish chosen character named Te Kā.

## Moana – Of Motunui

- id: `moana-of-motunui`
- status: Pending
- ability (triggered): WE CAN FIX IT — Whenever this character quests, you may ready your other Princess characters. They can't quest for the rest of this turn.
- official clarification: If Moana - Of Motunui quests, can I choose which princesses I ready? If I had Princesses already readied or I ready them with other effects later in the turn, can they quest that turn?
A: If you choose to use Moana's We Can Fix It ability to ready your other Princess characters, you must ready all of them. If you quest with Moana - Of Motunui, no other Princesses can quest for the rest of your turn, regardless of whether you chose to ready them with her ability or they are readied later in the turn.

## Mother Gothel – Selfish Manipulator

- id: `mother-gothel-selfish-manipulator`
- status: Pending
- ability (static): SKIP THE DRAMA, STAY WITH MAMA — While this character is exerted, opposing characters can't quest.

## Mother Knows Best

- id: `mother-knows-best`
- status: Pending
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
- ability (triggered): ALL FOR ONE AND ONE FOR ALL — Whenever one of your characters with Bodyguard is banished, you may draw a card.

## One Jump Ahead

- id: `one-jump-ahead`
- status: Pending
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Deck, owner: You, card_type: Any), quantity: Exactly(1)), destination: Inkwell, placement: Top, destination_owner: CardOwner)`
- ability (static): static — A character with cost 2 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Put the top card of your deck into your inkwell facedown and
exerted.

## Part of Your World

- id: `part-of-your-world`
- status: Pending
- draft (Effects): `MoveCards(selection: CardSelection(query: CardQuery(zone: Discard, owner: You, card_type: Character), quantity: Exactly(1)), destination: Hand, placement: Top, destination_owner: CardOwner)`
- ability (static): static — A character with cost 3 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Return a character card from your discard to your hand.

## Pascal – Rapunzel's Companion

- id: `pascal-rapunzels-companion`
- status: Pending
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
- status: Pending
- ability (activated): QUICK SHOT — Deal 1 damage to chosen character.

## Poisoned Apple

- id: `poisoned-apple`
- status: Pending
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
- status: Pending
- ability (triggered): HEROISM — When this character challenges and is banished, you may banish the challenged character.

## Rafiki – Mysterious Sage

- id: `rafiki-mysterious-sage`
- status: Authored
- keywords: Rush (authored)

## Ransack

- id: `ransack`
- status: Pending
- draft (Effects): `Sequence([Draw(player: You, count: Fixed(2)), Discard(selection: CardSelection(query: CardQuery(zone: Hand, owner: You, card_type: Any), quantity: Exactly(2)))])`
- effect: Draw 2 cards, then choose and discard 2 cards.

## Rapunzel – Gifted with Healing

- id: `rapunzel-gifted-with-healing`
- status: Pending
- ability (triggered): GLEAM AND GLOW — When you play this character, remove up to 3 damage from one of your characters. Draw a card for each 1 damage removed this way.

## Rapunzel – Letting Down Her Hair

- id: `rapunzel-letting-down-her-hair`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: LoseLore(player: Opponent, amount: Fixed(1))))`
- ability (triggered): TANGLE — When you play this character, each opponent loses 1 lore.

## Reflection

- id: `reflection`
- status: Pending
- ability (static): static — A character with cost 1 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Look at the top 3 cards of your deck. Put them back on the
top of your deck in any order.

## Robin Hood – Unrivaled Archer

- id: `robin-hood-unrivaled-archer`
- status: Pending
- ability (triggered): FEED THE POOR — When you play this character, if an opponent has more cards in their hand than you, draw a card.
- ability (static): GOOD SHOT — During your turn, this character gains Evasive. (They can challenge characters with Evasive.)

## Scar – Mastermind

- id: `scar-mastermind`
- status: Pending
- ability (triggered): INSIDIOUS PLOT — When you play this character, chosen opposing character gets -5 ¤ this turn.

## Scar – Shameless Firebrand

- id: `scar-shameless-firebrand`
- status: Pending
- keywords: Shift (authored)
- ability (triggered): ROUSING SPEECH — When you play this character, ready your characters with cost 3 or less. They can't quest for the rest of this turn.

## Scepter of Arendelle

- id: `scepter-of-arendelle`
- status: Pending
- ability (activated): COMMAND — Chosen character gains Support this turn. (Whenever they quest, you may add their ¤ to another chosen character's ¤ this turn.)

## Sebastian – Court Composer

- id: `sebastian-court-composer`
- status: Authored
- keywords: Singer (authored)

## Shield of Virtue

- id: `shield-of-virtue`
- status: Pending
- ability (activated): FIREPROOF — Ready chosen character. They can't quest for the rest of this turn.

## Simba – Future King

- id: `simba-future-king`
- status: Pending
- ability (triggered): GUESS WHAT? — When you play this character, you may draw a card, then choose and discard a card.

## Simba – Protective Cub

- id: `simba-protective-cub`
- status: Authored
- keywords: Bodyguard (authored)

## Simba – Returned King

- id: `simba-returned-king`
- status: Pending
- keywords: Challenger (authored)
- ability (static): POUNCE — During your turn, this character gains Evasive. (They can challenge characters with Evasive.)

## Simba – Rightful Heir

- id: `simba-rightful-heir`
- status: Pending
- ability (triggered): I KNOW WHAT I HAVE TO DO — During your turn, whenever this character banishes another character in a challenge, you gain 1 lore.
- official clarification: Q: If I banish a shifted Floodborn card in a challenge while I have a card that lets me gain 1 lore when I banish a character, how much lore do I gain?
A: No matter how many cards are in a shifted character's stack, they still count as a single character. Only the top card of a shifted character's stack is considered banished for the purpose of effects like this.
Example: If you banish a shifted character with Simba - Rightful Heir, you still gain only 1 lore from his ability I Know What I Have to Do.

## Smash

- id: `smash`
- status: Pending
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1))), amount: Exactly(Fixed(3)))`
- effect: Deal 3 damage to chosen character.

## Stampede

- id: `stampede`
- status: Pending
- draft (Effects): `DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character, state: Some(Damaged)), quantity: Exactly(1))), amount: Exactly(Fixed(2)))`
- effect: Deal 2 damage to chosen damaged character.

## Starkey – Hook's Henchman

- id: `starkey-hooks-henchman`
- status: Pending
- ability (static): AYE AYE, CAPTAIN — While you have a Captain character in play, this character gets +1 ◊.

## Steal from the Rich

- id: `steal-from-the-rich`
- status: Pending
- effect: Whenever one of your characters quests this turn,
each opponent loses 1 lore.

## Stitch – Carefree Surfer

- id: `stitch-carefree-surfer`
- status: Pending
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
- status: Pending
- ability (activated): SLASH — Chosen character gets +1 ¤ this turn. If a character named Aladdin is chosen, he gets +2 ¤ instead.

## Sudden Chill

- id: `sudden-chill`
- status: Pending
- ability (static): static — A character with cost 2 or more can ⟳ to sing this song for free.
- note: character carries both abilities and effects
- effect: Each opponent chooses and discards a card.

## Sword of Truth

- id: `sword-of-truth`
- status: Pending
- ability (activated): FINAL ENCHANTMENT — Banish chosen Villain character.

## Tamatoa – So Shiny!

- id: `tamatoa-so-shiny`
- status: Pending
- ability (triggered): WHAT HAVE WE HERE? — When you play this character and whenever he quests, you may return an item card from your discard to your hand.
- ability (static): GLAM — This character gets +1 ◊ for each item you have in play.

## Tangle

- id: `tangle`
- status: Pending
- draft (Effects): `LoseLore(player: Opponent, amount: Fixed(1))`
- effect: Each opponent loses 1 lore.

## Te Kā – Heartless

- id: `te-k-heartless`
- status: Pending
- ability (triggered): SEEK THE HEART — During your turn, whenever this character banishes another character in a challenge, you gain 2 lore.

## Te Kā – The Burning One

- id: `te-k-the-burning-one`
- status: Authored
- keywords: Reckless (authored)

## The Beast is Mine!

- id: `the-beast-is-mine`
- status: Pending
- effect: Chosen character gains Reckless during their next
turn. (They can't quest and must challenge if able.)

## The Queen – Wicked and Vain

- id: `the-queen-wicked-and-vain`
- status: Pending
- ability (activated): I SUMMON THEE — Draw a card.
- official clarification: Q: If I use Freeze and choose to exert my opponent's The Queen - Wicked and Vain, will The Queen's exert ability I Summon Thee allow me to draw a card?
A: No. When an ability has a cost, the card's player must pay that cost in order to use the ability. If another effect exerts The Queen, you don't get to draw the card from I Summon Thee. Additionally, you won't be able to use that ability until The Queen is readied.

## Tigger – Wonderful Thing

- id: `tigger-wonderful-thing`
- status: Authored
- keywords: Evasive (authored)

## Timon – Grub Rustler

- id: `timon-grub-rustler`
- status: Pending
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Optional(effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), RemoveDamage(target: Referenced(Binding("chosen")), amount: UpTo(Fixed(1)))]), bind_outcome: None)))`
- ability (triggered): TASTES LIKE CHICKEN — When you play this character, you may remove up to 1 damage from chosen character.

## Tinker Bell – Giant Fairy

- id: `tinker-bell-giant-fairy`
- status: Pending
- keywords: Shift (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: DealDamage(target: Select(CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: AllMatching)), amount: Exactly(Fixed(1)))))`
- ability (triggered): ROCK THE BOAT — When you play this character, deal 1 damage to each opposing character.
- ability (triggered): PUNY PIRATE! — During your turn, whenever this character banishes another character in a challenge, you may deal 2 damage to chosen opposing character.

## Tinker Bell – Most Helpful

- id: `tinker-bell-most-helpful`
- status: Pending
- keywords: Evasive (authored)
- draft (Abilities): `Triggered(TriggeredAbility(trigger: ThisCardPlayed, effect: Sequence([Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Any, card_type: Character), quantity: Exactly(1)), bind: "chosen"), GrantKeyword(target: Binding("chosen"), keyword: Evasive, duration: ThisTurn)])))`
- ability (triggered): PIXIE DUST — When you play this character, chosen character gains Evasive this turn.

## Tinker Bell – Peter Pan's Ally

- id: `tinker-bell-peter-pans-ally`
- status: Pending
- keywords: Evasive (authored)
- ability (static): LOYAL AND DEVOTED — Your characters named Peter Pan gain Challenger +1. (They get +1 ¤ while challenging.)
- official clarification: Challenger is additive, meaning you add up all numerical instances of it for a combined
+N ¤ gain.
Example: If you have two of Tinker Bell - Peter Pan's Ally in play, each of them gives your Peter Pan characters Challenger +1, giving him a total of Challenger +2.

## Tinker Bell – Tiny Tactician

- id: `tinker-bell-tiny-tactician`
- status: Pending
- ability (activated): BATTLE PLANS — Draw a card, then choose and discard a card.

## Ursula – Power Hungry

- id: `ursula-power-hungry`
- status: Pending
- ability (triggered): IT'S TOO EASY! — When you play this character, each opponent loses 1 lore. You may draw a card for each 1 lore lost this way.

## Ursula's Cauldron

- id: `ursulas-cauldron`
- status: Pending
- ability (activated): PEER INTO THE DEPTHS — Look at the top 2 cards of your deck. Put one on the top of your deck and the other on the bottom.

## Ursula's Shell Necklace

- id: `ursulas-shell-necklace`
- status: Pending
- ability (triggered): NOW, SING! — Whenever you play a song, you may pay 1 ⬡ to draw a card.
- official clarification: Q: If one of my characters with a cost higher than 2 sings Be Our Guest while I have Ursula's Shell Necklace in play, can I apply the extra to pay the 1 ⬡ cost to use Ursula's Shell Necklace and draw a card?
A: No. The ink cost to use Ursula's Shell Necklace must be paid independently from the cost of playing the song.

## Vicious Betrayal

- id: `vicious-betrayal`
- status: Pending
- effect: Chosen character gets +2 ¤ this turn. If a Villain
character is chosen, they get +3 ¤ instead.

## White Rabbit's Pocket Watch

- id: `white-rabbits-pocket-watch`
- status: Pending
- ability (activated): I'M LATE! — Chosen character gains Rush this turn. (They can challenge the turn they're played.)

## Work Together

- id: `work-together`
- status: Pending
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
- status: Pending
- effect: Each opponent chooses and discards 2 cards.

## Yzma – Alchemist

- id: `yzma-alchemist`
- status: Pending
- ability (triggered): YOU'RE EXCUSED — Whenever this character quests, look at the top card of your deck. Put it on either the top or the bottom of your deck.

## Zeus – God of Lightning

- id: `zeus-god-of-lightning`
- status: Authored
- keywords: Rush, Challenger (authored)
