# Set 2 — Rise of the Floodborn: encoding status

Last updated: 2026-12-25.

> Living document, regenerated after each encoding batch with
> `python3 scripts/gen-set-status.py`. Source of truth is the
> machine-checked matrix `cards/sets/set-2-coverage.ron`;
> this page is a projection of it, not an independent record.

## Summary

| Status | Meaning | Count |
| --- | --- | --- |
| Verified | encoded and exercised by a behavior test | 204 |
| Encoded | typed abilities, no test yet | 0 |
| Pending | `Unencoded` placeholder remains | 0 |
| Total | | 204 |

## Done — verified

| Card | Behavior test |
| --- | --- |
| `alice-growing-girl` | `set_two_behavior::alice_growinggirl_grants_support_to_others_and_conditional_lore_at_ten_strength` |
| `arthur-trained-swordsman` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `arthur-wizards-apprentice` | `set_two_behavior::arthur_wizards_apprentice_returns_another_character_to_gain_lore` |
| `baloo-fun-loving-bear` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `bashful-hopeless-romantic` | `set_two_behavior::bashful_hopeless_romantic_quests_only_with_another_seven_dwarfs_in_play` |
| `basil-great-mouse-detective` | `set_two_behavior::basil_great_mouse_detective_draws_two_on_a_shift_play_and_not_on_a_base_play` |
| `basil-of-baker-street` | `set_two_behavior::support_representatives_boost_another_character_until_the_turn_ends` |
| `basil-perceptive-investigator` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `beast-forbidding-recluse` | `set_two_behavior::damage_representatives_deal_their_printed_damage` |
| `beast-relentless` | `set_two_behavior::beast_relentless_readies_on_opposing_damage_and_may_be_declined` |
| `beast-selfless-protector` | `set_two_behavior::beast_selfless_protector_redirects_effect_and_challenge_damage_to_itself` |
| `beast-tragic-hero` | `set_two_behavior::beast_tragic_hero_start_of_turn_draws_when_undamaged_and_boosts_when_damaged` |
| `belle-bookworm` | `set_two_behavior::stats_representatives_shift_their_printed_statistics` |
| `belle-hidden-archer` | `set_two_behavior::belle_hidden_archer_makes_the_challenger_discard_their_hand` |
| `benja-guardian-of-the-dragon-gem` | `set_two_behavior::banish_representatives_remove_chosen_cards_from_play` |
| `bibbidi-bobbidi-boo` | `set_two_behavior::bibbidi_bobbidi_boo_returns_a_character_and_plays_a_same_cost_character_free` |
| `binding-contract` | `set_two_behavior::binding_contract_exerts_a_chosen_character_through_its_own_exertion` |
| `blue-fairy-rewarding-good-deeds` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `boun-precocious-entrepreneur` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `bounce` | `set_two_behavior::bounce_returns_one_of_yours_to_hand_and_another_to_its_owners_hand` |
| `bucky-squirrel-squeak-tutor` | `set_two_behavior::bucky_squirrel_squeak_tutor_shift_floodborn_play_discards_and_base_play_does_not` |
| `card-soldiers-full-deck` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `caterpillar-calm-and-collected` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `charge` | `set_two_behavior::charge_grants_challenger_and_resist_until_the_turn_ends` |
| `cheshire-cat-always-grinning` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `cheshire-cat-from-the-shadows` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `chief-bogo-respected-officer` | `set_two_behavior::chief_bogo_respected_officer_damages_each_opposing_character_on_a_floodborn_play` |
| `chip-the-teacup-gentle-soul` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `christopher-robin-adventurer` | `set_two_behavior::christopher_robin_adventurer_ready_step_gains_lore_only_with_two_other_characters` |
| `cinderella-ballroom-sensation` | `set_two_behavior::singer_representatives_exert_to_sing_their_singer_value` |
| `cinderella-knight-in-training` | `set_two_behavior::drawdiscard_representatives_draw_and_relinquish_cards` |
| `cinderella-stouthearted` | `set_two_behavior::cinderella_stouthearted_challenges_ready_characters_after_a_song_until_turn_end` |
| `cobra-bubbles-just-a-social-worker` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `cogsworth-grandfather-clock` | `set_two_behavior::resist_representatives_reduce_damage_and_grant_resist` |
| `cogsworth-talking-clock` | `set_two_behavior::cogsworth_talking_clock_grants_exert_gain_lore_to_reckless_bearers_only` |
| `croquet-mallet` | `set_two_behavior::croquet_mallet_banishes_itself_to_grant_rush_for_the_turn` |
| `cruella-de-vil-fashionable-cruiser` | `set_two_behavior::cruella_de_vil_fashionable_cruiser_gains_evasive_only_during_her_turn` |
| `cruella-de-vil-perfectly-wretched` | `set_two_behavior::stats_representatives_shift_their_printed_statistics` |
| `daisy-duck-secret-agent` | `set_two_behavior::daisy_duck_secret_agent_makes_each_opponent_discard_a_card_on_quest` |
| `dinner-bell` | `set_two_behavior::dinner_bell_draws_for_damage_and_banishes_the_chosen_character` |
| `doc-leader-of-the-seven-dwarfs` | `set_two_behavior::doc_leader_of_the_seven_dwarfs_reduces_the_next_character_play_by_one` |
| `donald-duck-deep-sea-diver` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `donald-duck-not-again` | `set_two_behavior::donald_duck_not_again_gets_plus_one_lore_per_damage_on_him` |
| `donald-duck-perfect-gentleman` | `set_two_behavior::donald_duck_perfect_gentleman_lets_each_player_choose_their_own_draw` |
| `donald-duck-sleepwalker` | `set_two_behavior::donald_duck_sleepwalker_gains_strength_when_an_action_is_played` |
| `dopey-always-playful` | `set_two_behavior::dopey_always_playful_boosts_other_seven_dwarfs_until_his_controllers_next_turn` |
| `dr-facilier-fortune-teller` | `set_two_behavior::dr_facilier_fortune_teller_denies_questing_during_the_targets_next_turn` |
| `dr-facilier-savvy-opportunist` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `dragon-gem` | `set_two_behavior::dragon_gem_returns_a_support_character_from_discard_to_hand` |
| `duke-weaselton-small-time-crook` | `set_two_behavior::ward_representatives_turn_away_opposing_targets` |
| `eli-la-bouff-big-daddy` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `elsa-gloves-off` | `set_two_behavior::elsa_gloves_off_gains_three_strength_only_while_challenging` |
| `enchantress-unexpected-judge` | `set_two_behavior::enchantress_gets_plus_two_strength_only_while_her_challenge_is_in_progress` |
| `eudora-accomplished-seamstress` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `fairy-godmother-here-to-help` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `fairy-godmother-mystic-armorer` | `set_two_behavior::fairy_godmother_mystic_armorer_grants_challenger_and_banish_return_for_the_turn` |
| `fairy-godmother-pure-heart` | `set_two_behavior::fairy_godmother_pure_heart_exerts_a_chosen_character_on_cinderella` |
| `falling-down-the-rabbit-hole` | `set_two_behavior::falling_down_the_rabbit_hole_puts_each_players_chosen_character_into_their_inkwell` |
| `fang-crossbow` | `set_two_behavior::fang_crossbow_weakens_a_character_and_banishes_dragons` |
| `felicia-always-hungry` | `set_two_behavior::reckless_representatives_cannot_quest_and_must_challenge` |
| `fidget-ratigans-henchman` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `flynn-rider-confident-vagabond` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `flynn-rider-his-own-biggest-fan` | `set_two_behavior::flynn_rider_his_own_biggest_fan_loses_lore_for_cards_in_opponents_hands` |
| `four-dozen-eggs` | `set_two_behavior::four_dozen_eggs_grants_resist_until_the_start_of_your_next_turn` |
| `gaston-baritone-bully` | `set_two_behavior::singer_representatives_exert_to_sing_their_singer_value` |
| `gaston-intellectual-powerhouse` | `set_two_behavior::gaston_intellectual_powerhouse_looks_at_top_three_and_may_take_one_into_hand` |
| `gaston-scheming-suitor` | `set_two_behavior::gaston_scheming_suitor_gets_plus_three_strength_while_an_opponent_hand_is_empty` |
| `go-the-distance` | `set_two_behavior::go_the_distance_readies_a_damaged_character_and_denies_questing` |
| `goofy-knight-for-a-day` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `grand-duke-advisor-to-the-king` | `set_two_behavior::grand_duke_boosts_only_prince_princess_king_and_queen_characters` |
| `grand-pabbie-oldest-and-wisest` | `set_two_behavior::grand_pabbie_gains_two_lore_when_you_remove_damage` |
| `gruesome-and-grim` | `set_two_behavior::gruesome_and_grim_plays_a_free_rush_character_and_banishes_it_at_end_of_turn` |
| `grumpy-bad-tempered` | `set_two_behavior::stats_representatives_shift_their_printed_statistics` |
| `gumbo-pot` | `set_two_behavior::gumbo_pot_exerts_itself_to_remove_one_damage_from_up_to_two_characters` |
| `happy-good-natured` | `set_two_behavior::support_representatives_boost_another_character_until_the_turn_ends` |
| `heihei-persistent-presence` | `set_two_behavior::heihei_persistent_presence_returns_to_hand_when_banished_in_a_challenge` |
| `hercules-divine-hero` | `set_two_behavior::resist_representatives_reduce_damage_and_grant_resist` |
| `hercules-hero-in-training` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `hiram-flaversham-toymaker` | `set_two_behavior::hiram_flaversham_banishes_an_item_to_draw_two_on_play_and_on_quest` |
| `hold-still` | `set_two_behavior::hold_still_removes_up_to_four_damage_from_a_chosen_character` |
| `honest-john-not-that-honest` | `set_two_behavior::honest_john_not_that_honest_makes_each_opponent_lose_lore_on_a_floodborn_play` |
| `hypnotize` | `set_two_behavior::hypnotize_makes_each_opponent_discard_then_draws_a_card` |
| `im-stuck` | `set_two_behavior::im_stuck_exerted_target_cannot_ready_at_its_controllers_next_ready_step` |
| `improvise` | `set_two_behavior::stats_representatives_shift_their_printed_statistics` |
| `jafar-dreadnought` | `set_two_behavior::jafar_dreadnought_draws_when_banishing_in_a_challenge_during_his_turn` |
| `jafar-royal-vizier` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `james-role-model` | `set_two_behavior::james_role_model_enters_the_inkwell_exerted_when_banished` |
| `jasmine-heir-of-agrabah` | `set_two_behavior::healing_representatives_remove_printed_damage` |
| `jiminy-cricket-pinocchios-conscience` | `set_two_behavior::jiminy_cricket_pinocchios_conscience_draws_only_with_pinocchio_in_play` |
| `judy-hopps-optimistic-officer` | `set_two_behavior::judy_hopps_optimistic_officer_banishes_a_chosen_item_and_its_owner_draws` |
| `king-louie-jungle-vip` | `set_two_behavior::king_louie_jungle_vip_removes_up_to_two_damage_when_another_character_is_banished` |
| `kronk-junior-chipmunk` | `set_two_behavior::kronk_junior_chipmunk_deals_two_damage_after_banishing_in_a_challenge` |
| `kuzco-wanted-llama` | `set_two_behavior::kuzco_wanted_llama_draws_when_banished` |
| `lady-tremaine-imperious-queen` | `set_two_behavior::lady_tremaine_imperious_queen_makes_each_opponent_banish_one_of_their_characters` |
| `lady-tremaine-overbearing-matriarch` | `set_two_behavior::lady_tremaine_overbearing_matriarch_only_richer_opponents_lose_lore` |
| `last-cannon` | `set_two_behavior::last_cannon_activates_to_grant_challenger_for_the_turn` |
| `last-stand` | `set_two_behavior::last_stand_banishes_only_a_character_challenged_this_turn` |
| `launch` | `set_two_behavior::launch_banishes_a_chosen_item_of_yours_to_deal_five_damage` |
| `lawrence-jealous-manservant` | `set_two_behavior::lawrence_jealous_manservant_gets_plus_four_strength_only_while_undamaged` |
| `legend-of-the-sword-in-the-stone` | `set_two_behavior::legend_of_the_sword_in_the_stone_grants_challenger_for_the_turn` |
| `let-the-storm-rage-on` | `set_two_behavior::let_the_storm_rage_on_deals_two_damage_and_draws` |
| `li-shang-archery-instructor` | `set_two_behavior::li_shang_archery_instructor_grants_evasive_to_your_characters_on_quest` |
| `little-john-loyal-friend` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `lucifer-cunning-cat` | `set_two_behavior::lucifer_cunning_cat_lets_each_opponent_discard_two_cards_or_one_action` |
| `lumiere-hotheaded-candelabra` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `madam-mim-fox` | `set_two_behavior::madam_mim_fox_banishes_herself_or_returns_another_of_yours_to_hand` |
| `madam-mim-purple-dragon` | `set_two_behavior::madam_mim_purple_dragon_banishes_herself_or_returns_two_others_to_hand` |
| `madam-mim-rival-of-merlin` | `set_two_behavior::madam_mim_rival_of_merlin_plays_a_free_rush_character_and_banishes_it_at_end_of_turn` |
| `madam-mim-snake` | `set_two_behavior::madam_mim_snake_banishes_herself_or_returns_another_of_yours_to_hand` |
| `magic-broom-industrial-model` | `set_two_behavior::resist_representatives_reduce_damage_and_grant_resist` |
| `maurices-workshop` | `set_two_behavior::maurices_workshop_ignores_its_own_play_and_gates_the_draw_behind_the_pay` |
| `merlin-crab` | `set_two_behavior::merlin_crab_grants_challenger_on_play_and_on_leaving_play` |
| `merlin-goat` | `set_two_behavior::merlin_goat_gains_lore_on_play_and_on_leaving_play` |
| `merlin-rabbit` | `set_two_behavior::merlin_rabbit_may_draw_on_play_and_on_leaving_play` |
| `merlin-shapeshifter` | `set_two_behavior::merlin_shapeshifter_gets_plus_one_lore_when_another_character_returns_to_hand` |
| `merlin-squirrel` | `set_two_behavior::merlin_squirrel_looks_at_the_top_card_on_play_and_on_leaving_play` |
| `mickey-mouse-friendly-face` | `set_two_behavior::mickey_mouse_friendly_face_reduces_the_next_character_play_by_three` |
| `minnie-mouse-stylish-surfer` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `minnie-mouse-wide-eyed-diver` | `set_two_behavior::minnie_mouse_wide_eyed_diver_counts_only_action_plays_for_the_second_action` |
| `minnie-mouse-zipping-around` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `mother-gothel-withered-and-wicked` | `set_two_behavior::mother_gothel_withered_and_wicked_enters_play_with_three_damage` |
| `mouse-armor` | `set_two_behavior::resist_representatives_reduce_damage_and_grant_resist` |
| `mrs-judson-housekeeper` | `set_two_behavior::mrs_judson_housekeeper_inks_the_top_card_when_a_floodborn_character_is_played` |
| `mufasa-betrayed-leader` | `set_two_behavior::mufasa_betrayed_leader_plays_a_revealed_character_free_and_exerted_or_returns_it` |
| `mulan-free-spirit` | `set_two_behavior::support_representatives_boost_another_character_until_the_turn_ends` |
| `mulan-reflecting` | `set_two_behavior::mulan_reflecting_plays_a_revealed_song_free_on_quest_or_returns_it` |
| `mulan-soldier-in-training` | `set_two_behavior::rush_representatives_challenge_the_turn_they_are_played` |
| `namaari-morning-mist` | `set_two_behavior::namaari_morning_mist_challenges_ready_characters_while_she_stays_in_play` |
| `namaari-nemesis` | `set_two_behavior::namaari_nemesis_banishes_herself_as_the_cost_and_a_chosen_character` |
| `nana-darling-family-pet` | `set_two_behavior::nana_darling_family_pet_removes_all_damage_from_a_chosen_character_on_a_floodborn_play` |
| `nick-wilde-wily-fox` | `set_two_behavior::nick_wilde_wily_fox_returns_a_pawpsicle_from_the_discard_on_play` |
| `noi-orphaned-thief` | `set_two_behavior::noi_orphaned_thief_gains_resist_and_ward_only_with_an_item_in_play` |
| `nothing-to-hide` | `set_two_behavior::nothing_to_hide_reveals_each_opponents_hand_and_draws` |
| `owl-logical-lecturer` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `pacha-village-leader` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `pack-tactics` | `set_two_behavior::pack_tactics_gains_lore_for_each_damaged_opposing_character` |
| `pain-underworld-imp` | `set_two_behavior::pain_underworld_imp_gets_plus_two_lore_only_at_five_strength` |
| `painting-the-roses-red` | `set_two_behavior::painting_the_roses_red_weakens_two_chosen_characters_and_draws` |
| `panic-underworld-imp` | `set_two_behavior::panic_underworld_imp_boosts_the_chosen_character_and_four_when_named_pain` |
| `pawpsicle` | `set_two_behavior::pawpsicle_may_draw_on_play_and_redwood_removes_up_to_two_damage` |
| `perplexing-signposts` | `set_two_behavior::perplexing_signposts_banishes_itself_to_return_a_character_of_yours_to_hand` |
| `pete-bad-guy` | `set_two_behavior::pete_bad_guy_stacks_action_strength_until_his_lore_threshold` |
| `peter-pans-dagger` | `set_two_behavior::peter_pans_dagger_boosts_only_your_evasive_characters` |
| `peter-pans-shadow-not-sewn-on` | `set_two_behavior::peter_pans_shadow_grants_evasive_to_your_other_rush_characters` |
| `pick-a-fight` | `set_two_behavior::pick_a_fight_lets_the_chosen_character_challenge_ready_characters_this_turn` |
| `piglet-very-small-animal` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `pinocchio-on-the-run` | `set_two_behavior::pinocchio_on_the_run_returns_a_low_cost_card_to_its_owners_hand` |
| `pinocchio-star-attraction` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `pinocchio-talkative-puppet` | `set_two_behavior::pinocchio_talkative_puppet_may_exert_a_chosen_opposing_character` |
| `prince-charming-heir-to-the-throne` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `prince-john-greediest-of-all` | `set_two_behavior::prince_john_greediest_of_all_draws_one_card_per_discarded_card` |
| `prince-naveen-penniless-royal` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `queen-of-hearts-capricious-monarch` | `set_two_behavior::queen_of_hearts_capricious_monarch_readies_when_an_opposing_character_is_banished` |
| `queen-of-hearts-impulsive-ruler` | `set_two_behavior::rush_representatives_challenge_the_turn_they_are_played` |
| `queen-of-hearts-quick-tempered` | `set_two_behavior::queen_of_hearts_quick_tempered_deals_one_damage_to_a_damaged_opposing_character` |
| `queen-of-hearts-sensing-weakness` | `set_two_behavior::queen_of_hearts_sensing_weakness_may_draw_when_your_character_challenges` |
| `rabbit-reluctant-host` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `rapunzel-gifted-artist` | `set_two_behavior::rapunzel_gifted_artist_draws_when_removing_damage_from_her_characters` |
| `rapunzel-sunshine` | `set_two_behavior::healing_representatives_remove_printed_damage` |
| `ratigan-criminal-mastermind` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `ratigan-very-large-mouse` | `set_two_behavior::ratigan_very_large_mouse_exerts_a_low_strength_opponent_and_readies_without_questing` |
| `ratigans-marvelous-trap` | `set_two_behavior::ratigans_marvelous_trap_banishes_itself_to_strip_two_lore_from_each_opponent` |
| `ray-easygoing-firefly` | `set_two_behavior::evasive_representatives_cannot_be_challenged_without_evasive` |
| `raya-headstrong` | `set_two_behavior::raya_headstrong_readies_after_a_challenge_banish_and_cannot_quest_this_turn` |
| `raya-leader-of-heart` | `set_two_behavior::raya_leader_of_heart_takes_no_damage_only_when_challenging_a_damaged_character` |
| `raya-warrior-of-kumandra` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `ring-the-bell` | `set_two_behavior::banish_representatives_remove_chosen_cards_from_play` |
| `robin-hood-capable-fighter` | `set_two_behavior::damage_representatives_deal_their_printed_damage` |
| `sardine-can` | `set_two_behavior::sardine_can_grants_ward_to_exerted_characters_only` |
| `scar-vicious-cheater` | `set_two_behavior::scar_vicious_cheater_readies_after_a_challenge_banish_and_cannot_quest_this_turn` |
| `shere-khan-menacing-predator` | `set_two_behavior::shere_khan_menacing_predator_gains_lore_when_your_characters_challenge` |
| `sisu-divine-water-dragon` | `set_two_behavior::sisu_divine_water_dragon_looks_at_two_and_may_take_one_to_hand` |
| `sleepy-nodding-off` | `set_two_behavior::sleepy_nodding_off_enters_play_exerted` |
| `sleepys-flute` | `set_two_behavior::sleepys_flute_gains_lore_only_when_a_song_was_played_this_turn` |
| `sneezy-very-allergic` | `set_two_behavior::sneezy_very_allergic_gives_minus_one_strength_when_a_seven_dwarfs_is_played` |
| `snow-white-lost-in-the-forest` | `set_two_behavior::snow_white_lost_in_the_forest_may_remove_up_to_two_damage_when_played` |
| `snow-white-unexpected-houseguest` | `set_two_behavior::snow_white_unexpected_houseguest_reduces_seven_dwarfs_play_costs_by_one` |
| `snow-white-well-wisher` | `set_two_behavior::snow_white_well_wisher_may_return_a_character_from_discard_on_quest` |
| `strength-of-a-raging-fire` | `set_two_behavior::strength_of_a_raging_fire_deals_damage_equal_to_characters_in_play` |
| `sword-in-the-stone` | `set_two_behavior::sword_in_the_stone_boosts_one_strength_per_point_of_damage_for_the_turn` |
| `teeth-and-ambitions` | `set_two_behavior::teeth_and_ambitions_deals_two_to_yours_then_two_to_another` |
| `the-huntsman-reluctant-enforcer` | `set_two_behavior::the_huntsman_reluctant_enforcer_may_draw_then_discard_on_quest` |
| `the-most-diabolical-scheme` | `set_two_behavior::the_most_diabolical_scheme_banishes_your_villain_to_banish_a_character` |
| `the-nokk-water-spirit` | `set_two_behavior::ward_representatives_turn_away_opposing_targets` |
| `the-prince-never-gives-up` | `set_two_behavior::resist_representatives_reduce_damage_and_grant_resist` |
| `the-queen-commanding-presence` | `set_two_behavior::the_queen_commanding_presence_swings_four_strength_on_quest` |
| `the-queen-disguised-peddler` | `set_two_behavior::the_queen_disguised_peddler_gains_lore_equal_to_the_discarded_characters_lore` |
| `the-queen-regal-monarch` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `the-sorcerers-spellbook` | `set_two_behavior::the_sorcerers_spellbook_gains_one_lore_for_exert_and_one_ink` |
| `tiana-celebrating-princess` | `set_two_behavior::tiana_celebrating_princess_blocks_opponent_actions_only_while_exerted_with_an_empty_hand` |
| `tiana-diligent-waitress` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `tiana-true-princess` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `tigger-one-of-a-kind` | `set_two_behavior::tigger_one_of_a_kind_gets_plus_two_strength_when_you_play_an_action` |
| `tuk-tuk-wrecking-ball` | `set_two_behavior::reckless_representatives_cannot_quest_and_must_challenge` |
| `virana-fang-chief` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `weight-set` | `set_two_behavior::weight_set_draws_behind_the_optional_pay_when_a_four_strength_character_is_played` |
| `what-did-you-call-me` | `set_two_behavior::what_did_you_call_me_gives_plus_three_strength_to_a_damaged_character` |
| `winnie-the-pooh-having-a-think` | `set_two_behavior::winnie_the_pooh_having_a_think_may_ink_a_card_from_hand_on_quest` |
| `winnie-the-pooh-hunny-wizard` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `worlds-greatest-criminal-mind` | `set_two_behavior::worlds_greatest_criminal_mind_banishes_only_characters_with_five_strength_or_more` |
| `you-can-fly` | `set_two_behavior::you_can_fly_grants_evasive_until_the_start_of_your_next_turn` |
| `yzma-scary-beyond-all-reason` | `set_two_behavior::yzma_scary_beyond_all_reason_shuffles_a_discard_character_and_its_owner_draws_two` |
| `yzma-without-beauty-sleep` | `set_two_behavior::vanilla_representatives_play_quest_and_exert_across_the_turn_boundary` |
| `zero-to-hero` | `set_two_behavior::zero_to_hero_reduces_the_next_characters_cost_by_characters_in_play` |

## Encoded, awaiting a behavior test

_None — every encoded card is verified._

## Still needed

_None — every card in the set is encoded._
