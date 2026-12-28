# Set 3 — Into the Inklands: encoding status

Last updated: 2026-12-28.

> Living document, regenerated after each encoding batch with
> `python3 scripts/gen-set-status.py`. Source of truth is the
> machine-checked matrix `cards/sets/set-3-coverage.ron`;
> this page is a projection of it, not an independent record.

## Summary

| Status | Meaning | Count |
| --- | --- | --- |
| Verified | encoded and exercised by a behavior test | 106 |
| Encoded | typed abilities, no test yet | 1 |
| Pending | `Unencoded` placeholder remains | 97 |
| Total | | 204 |

## Done — verified

| Card | Behavior test |
| --- | --- |
| `agrabah-marketplace` | `set_three_behavior::vanilla_location_representatives_enter_play_gain_lore_and_take_characters` |
| `ariel-adventurous-collector` | `set_three_behavior::ariel_adventurous_collector_grants_evasive_when_a_song_is_played` |
| `audrey-ramirez-the-engineer` | `scenario::audrey-ramirez-the-engineer` |
| `baloo-von-bruinwald-xiii` | `set_three_behavior::baloo_von_bruinwald_gains_lore_when_banished` |
| `billy-bones-keeper-of-the-map` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `bosss-orders` | `set_three_behavior::bosss_orders_grants_support_to_a_chosen_character` |
| `captain-amelia-first-in-command` | `set_three_behavior::evasive_during_your_turn_statics_turn_off_on_the_opponents_turn` |
| `chernabogs-followers-creatures-of-evil` | `scenario::chernabogs-followers-creatures-of-evil` |
| `chief-tui-proud-of-motunui` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `cleansing-rainwater` | `scenario::cleansing-rainwater` |
| `cursed-merfolk-ursulas-handiwork` | `set_three_behavior::cursed_merfolk_makes_the_challengers_player_discard_when_challenged` |
| `de-vil-manor-cruellas-estate` | `set_three_behavior::vanilla_location_representatives_enter_play_gain_lore_and_take_characters` |
| `della-duck-unstoppable-mom` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `dewey-showy-nephew` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `distract` | `set_three_behavior::distract_softens_a_character_and_draws` |
| `don-karnage-prince-of-pirates` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `eeyore-overstuffed-donkey` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `flintheart-glomgold-lone-cheater` | `set_three_behavior::evasive_during_your_turn_statics_turn_off_on_the_opponents_turn` |
| `flotsam-riffraff` | `scenario::flotsam-riffraff` |
| `forbidden-mountain-maleficents-castle` | `set_three_behavior::vanilla_location_representatives_enter_play_gain_lore_and_take_characters` |
| `friar-tuck-priest-of-nottingham` | `scenario::friar-tuck-priest-of-nottingham` |
| `genie-cramped-in-the-lamp` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `genie-supportive-friend` | `scenario::genie-supportive-friend` |
| `gramma-tala-keeper-of-ancient-stories` | `scenario::gramma-tala-keeper-of-ancient-stories` |
| `has-set-my-heaaaaaaart` | `scenario::has-set-my-heaaaaaaart` |
| `heal-what-has-been-hurt` | `set_three_behavior::heal_what_has_been_hurt_removes_damage_and_draws` |
| `helga-sinclair-femme-fatale` | `set_three_behavior::helga_sinclair_femme_fatale_deals_damage_on_quest_to_a_damaged_character` |
| `helga-sinclair-right-hand-woman` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `how-far-ill-go` | `scenario::how-far-ill-go` |
| `huey-savvy-nephew` | `set_three_behavior::huey_draws_three_when_dewey_and_louie_are_in_play` |
| `hydros-ice-titan` | `scenario::hydros-ice-titan` |
| `iago-pretty-polly` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `jafar-lamp-thief` | `set_three_behavior::jafar_lamp_thief_puts_the_chosen_card_on_top_and_the_other_on_the_bottom` |
| `jetsam-riffraff` | `scenario::jetsam-riffraff` |
| `jim-hawkins-thrill-seeker` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `joshua-sweet-the-doctor` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `kakamora-menacing-sailor` | `set_three_behavior::kakamora_menacing_sailor_steals_lore_when_played` |
| `kida-atlantean` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `kida-protector-of-atlantis` | `scenario::kida-protector-of-atlantis` |
| `kida-royal-warrior` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `king-louie-bandleader` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `kit-cloudkicker-navigator` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `kit-cloudkicker-spunky-bear-cub` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `kit-cloudkicker-tough-guy` | `set_three_behavior::kit_cloudkicker_tough_guy_returns_a_small_opposing_character_when_played` |
| `last-ditch-effort` | `set_three_behavior::last_ditch_effort_exerts_an_opponent_and_arms_a_challenger` |
| `lena-sabrewing-rebellious-teenager` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `little-john-robins-pal` | `set_three_behavior::evasive_during_your_turn_statics_turn_off_on_the_opponents_turn` |
| `louie-chill-nephew` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `lucky-the-15th-puppy` | `scenario::lucky-the-15th-puppy` |
| `lythos-rock-titan` | `scenario::lythos-rock-titan` |
| `madame-medusa-the-boss` | `set_three_behavior::madame_medusa_banishes_a_small_opposing_character_when_played` |
| `magic-broom-dancing-duster` | `scenario::magic-broom-dancing-duster` |
| `magica-de-spell-ambitious-witch` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `magica-de-spell-the-midas-touch` | `scenario::magica-de-spell-the-midas-touch` |
| `maid-marian-delightful-dreamer` | `set_three_behavior::maid_marian_softens_a_chosen_character_when_played` |
| `mama-odie-voice-of-wisdom` | `scenario::mama-odie-voice-of-wisdom` |
| `mauis-place-of-exile-hidden-island` | `set_three_behavior::mauis_place_of_exile_grants_resist_while_here` |
| `mcduck-manor-scrooges-mansion` | `set_three_behavior::vanilla_location_representatives_enter_play_gain_lore_and_take_characters` |
| `mickey-mouse-stalwart-explorer` | `scenario::mickey-mouse-stalwart-explorer` |
| `milo-thatch-clever-cartographer` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `milo-thatch-spirited-scholar` | `set_three_behavior::at_location_strength_statics_apply_only_while_at_the_location` |
| `minnie-mouse-funky-spelunker` | `set_three_behavior::at_location_strength_statics_apply_only_while_at_the_location` |
| `miss-bianca-rescue-aid-society-agent` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `moana-undeterred-voyager` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `mr-snoops-inept-businessman` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `mufasa-champion-of-the-pride-lands` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `nala-fierce-friend` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `nani-protective-sister` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `never-land-mermaid-lagoon` | `set_three_behavior::vanilla_location_representatives_enter_play_gain_lore_and_take_characters` |
| `nottingham-prince-johns-castle` | `set_three_behavior::vanilla_location_representatives_enter_play_gain_lore_and_take_characters` |
| `nutsy-vulture-henchman` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `orville-ace-pilot` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `patch-intimidating-pup` | `scenario::patch-intimidating-pup` |
| `peter-pan-never-land-hero` | `scenario::peter-pan-never-land-hero` |
| `pluto-mickeys-clever-friend` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `prince-eric-expert-helmsman` | `set_three_behavior::prince_eric_banishes_a_chosen_character_when_banished` |
| `prince-john-phony-king` | `scenario::prince-john-phony-king` |
| `pyros-lava-titan` | `set_three_behavior::pyros_lava_titan_readies_a_chosen_character_after_a_banishing_challenge` |
| `queen-of-hearts-wonderland-empress` | `scenario::queen-of-hearts-wonderland-empress` |
| `razoul-palace-guard` | `scenario::razoul-palace-guard` |
| `robin-hood-beloved-outlaw` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `robin-hood-champion-of-sherwood` | `set_three_behavior::robin_hood_champion_of_sherwood_gains_lore_after_a_banishing_challenge` |
| `robin-hood-daydreamer` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `rolly-hungry-pup` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `scrooge-mcduck-uncle-moneybags` | `scenario::scrooge-mcduck-uncle-moneybags` |
| `simba-scrappy-cub` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `sir-hiss-aggravating-asp` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `skippy-energetic-rabbit` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `slightly-lost-boy` | `scenario::slightly-lost-boy` |
| `starkey-devious-pirate` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `stitch-covert-agent` | `set_three_behavior::stitch_covert_agent_gains_ward_while_at_a_location` |
| `stitch-little-rocket` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `strike-a-good-match` | `set_three_behavior::strike_a_good_match_draws_then_discards` |
| `thaddeus-e-klang-metallic-leader` | `set_three_behavior::thaddeus_quests_for_damage_only_while_at_a_location` |
| `the-firebird-force-of-destruction` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `the-queen-hateful-rival` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `the-queen-mirror-seeker` | `scenario::the-queen-mirror-seeker` |
| `tianas-palace-jazz-restaurant` | `set_three_behavior::tianas_palace_protects_characters_here_from_challenges` |
| `tinker-bell-generous-fairy` | `scenario::tinker-bell-generous-fairy` |
| `trigger-not-so-sharp-shooter` | `scenario::trigger-not-so-sharp-shooter` |
| `ursula-sea-witch` | `scenario::ursula-sea-witch` |
| `webby-vanderquack-enthusiastic-duck` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `wendy-darling-authority-on-peter-pan` | `set_three_behavior::keyword_representatives_carry_their_keywords` |
| `wendy-darling-talented-sailor` | `set_three_behavior::vanilla_character_representatives_play_quest_across_the_turn_boundary` |
| `wildcat-mechanic` | `scenario::wildcat-mechanic` |
| `zazu-steward-of-the-pride-lands` | `set_three_behavior::zazu_gains_lore_while_at_a_location` |

