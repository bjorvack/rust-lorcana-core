# Set 1 — The First Chapter: encoding status

Last updated: 2026-12-17.

> Living document, regenerated after each encoding batch with
> `python3 scripts/gen-set-status.py`. Source of truth is the
> machine-checked matrix `cards/sets/set-1-coverage.ron`;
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
| `a-whole-new-world` | `set_one_behavior::a_whole_new_world_swaps_every_hand` |
| `abu-mischievous-monkey` | `set_one_behavior::applied_strength_modifiers_expire_without_touching_printed_values` |
| `aladdin-cornered-swordsman` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `aladdin-heroic-outlaw` | `behavior_control_flow::aladdin_heroic_outlaw_swings_lore_on_challenge_banishes_only` |
| `aladdin-prince-ali` | `turn_actions::ward_blocks_an_opponents_target_choice` |
| `aladdin-street-rat` | `set_one_behavior::lore_gain_and_loss_moves_both_directions` |
| `anna-heir-to-arendelle` | `set_one_behavior::anna_prevents_the_chosen_characters_next_ready` |
| `archimedes-highly-educated-owl` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `ariel-on-human-legs` | `set_one_behavior::ariel_on_human_legs_cannot_sing_but_can_quest` |
| `ariel-spectacular-singer` | `set_one_behavior::ariel_on_human_legs_cannot_sing_but_can_quest` |
| `ariel-whoseit-collector` | `behavior_single_effects::ready_triggers_fire_on_their_filtered_plays` |
| `aurora-briar-rose` | `behavior_single_effects::activated_heals_remove_up_to_the_stated_damage` |
| `aurora-dreaming-guardian` | `set_one_behavior::aurora_dreaming_guardian_grants_ward_to_other_characters_only` |
| `aurora-regal-princess` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `be-our-guest` | `behavior_deck_manipulation::be_our_guest_reveals_a_chosen_character_and_orders_the_rest_under_the_deck` |
| `be-prepared` | `set_one_behavior::be_prepared_banishes_every_character_in_play` |
| `beast-hardheaded` | `behavior_single_effects::optional_play_triggers_banish_their_legal_targets` |
| `beast-wolfsbane` | `behavior_single_effects::mass_ready_and_exert_effects_obey_cost_and_damage_filters` |
| `beasts-mirror` | `behavior_clauses::beasts_mirror_draws_only_from_an_empty_hand` |
| `befuddle` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `belle-inventive-engineer` | `set_one_abilities::belle_tinker_reduces_the_next_item_this_turn` |
| `belle-strange-but-special` | `set_one_behavior::belle_strange_but_special_permits_one_extra_ink_action` |
| `break` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `captain-colonels-lieutenant` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `captain-hook-captain-of-the-jolly-roger` | `behavior_clauses::discard_returns_obey_their_filters_and_empty_candidates` |
| `captain-hook-forceful-duelist` | `set_one_representatives::challenger_representatives_gain_strength_only_while_challenging` |
| `captain-hook-ruthless-pirate` | `set_one_behavior::captain_hook_ruthless_pirate_makes_evasive_opponents_reckless_while_exerted` |
| `captain-hook-thinking-a-happy-thought` | `set_one_behavior::captain_hook_blocks_cheap_challengers_only_against_himself` |
| `cerberus-three-headed-dog` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `cheshire-cat-not-all-there` | `set_one_behavior::cheshire_cat_takes_its_challenger_down_with_it` |
| `chief-tui-respected-leader` | `set_one_representatives::support_representatives_boost_another_character_until_the_turn_ends` |
| `cinderella-gentle-and-kind` | `behavior_single_effects::activated_heals_remove_up_to_the_stated_damage` |
| `coconut-basket` | `behavior_single_effects::play_triggers_heal_when_accepted_and_stay_hands_off_when_declined` |
| `control-your-temper` | `set_one_behavior::applied_strength_modifiers_expire_without_touching_printed_values` |
| `cruella-de-vil-miserable-as-usual` | `behavior_clauses::chosen_returns_move_cards_to_their_owners_hand` |
| `cut-to-the-chase` | `behavior_single_effects::this_turn_keyword_grants_enable_the_granted_rule` |
| `develop-your-brain` | `behavior_deck_manipulation::develop_your_brain_puts_one_in_hand_and_the_other_on_the_bottom` |
| `dinglehopper` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `do-it-again` | `behavior_clauses::discard_returns_obey_their_filters_and_empty_candidates` |
| `donald-duck-boisterous-fowl` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `donald-duck-musketeer` | `set_one_behavior::musketeer_tabard_draws_when_a_bodyguard_is_banished` |
| `donald-duck-strutting-his-stuff` | `set_one_representatives::ward_keeps_donald_safe_from_opposing_targets_and_still_quests` |
| `dr-facilier-agent-provocateur` | `set_one_abilities::dr_facilier_returns_a_banished_ally_to_hand` |
| `dr-facilier-charlatan` | `set_one_representatives::challenger_representatives_gain_strength_only_while_challenging` |
| `dr-facilier-remarkable-gentleman` | `behavior_deck_manipulation::dr_facilier_dreams_made_real_splits_a_looked_pair_when_a_song_is_played` |
| `dr-faciliers-cards` | `behavior_clauses::dr_faciliers_cards_reduces_only_the_next_action_play` |
| `dragon-fire` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `duke-of-weselton-opportunistic-official` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `elsa-ice-surfer` | `behavior_single_effects::ready_triggers_fire_on_their_filtered_plays` |
| `elsa-queen-regent` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `elsa-snow-queen` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `elsa-spirit-of-winter` | `behavior_single_effects::mass_ready_and_exert_effects_obey_cost_and_damage_filters` |
| `eye-of-the-fates` | `behavior_single_effects::lore_modifiers_and_challenge_lore_triggers_pay_their_controller` |
| `fan-the-flames` | `behavior_single_effects::ready_effects_silence_the_target_until_the_turn_ends` |
| `fire-the-cannons` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `fishbone-quill` | `behavior_clauses::fishbone_quill_signs_hand_cards_into_the_inkwell` |
| `flotsam-ursulas-spy` | `set_one_behavior::flotsam_and_jetsam_grant_each_other_across_names` |
| `flounder-voice-of-reason` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `flynn-rider-charming-rogue` | `behavior_single_effects::draw_and_discard_effects_answer_their_choosers` |
| `freeze` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `friends-on-the-other-side` | `set_one_behavior::friends_on_the_other_side_draws_two_cards` |
| `frying-pan` | `set_one_abilities::frying_pan_clang_blocks_the_targets_next_challenge_only` |
| `gantu-galactic-federation-captain` | `behavior_single_effects::gantu_blocks_cheap_challengers_and_musketeers_boost_each_other` |
| `gaston-arrogant-hunter` | `set_one_abilities::lefou_loyal_discount_requires_gaston_in_play` |
| `genie-on-the-job` | `behavior_clauses::optional_on_play_returns_follow_their_answers_and_respect_ward` |
| `genie-powers-unleashed` | `set_one_behavior::genie_plays_a_cheap_action_for_free` |
| `genie-the-ever-impressive` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `goofy-daredevil` | `set_one_representatives::evasive_representatives_turn_away_non_evasive_challengers` |
| `goofy-musketeer` | `behavior_single_effects::each_wording_heals_every_target_up_to_the_full_amount` |
| `goons-maleficents-underlings` | `set_one_behavior::applied_strength_modifiers_expire_without_touching_printed_values` |
| `grab-your-sword` | `behavior_single_effects::damage_effects_deal_exact_amounts_and_banish_at_willpower` |
| `gramma-tala-storyteller` | `set_one_behavior::gramma_tala_returns_to_her_inkwell_exerted_when_banished` |
| `hades-infernal-schemer` | `behavior_clauses::hades_schemer_buries_opposing_characters_in_their_inkwell` |
| `hades-king-of-olympus` | `set_one_behavior::hades_king_of_olympus_counts_other_villains_once_each` |
| `hades-lord-of-the-underworld` | `behavior_clauses::discard_returns_obey_their_filters_and_empty_candidates` |
| `hakuna-matata` | `behavior_single_effects::each_wording_heals_every_target_up_to_the_full_amount` |
| `hans-scheming-prince` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `hans-thirteenth-in-line` | `behavior_single_effects::damage_effects_deal_exact_amounts_and_banish_at_willpower` |
| `hes-got-a-sword` | `behavior_single_effects::strength_modifiers_apply_for_the_turn_then_expire` |
| `healing-glow` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `heihei-boat-snack` | `set_one_representatives::support_representatives_boost_another_character_until_the_turn_ends` |
| `hercules-true-hero` | `set_one_representatives::bodyguard_representatives_enter_exerted_and_absorb_the_first_challenge` |
| `horace-no-good-scoundrel` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `iago-loud-mouthed-parrot` | `set_one_behavior::iago_grants_reckless_for_the_targets_next_turn` |
| `if-its-not-baroque` | `behavior_clauses::discard_returns_obey_their_filters_and_empty_candidates` |
| `jafar-keeper-of-secrets` | `set_one_behavior::jafar_keeper_of_secrets_strength_tracks_hand_size_continuously` |
| `jafar-wicked-sorcerer` | `set_one_representatives::challenger_representatives_gain_strength_only_while_challenging` |
| `jasmine-disguised` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `jasmine-queen-of-agrabah` | `set_one_behavior::jasmine_caretaker_triggers_once_for_play_and_once_for_quest` |
| `jasper-common-crook` | `set_one_abilities::jasper_puppynapping_blocks_the_targets_next_quest_only` |
| `jetsam-ursulas-spy` | `turn_actions::evasive_blocks_non_evasive_challengers_and_a_grant_lifts_the_block` |
| `john-silver-alien-pirate` | `behavior_single_effects::next_turn_reckless_grants_paralyze_their_targets_in_time` |
| `jumba-jookiba-renegade-scientist` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `just-in-time` | `behavior_control_flow::just_in_time_plays_a_chosen_hand_character_for_free_and_its_play_trigger_fires` |
| `kristoff-official-ice-master` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `kronk-right-hand-man` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `kuzco-temperamental-emperor` | `behavior_single_effects::challenge_retaliation_and_item_banishes_follow_their_windows` |
| `lady-tremaine-wicked-stepmother` | `behavior_clauses::optional_on_play_returns_follow_their_answers_and_respect_ward` |
| `lantern` | `set_one_behavior::a_catalog_scenario_replays_identically` |
| `lefou-bumbler` | `set_one_abilities::lefou_loyal_discount_requires_gaston_in_play` |
| `lefou-instigator` | `behavior_single_effects::ready_effects_silence_the_target_until_the_turn_ends` |
| `let-it-go` | `set_one_abilities::let_it_go_inks_the_chosen_character_facedown_and_exerted` |
| `lilo-galactic-hero` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `lilo-making-a-wish` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `mad-hatter-gracious-host` | `behavior_single_effects::draw_and_discard_effects_answer_their_choosers` |
| `magic-broom-bucket-brigade` | `set_one_behavior::magic_broom_shuffles_a_discard_card_into_its_owners_deck` |
| `magic-golden-flower` | `behavior_single_effects::activated_heals_remove_up_to_the_stated_damage` |
| `magic-mirror` | `behavior_single_effects::draw_and_discard_effects_answer_their_choosers` |
| `maleficent-biding-her-time` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `maleficent-monstrous-dragon` | `behavior_single_effects::optional_play_triggers_banish_their_legal_targets` |
| `maleficent-sinister-visitor` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `maleficent-sorceress` | `behavior_single_effects::draw_and_discard_effects_answer_their_choosers` |
| `maleficent-uninvited` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `marshmallow-persistent-guardian` | `set_one_abilities::marshmallow_durable_returns_to_hand_when_banished_in_a_challenge` |
| `maui-demigod` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `maui-hero-to-all` | `set_one_representatives::maui_hero_to_all_arrives_with_rush_and_reckless` |
| `maurice-world-famous-inventor` | `set_one_abilities::maurice_give_it_a_try_reduces_two_for_the_next_item_this_turn` |
| `maximus-palace-horse` | `set_one_representatives::support_representatives_boost_another_character_until_the_turn_ends` |
| `maximus-relentless-pursuer` | `behavior_single_effects::strength_modifiers_apply_for_the_turn_then_expire` |
| `megara-pulling-the-strings` | `set_one_behavior::a_play_trigger_applies_a_chosen_strength_modifier` |
| `merlin-self-appointed-mentor` | `set_one_representatives::support_representatives_boost_another_character_until_the_turn_ends` |
| `mickey-mouse-artful-rogue` | `set_one_abilities::mickey_artful_rogue_misdirection_blocks_the_targets_next_quest_only` |
| `mickey-mouse-brave-little-tailor` | `set_one_representatives::evasive_representatives_turn_away_non_evasive_challengers` |
| `mickey-mouse-detective` | `set_one_abilities::mickey_detective_inks_the_deck_top_facedown_without_revealing` |
| `mickey-mouse-musketeer` | `behavior_single_effects::gantu_blocks_cheap_challengers_and_musketeers_boost_each_other` |
| `mickey-mouse-steamboat-pilot` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `mickey-mouse-true-friend` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `mickey-mouse-wayward-sorcerer` | `set_one_abilities::mickey_wayward_sorcerer_discounts_brooms_only_while_in_play` |
| `minnie-mouse-always-classy` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `minnie-mouse-beloved-princess` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `moana-chosen-by-the-ocean` | `behavior_single_effects::optional_play_triggers_banish_their_legal_targets` |
| `moana-of-motunui` | `set_one_behavior::moana_readies_other_princesses_but_blocks_their_questing` |
| `mother-gothel-selfish-manipulator` | `set_one_behavior::mother_gothel_prevents_opposing_quests_only_while_exerted` |
| `mother-knows-best` | `behavior_clauses::chosen_returns_move_cards_to_their_owners_hand` |
| `mr-smee-loyal-first-mate` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `mufasa-king-of-the-pride-lands` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `mulan-imperial-soldier` | `behavior_single_effects::lore_modifiers_and_challenge_lore_triggers_pay_their_controller` |
| `musketeer-tabard` | `set_one_behavior::musketeer_tabard_draws_when_a_bodyguard_is_banished` |
| `olaf-friendly-snowman` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `one-jump-ahead` | `set_one_abilities::one_jump_ahead_inks_the_deck_top_facedown_without_revealing` |
| `part-of-your-world` | `behavior_clauses::discard_returns_obey_their_filters_and_empty_candidates` |
| `pascal-rapunzels-companion` | `set_one_behavior::aurora_dreaming_guardian_grants_ward_to_other_characters_only` |
| `peter-pan-fearless-fighter` | `set_one_representatives::rush_representatives_may_challenge_the_turn_they_are_played` |
| `peter-pan-never-landing` | `set_one_representatives::evasive_representatives_turn_away_non_evasive_challengers` |
| `philoctetes-trainer-of-heroes` | `set_one_representatives::support_representatives_boost_another_character_until_the_turn_ends` |
| `plasma-blaster` | `behavior_single_effects::damage_effects_deal_exact_amounts_and_banish_at_willpower` |
| `poisoned-apple` | `set_one_behavior::poisoned_apple_exerts_or_banishes_by_princess` |
| `pongo-ol-rascal` | `set_one_representatives::evasive_representatives_turn_away_non_evasive_challengers` |
| `prince-eric-dashing-and-brave` | `set_one_representatives::challenger_representatives_gain_strength_only_while_challenging` |
| `prince-phillip-dragonslayer` | `behavior_single_effects::challenge_retaliation_and_item_banishes_follow_their_windows` |
| `pumbaa-friendly-warthog` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `rafiki-mysterious-sage` | `set_one_representatives::rush_representatives_may_challenge_the_turn_they_are_played` |
| `ransack` | `behavior_clauses::draw_then_discard_sequences_keep_their_order` |
| `rapunzel-gifted-with-healing` | `set_one_behavior::rapunzel_gifted_with_healing_draws_for_removed_damage` |
| `rapunzel-letting-down-her-hair` | `set_one_behavior::lore_gain_and_loss_moves_both_directions` |
| `reflection` | `behavior_deck_manipulation::reflection_returns_the_looked_cards_to_the_top_in_the_chosen_order` |
| `robin-hood-unrivaled-archer` | `set_one_behavior::robin_hood_gains_evasive_only_during_the_controllers_turn` |
| `scar-fiery-usurper` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `scar-mastermind` | `behavior_single_effects::strength_modifiers_apply_for_the_turn_then_expire` |
| `scar-shameless-firebrand` | `behavior_single_effects::mass_ready_and_exert_effects_obey_cost_and_damage_filters` |
| `scepter-of-arendelle` | `behavior_single_effects::support_grants_move_strength_on_quest_until_the_turn_ends` |
| `sebastian-court-composer` | `set_one_representatives::sebastian_court_composer_sings_a_song_for_his_singer_cost` |
| `sergeant-tibbs-courageous-cat` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `shield-of-virtue` | `behavior_single_effects::ready_effects_silence_the_target_until_the_turn_ends` |
| `simba-future-king` | `behavior_clauses::draw_then_discard_sequences_keep_their_order` |
| `simba-protective-cub` | `set_one_representatives::bodyguard_representatives_enter_exerted_and_absorb_the_first_challenge` |
| `simba-returned-king` | `behavior_single_effects::static_keyword_sources_follow_their_conditions` |
| `simba-rightful-heir` | `behavior_single_effects::lore_modifiers_and_challenge_lore_triggers_pay_their_controller` |
| `smash` | `set_one_behavior::basic_damage_heal_banish_and_ready_families_trace_their_events` |
| `stampede` | `behavior_single_effects::damage_effects_deal_exact_amounts_and_banish_at_willpower` |
| `starkey-hooks-henchman` | `set_one_behavior::starkey_hooks_henchman_gains_lore_only_while_a_captain_is_in_play` |
| `steal-from-the-rich` | `set_one_behavior::steal_from_the_rich_floats_for_every_quest_this_turn` |
| `stitch-abomination` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `stitch-carefree-surfer` | `set_one_behavior::stitch_carefree_surfer_needs_two_other_characters_to_draw` |
| `stitch-new-dog` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `stitch-rock-star` | `behavior_clauses::stitch_rock_star_exerts_the_played_character_to_draw` |
| `stolen-scimitar` | `behavior_single_effects::strength_modifiers_apply_for_the_turn_then_expire` |
| `sudden-chill` | `set_one_behavior::vanilla_representatives_play_and_resolve_across_the_turn_boundary` |
| `sven-official-ice-deliverer` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `sword-of-truth` | `behavior_single_effects::challenge_retaliation_and_item_banishes_follow_their_windows` |
| `tamatoa-drab-little-crab` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `tamatoa-so-shiny` | `set_one_behavior::tamatoa_so_shiny_counts_items_and_returns_them` |
| `tangle` | `behavior_control_flow::tangle_makes_each_opponent_lose_one_lore_while_the_controller_keeps_theirs` |
| `te-ka-heartless` | `behavior_single_effects::lore_modifiers_and_challenge_lore_triggers_pay_their_controller` |
| `te-ka-the-burning-one` | `set_one_representatives::reckless_te_ka_cannot_quest_but_must_swing` |
| `the-beast-is-mine` | `behavior_single_effects::next_turn_reckless_grants_paralyze_their_targets_in_time` |
| `the-queen-wicked-and-vain` | `behavior_single_effects::draw_and_discard_effects_answer_their_choosers` |
| `the-wardrobe-belles-confidant` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `tigger-wonderful-thing` | `set_one_representatives::evasive_representatives_turn_away_non_evasive_challengers` |
| `timon-grub-rustler` | `behavior_single_effects::play_triggers_heal_when_accepted_and_stay_hands_off_when_declined` |
| `tinker-bell-giant-fairy` | `behavior_control_flow::tinker_bell_giant_fairy_play_deals_one_damage_to_each_opposing_character_only` |
| `tinker-bell-most-helpful` | `behavior_single_effects::this_turn_keyword_grants_enable_the_granted_rule` |
| `tinker-bell-peter-pans-ally` | `behavior_single_effects::static_keyword_sources_follow_their_conditions` |
| `tinker-bell-tiny-tactician` | `behavior_clauses::draw_then_discard_sequences_keep_their_order` |
| `triton-the-sea-king` | `set_one_representatives::vanilla_representatives_play_quest_and_exert` |
| `ursula-power-hungry` | `set_one_behavior::ursula_power_hungry_lore_loss_drives_optional_draw` |
| `ursulas-cauldron` | `behavior_deck_manipulation::ursulas_cauldron_peers_one_card_to_the_top_and_one_to_the_bottom` |
| `ursulas-shell-necklace` | `behavior_clauses::ursulas_shell_necklace_pays_ink_before_drawing` |
| `vicious-betrayal` | `set_one_behavior::applied_strength_modifiers_expire_without_touching_printed_values` |
| `white-rabbits-pocket-watch` | `behavior_single_effects::this_turn_keyword_grants_enable_the_granted_rule` |
| `work-together` | `behavior_single_effects::support_grants_move_strength_on_quest_until_the_turn_ends` |
| `you-have-forgotten-me` | `behavior_control_flow::you_have_forgotten_me_lets_each_iterated_opponent_pick_their_own_discards` |
| `yzma-alchemist` | `behavior_control_flow::yzma_alchemist_quest_look_moves_the_looked_card_to_only_the_chosen_end` |
| `zeus-god-of-lightning` | `set_one_representatives::challenger_representatives_gain_strength_only_while_challenging` |

## Encoded, awaiting a behavior test

_None — every encoded card is verified._

## Still needed

_None — every card in the set is encoded._
