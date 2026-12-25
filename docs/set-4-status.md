# Set 4 — Ursula's Return: encoding status

Last updated: 2026-12-25.

> Living document, regenerated after each encoding batch with
> `python3 scripts/gen-set-status.py`. Source of truth is the
> machine-checked matrix `cards/sets/set-4-coverage.ron`;
> this page is a projection of it, not an independent record.

## Summary

| Status | Meaning | Count |
| --- | --- | --- |
| Verified | encoded and exercised by a behavior test | 48 |
| Encoded | typed abilities, no test yet | 23 |
| Pending | `Unencoded` placeholder remains | 133 |
| Total | | 204 |

## Done — verified

| Card | Behavior test |
| --- | --- |
| `agustin-madrigal-clumsy-dad` | `set_four_behavior::bodyguard_representatives_gate_the_opposing_challenge` |
| `aladdin-brave-rescuer` | `set_four_behavior::aladdin_brave_rescuer_banishes_a_chosen_item_on_quest` |
| `aladdin-resolute-swordsman` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `antonio-madrigal-animal-expert` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `arges-the-cyclops` | `set_four_behavior::bodyguard_representatives_gate_the_opposing_challenge` |
| `ariel-singing-mermaid` | `set_four_behavior::keyword_representatives_carry_their_keywords` |
| `aurora-tranquil-princess` | `set_four_behavior::keyword_representatives_carry_their_keywords` |
| `beast-thick-skinned` | `set_four_behavior::evasive_and_resist_representatives_resolve_challenges` |
| `benja-bold-uniter` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `chien-po-imperial-soldier` | `set_four_behavior::bodyguard_representatives_gate_the_opposing_challenge` |
| `daisy-duck-lovely-lady` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `fa-li-mulans-mother` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `felix-madrigal-fun-loving-family-man` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `field-of-ice` | `set_four_behavior::field_of_ice_grants_resist_to_played_characters_until_your_next_turn` |
| `flotsam-jetsam-entangling-eels` | `set_four_behavior::shift_entangling_eels_covers_a_dual_named_stack_and_pays_its_discard_cost` |
| `gus-champion-of-cheese` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `hades-meticulous-plotter` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `hercules-beloved-hero` | `set_four_behavior::bodyguard_representatives_gate_the_opposing_challenge` |
| `hercules-clumsy-kid` | `set_four_behavior::challenger_and_rush_representatives_apply_their_bonuses` |
| `hercules-daring-demigod` | `set_four_behavior::challenger_and_rush_representatives_apply_their_bonuses` |
| `john-silver-terror-of-the-realm` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `khan-beloved-steed` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `li-shang-generals-son` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `li-shang-imperial-captain` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `li-shang-valorous-general` | `set_four_behavior::li_shang_valorous_general_buffs_characters_with_four_or_more_strength` |
| `luisa-madrigal-magically-strong-one` | `set_four_behavior::challenger_and_rush_representatives_apply_their_bonuses` |
| `magic-broom-lively-sweeper` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `magical-maid-feather-duster` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `mirabel-madrigal-prophecy-finder` | `set_four_behavior::keyword_representatives_carry_their_keywords` |
| `mulan-armored-fighter` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `nessus-river-guardian` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `olaf-carrot-enthusiast` | `set_four_behavior::olaf_carrot_enthusiast_gives_other_characters_his_strength_on_quest` |
| `olaf-trusting-companion` | `set_four_behavior::keyword_representatives_carry_their_keywords` |
| `pain-immortal-sidekick` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `pegasus-flying-steed` | `set_four_behavior::evasive_and_resist_representatives_resolve_challenges` |
| `pegasus-gift-for-hercules` | `set_four_behavior::evasive_and_resist_representatives_resolve_challenges` |
| `pete-rotten-guy` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `pico-helpful-toucan` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `prince-eric-seafaring-prince` | `set_four_behavior::bodyguard_representatives_gate_the_opposing_challenge` |
| `sisu-wise-friend` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `stitch-alien-dancer` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `tick-tock-ever-present-pursuer` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `tong-survivor` | `set_four_behavior::keyword_representatives_carry_their_keywords` |
| `tor-florist` | `set_four_behavior::vanilla_character_representatives_play_and_quest` |
| `tuk-tuk-curious-partner` | `set_four_behavior::evasive_and_resist_representatives_resolve_challenges` |
| `ursula-mad-sea-witch` | `set_four_behavior::challenger_and_rush_representatives_apply_their_bonuses` |
| `ursula-vanessa` | `set_four_behavior::keyword_representatives_carry_their_keywords` |
| `yao-imperial-soldier` | `set_four_behavior::challenger_and_rush_representatives_apply_their_bonuses` |

## Encoded, awaiting a behavior test