## Encoded, awaiting a behavior test

| Card |
| --- |
| `magic-broom-the-big-sweeper` |

## Still needed

| Card | What it still needs |
| --- | --- |
| `99-puppies` | _not yet triaged in detail_ |
| `airfoil` | _not yet triaged in detail_ |
| `alice-tea-alchemist` | _not yet triaged in detail_ |
| `and-then-along-came-zeus` | _not yet triaged in detail_ |
| `aurelian-gyrosensor` | _not yet triaged in detail_ |
| `ba-boom` | _not yet triaged in detail_ |
| `belles-house-maurices-workshop` | _not yet triaged in detail_ |
| `bernard-brand-new-agent` | _not yet triaged in detail_ |
| `bestow-a-gift` | _not yet triaged in detail_ |
| `captain-hook-master-swordsman` | _not yet triaged in detail_ |
| `captain-hooks-rapier` | _not yet triaged in detail_ |
| `chernabog-evildoer` | _not yet triaged in detail_ |
| `cubby-mighty-lost-boy` | _not yet triaged in detail_ |
| `dalmatian-puppy-tail-wagger` | _not yet triaged in detail_ |
| `diablo-faithful-pet` | _not yet triaged in detail_ |
| `divebomb` | _not yet triaged in detail_ |
| `fang-river-city` | _not yet triaged in detail_ |
| `friend-like-me` | _not yet triaged in detail_ |
| `gizmosuit` | _not yet triaged in detail_ |
| `gramma-tala-spirit-of-the-ocean` | _not yet triaged in detail_ |
| `gustav-the-giant-terror-of-the-kingdom` | _not yet triaged in detail_ |
| `gyro-gearloose-gadget-whiz` | _not yet triaged in detail_ |
| `hades-hotheaded-ruler` | _not yet triaged in detail_ |
| `heart-of-atlantis` | _not yet triaged in detail_ |
| `heart-of-te-fiti` | _not yet triaged in detail_ |
| `heihei-accidental-explorer` | _not yet triaged in detail_ |
| `helga-sinclair-vengeful-partner` | _not yet triaged in detail_ |
| `hydra-deadly-serpent` | _not yet triaged in detail_ |
| `i-will-find-my-way` | _not yet triaged in detail_ |
| `it-calls-me` | _not yet triaged in detail_ |
| `ive-got-a-dream` | _not yet triaged in detail_ |
| `jafar-striking-illusionist` | _not yet triaged in detail_ |
| `jim-hawkins-space-traveler` | _not yet triaged in detail_ |
| `john-silver-greedy-treasure-seeker` | _not yet triaged in detail_ |
| `jolly-roger-hooks-ship` | _not yet triaged in detail_ |
| `kuzcos-palace-home-of-the-emperor` | _not yet triaged in detail_ |
| `little-john-resourceful-outlaw` | _not yet triaged in detail_ |
| `lucky-dime` | _not yet triaged in detail_ |
| `lyle-tiberius-rourke-cunning-mercenary` | _not yet triaged in detail_ |
| `magic-broom-swift-cleaner` | _not yet triaged in detail_ |
| `magic-carpet-flying-rug` | _not yet triaged in detail_ |
| `magica-de-spell-thieving-sorceress` | _not yet triaged in detail_ |
| `maleficent-mistress-of-all-evil` | _not yet triaged in detail_ |
| `mama-odie-mystical-maven` | _not yet triaged in detail_ |
| `map-of-treasure-planet` | _not yet triaged in detail_ |
| `maui-soaring-demigod` | _not yet triaged in detail_ |
| `maui-whale` | _not yet triaged in detail_ |
| `mauis-fish-hook` | _not yet triaged in detail_ |
| `mickey-mouse-trumpeter` | _not yet triaged in detail_ |
| `milo-thatch-king-of-atlantis` | _not yet triaged in detail_ |
| `minnie-mouse-musical-artist` | _not yet triaged in detail_ |
| `moana-born-leader` | _not yet triaged in detail_ |
| `morph-space-goo` | _not yet triaged in detail_ |
| `motunui-island-paradise` | _not yet triaged in detail_ |
| `mr-smee-bumbling-mate` | _not yet triaged in detail_ |
| `olympus-would-be-that-way` | _not yet triaged in detail_ |
| `on-your-feet-now` | _not yet triaged in detail_ |
| `perdita-devoted-mother` | _not yet triaged in detail_ |
| `peter-pan-lost-boy-leader` | _not yet triaged in detail_ |
| `peter-pan-pirates-bane` | _not yet triaged in detail_ |
| `piglet-pooh-pirate-captain` | _not yet triaged in detail_ |
| `pluto-determined-defender` | _not yet triaged in detail_ |
| `pluto-friendly-pooch` | _not yet triaged in detail_ |
| `pongo-determined-father` | _not yet triaged in detail_ |
| `pride-lands-pride-rock` | _not yet triaged in detail_ |
| `pua-potbellied-buddy` | _not yet triaged in detail_ |
| `quick-patch` | _not yet triaged in detail_ |
| `rafiki-mystical-fighter` | _not yet triaged in detail_ |
| `repair` | _not yet triaged in detail_ |
| `rise-of-the-titans` | _not yet triaged in detail_ |
| `rls-legacy-solar-galleon` | _not yet triaged in detail_ |
| `robins-bow` | _not yet triaged in detail_ |
| `rufus-orphanage-cat` | _not yet triaged in detail_ |
| `scrooge-mcduck-richest-duck-in-the-world` | _not yet triaged in detail_ |
| `scrooges-top-hat` | _not yet triaged in detail_ |
| `scroop-backstabber` | _not yet triaged in detail_ |
| `shenzi-hyena-pack-leader` | _not yet triaged in detail_ |
| `sheriff-of-nottingham-corrupt-official` | _not yet triaged in detail_ |
| `simba-fighting-prince` | _not yet triaged in detail_ |
| `simba-rightful-king` | _not yet triaged in detail_ |
| `starlight-vial` | _not yet triaged in detail_ |
| `stratos-tornado-titan` | _not yet triaged in detail_ |
| `sumerian-talisman` | _not yet triaged in detail_ |
| `the-bare-necessities` | _not yet triaged in detail_ |
| `the-bayou-mysterious-swamp` | _not yet triaged in detail_ |
| `the-boss-is-on-a-roll` | _not yet triaged in detail_ |
| `the-lamp` | _not yet triaged in detail_ |
| `the-queens-castle-mirror-chamber` | _not yet triaged in detail_ |
| `the-sorcerers-hat` | _not yet triaged in detail_ |
| `the-sorcerers-tower-wondrous-workspace` | _not yet triaged in detail_ |
| `tinker-bell-very-clever-fairy` | _not yet triaged in detail_ |
| `treasure-guardian-protector-of-the-cave` | _not yet triaged in detail_ |
| `ursula-deceiver` | _not yet triaged in detail_ |
| `ursula-deceiver-of-all` | _not yet triaged in detail_ |
| `vault-door` | _not yet triaged in detail_ |
| `voyage` | _not yet triaged in detail_ |
| `wildcats-wrench` | _not yet triaged in detail_ |