| Card |
| --- |
| `a-pirates-life` |
| `brawl` |
| `cogsworth-majordomo` |
| `daisy-duck-musketeer-spy` |
| `dang-hu-talon-chief` |
| `donald-duck-musketeer-soldier` |
| `jaq-connoisseur-of-climbing` |
| `ling-imperial-soldier` |
| `lumiere-fiery-friend` |
| `magic-broom-aerial-cleaner` |
| `mickey-mouse-leader-of-the-band` |
| `mickey-mouse-playful-sorcerer` |
| `mickey-mouse-standard-bearer` |
| `minnie-mouse-musketeer-champion` |
| `mulan-enemy-of-entanglement` |
| `philoctetes-no-nonsense-instructor` |
| `prince-phillip-warden-of-the-woods` |
| `raya-unstoppable-force` |
| `seldom-all-they-seem` |
| `sisu-daring-visitor` |
| `swing-into-action` |
| `the-muses-proclaimers-of-heroes` |
| `transformed-chef-castle-stove` |

## Still needed

| Card | What it still needs |
| --- | --- |
| `alma-madrigal-family-matriarch` | _not yet triaged in detail_ |
| `anna-braving-the-storm` | _not yet triaged in detail_ |
| `anna-true-hearted` | _not yet triaged in detail_ |
| `ariel-determined-mermaid` | _not yet triaged in detail_ |
| `ariel-sonic-warrior` | _not yet triaged in detail_ |
| `ariel-treasure-collector` | _not yet triaged in detail_ |
| `ariels-grotto-a-secret-place` | _not yet triaged in detail_ |
| `atlantica-concert-hall` | _not yet triaged in detail_ |
| `aurora-lore-guardian` | _not yet triaged in detail_ |
| `avalanche` | _not yet triaged in detail_ |
| `be-king-undisputed` | _not yet triaged in detail_ |
| `beast-wounded` | _not yet triaged in detail_ |
| `belle-accomplished-mystic` | _not yet triaged in detail_ |
| `belle-untrained-mystic` | _not yet triaged in detail_ |
| `bruno-madrigal-out-of-the-shadows` | _not yet triaged in detail_ |
| `bruno-madrigal-undetected-uncle` | _not yet triaged in detail_ |
| `brunos-return` | _not yet triaged in detail_ |
| `camilo-madrigal-prankster` | _not yet triaged in detail_ |
| `casa-madrigal-casita` | _not yet triaged in detail_ |
| `chi-fu-imperial-advisor` | _not yet triaged in detail_ |
| `cinderella-melody-weaver` | _not yet triaged in detail_ |
| `cri-kee-lucky-cricket` | _not yet triaged in detail_ |
| `diablo-devoted-herald` | _not yet triaged in detail_ |
| `diablo-maleficents-spy` | _not yet triaged in detail_ |
| `dig-a-little-deeper` | _not yet triaged in detail_ |
| `dodge` | _not yet triaged in detail_ |
| `dolores-madrigal-easy-listener` | _not yet triaged in detail_ |
| `donald-duck-buccaneer` | _not yet triaged in detail_ |
| `elsa-storm-chaser` | _not yet triaged in detail_ |
| `fa-zhou-mulans-father` | _not yet triaged in detail_ |
| `first-aid` | _not yet triaged in detail_ |
| `flotsam-ursulas-baby` | _not yet triaged in detail_ |
| `flounder-collectors-companion` | _not yet triaged in detail_ |
| `flynn-rider-frenemy` | _not yet triaged in detail_ |
| `fortisphere` | _not yet triaged in detail_ |
| `gaston-despicable-dealer` | _not yet triaged in detail_ |
| `glean` | _not yet triaged in detail_ |
| `golden-harp-enchanter-of-the-land` | _not yet triaged in detail_ |
| `goofy-musketeer-swordsman` | _not yet triaged in detail_ |
| `goofy-super-goof` | _not yet triaged in detail_ |
| `great-stone-dragon` | _not yet triaged in detail_ |
| `gunther-interior-designer` | _not yet triaged in detail_ |
| `hades-double-dealer` | _not yet triaged in detail_ |
| `hans-noble-scoundrel` | _not yet triaged in detail_ |
| `heihei-bumbling-rooster` | _not yet triaged in detail_ |
| `hera-queen-of-the-gods` | _not yet triaged in detail_ |
| `hidden-cove-tranquil-haven` | _not yet triaged in detail_ |
| `hidden-inkcaster` | _not yet triaged in detail_ |
| `i-find-em-i-flatten-em` | _not yet triaged in detail_ |
| `ice-block` | _not yet triaged in detail_ |
| `iduna-caring-mother` | _not yet triaged in detail_ |
| `imperial-bow` | _not yet triaged in detail_ |
| `imperial-proclamation` | _not yet triaged in detail_ |
| `isabela-madrigal-golden-child` | _not yet triaged in detail_ |
| `jasmine-desert-warrior` | _not yet triaged in detail_ |
| `jetsam-ursulas-baby` | _not yet triaged in detail_ |
| `julieta-madrigal-excellent-cook` | _not yet triaged in detail_ |
| `lefou-opportunistic-flunky` | _not yet triaged in detail_ |
| `look-at-this-family` | _not yet triaged in detail_ |
| `lost-in-the-woods` | _not yet triaged in detail_ |
| `luisa-madrigal-rock-of-the-family` | _not yet triaged in detail_ |
| `magic-broom-brigade-commander` | _not yet triaged in detail_ |
| `magic-broom-illuminary-keeper` | _not yet triaged in detail_ |
| `make-the-potion` | _not yet triaged in detail_ |
| `marshmallow-terrifying-snowman` | _not yet triaged in detail_ |
| `max-loyal-sheepdog` | _not yet triaged in detail_ |
| `medallion-weights` | _not yet triaged in detail_ |
| `megara-captivating-cynic` | _not yet triaged in detail_ |
| `megara-liberated-one` | _not yet triaged in detail_ |
| `mickey-mouse-musketeer-captain` | _not yet triaged in detail_ |
| `mirabel-madrigal-gift-of-the-family` | _not yet triaged in detail_ |
| `miracle-candle` | _not yet triaged in detail_ |
| `mrs-potts-enchanted-teapot` | _not yet triaged in detail_ |
| `mulan-elite-archer` | _not yet triaged in detail_ |
| `mulan-injured-soldier` | _not yet triaged in detail_ |
| `mystical-rose` | _not yet triaged in detail_ |
| `namaari-heir-of-fang` | _not yet triaged in detail_ |
| `noi-acrobatic-baby` | _not yet triaged in detail_ |
| `one-last-hope` | _not yet triaged in detail_ |
| `panic-immortal-sidekick` | _not yet triaged in detail_ |
| `pascal-inquisitive-pet` | _not yet triaged in detail_ |
| `pegasus-cloud-racer` | _not yet triaged in detail_ |
| `pepa-madrigal-weather-maker` | _not yet triaged in detail_ |
| `pete-born-to-cheat` | _not yet triaged in detail_ |
| `peter-pan-shadow-finder` | _not yet triaged in detail_ |
| `piglet-sturdy-swordsman` | _not yet triaged in detail_ |
| `pluto-rescue-dog` | _not yet triaged in detail_ |
| `poor-unfortunate-souls` | _not yet triaged in detail_ |
| `prince-eric-ursulas-groom` | _not yet triaged in detail_ |
| `prince-phillip-gallant-defender` | _not yet triaged in detail_ |
| `prince-phillip-vanquisher-of-foes` | _not yet triaged in detail_ |
| `rajah-royal-protector` | _not yet triaged in detail_ |
| `rapunzel-appreciative-artist` | _not yet triaged in detail_ |
| `raya-fierce-protector` | _not yet triaged in detail_ |
| `raya-guardian-of-the-dragon-gem` | _not yet triaged in detail_ |
| `record-player` | _not yet triaged in detail_ |
| `rls-legacys-cannon` | _not yet triaged in detail_ |
| `rose-lantern` | _not yet triaged in detail_ |
| `scuttle-expert-on-humans` | _not yet triaged in detail_ |
| `second-star-to-the-right` | _not yet triaged in detail_ |
| `sign-the-scroll` | _not yet triaged in detail_ |
| `signed-contract` | _not yet triaged in detail_ |
| `sisu-emboldened-warrior` | _not yet triaged in detail_ |
| `sisu-empowered-sibling` | _not yet triaged in detail_ |
| `snuggly-duckling-disreputable-pub` | _not yet triaged in detail_ |
| `the-fates-only-one-eye` | _not yet triaged in detail_ |
| `the-mob-song` | _not yet triaged in detail_ |
| `the-plank` | _not yet triaged in detail_ |
| `the-queen-diviner` | _not yet triaged in detail_ |
| `the-underworld-river-styx` | _not yet triaged in detail_ |
| `the-wall-border-fortress` | _not yet triaged in detail_ |
| `thebes-the-big-olive` | _not yet triaged in detail_ |
| `training-grounds-impossible-pillar` | _not yet triaged in detail_ |
| `treasures-untold` | _not yet triaged in detail_ |
| `triton-champion-of-atlantica` | _not yet triaged in detail_ |
| `triton-discerning-king` | _not yet triaged in detail_ |
| `triton-young-prince` | _not yet triaged in detail_ |
| `tritons-decree` | _not yet triaged in detail_ |
| `tritons-trident` | _not yet triaged in detail_ |
| `tuk-tuk-lively-partner` | _not yet triaged in detail_ |
| `under-the-sea` | _not yet triaged in detail_ |
| `ursula-erics-bride` | _not yet triaged in detail_ |
| `ursula-sea-witch-queen` | _not yet triaged in detail_ |
| `ursulas-garden-full-of-the-unfortunate` | _not yet triaged in detail_ |
| `ursulas-lair-eye-of-the-storm` | _not yet triaged in detail_ |
| `ursulas-plan` | _not yet triaged in detail_ |
| `ursulas-trickery` | _not yet triaged in detail_ |
| `vision-slab` | _not yet triaged in detail_ |
| `vitalisphere` | _not yet triaged in detail_ |
| `we-dont-talk-about-bruno` | _not yet triaged in detail_ |
| `winter-camp-medical-tent` | _not yet triaged in detail_ |
| `yen-sid-powerful-sorcerer` | _not yet triaged in detail_ |
| `zeus-mr-lightning-bolts` | _not yet triaged in detail_ |
