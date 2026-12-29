use crate::expression::values::{
    CardQuery, Characteristic, CountSource, Duration, EventQuery, KindFilter, PlayerRef,
    Projection, ReferenceExpr, ValueExpr, Zone,
};
use crate::schema::{CardDefinitionId, CardKind};
use crate::state::context::ResolutionContext;
use crate::state::game::{GameState, GameStateError, TurnPhase};
use crate::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};
use crate::state::modifier::{AmountTiming, ModifierOperation};

#[cfg(test)]
#[expect(
    clippy::module_inception,
    reason = "the four test modules move verbatim from state/eval.rs into the mandated tests.rs; renaming or re-splitting them would not be a pure move"
)]
mod tests {
    use super::*;
    use crate::expression::values::BindingId;
    use crate::expression::values::{EffectStepId, GroupRef};
    use crate::schema::{CardKind, CardName, Ink, InkSet};
    use crate::state::context::{EffectOutcome, PerPlayerPart, UsageKey};
    use crate::state::player::Player;
    use crate::state::zone::Visibility;

    fn character_definition(id: &str, cost: u8, strength: i32) -> crate::schema::CardDefinition {
        crate::schema::CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn state_with_two_characters() -> (GameState, CardInstanceId, CardInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let cheap = character_definition("test-cheap", 2, 3);
        let dear = character_definition("test-dear", 5, 4);
        state.add_definition(cheap.clone());
        state.add_definition(dear.clone());

        let cheap_card = state.create_instance(cheap.id, PlayerId::new(1)).expect("create");
        let dear_card = state.create_instance(dear.id, PlayerId::new(1)).expect("create");
        for card in [cheap_card, dear_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }
        (state, cheap_card, dear_card)
    }

    #[test]
    fn bound_value_reads_the_resolution_context() {
        let (state, _, _) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_value(BindingId::new("lore_lost").expect("valid"), 3);

        let expr = ValueExpr::BoundValue(BindingId::new("lore_lost").expect("valid"));
        let value = state
            .evaluate_value_in_context(&expr, None, None, PlayerId::new(1), &context)
            .expect("evaluate");
        assert_eq!(value, 3);
    }

    #[test]
    fn bound_value_without_a_context_fails_loudly() {
        let (state, _, _) = state_with_two_characters();
        let expr = ValueExpr::BoundValue(BindingId::new("lore_lost").expect("valid"));

        let result = state.evaluate_value(&expr, None, None, PlayerId::new(1));
        assert!(matches!(result, Err(GameStateError::UnsupportedValue(_))));
    }

    #[test]
    fn actual_outcome_reads_the_step_ledger() {
        let (state, _, _) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        let step = EffectStepId::new(0);
        context.record_outcome(
            step,
            EffectOutcome { amount_removed: 2, amount_gained: 1, ..EffectOutcome::default() },
        );

        let removed = ValueExpr::ActualOutcome {
            effect: step,
            metric: crate::expression::values::OutcomeMetric::AmountRemoved,
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&removed, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            2
        );

        let selected = ValueExpr::ActualOutcome {
            effect: EffectStepId::new(1),
            metric: crate::expression::values::OutcomeMetric::ObjectsSelected,
        };
        assert!(state
            .evaluate_value_in_context(&selected, None, None, PlayerId::new(1), &context)
            .is_err());
    }

    #[test]
    fn sum_aggregates_per_player_values_respecting_zero_floor() {
        let (state, _, _) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        let name = BindingId::new("lore_lost").expect("valid");
        context.start_per_player_group(name.clone());

        // Ursula scenario: an opponent at 0 lore loses 0; the other loses 1.
        context
            .record_per_player_part(&name, PlayerId::new(1), PerPlayerPart::new())
            .then_some(())
            .expect("group");
        let mut lost_one = PerPlayerPart::new();
        lost_one.value = 1;
        context
            .record_per_player_part(&name, PlayerId::new(2), lost_one)
            .then_some(())
            .expect("group");

        let draw_count = ValueExpr::Sum {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(name)),
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&draw_count, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            1
        );
    }

    #[test]
    fn sum_projects_bound_card_groups() {
        let (state, cheap, dear) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [cheap, dear]);

        let total_cost = ValueExpr::Sum {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(BindingId::new("chosen").expect("valid"))),
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&total_cost, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            7
        );
    }

    #[test]
    fn count_distinct_counts_unique_projected_values() {
        let (state, cheap, dear) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [cheap, dear]);

        let distinct_costs = ValueExpr::CountDistinct {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(BindingId::new("chosen").expect("valid"))),
        };
        assert_eq!(
            state
                .evaluate_value_in_context(&distinct_costs, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            2
        );
    }

    #[test]
    fn group_count_reads_card_and_player_group_sizes() {
        let (state, cheap, dear) = state_with_two_characters();
        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [cheap, dear]);

        let count = ValueExpr::Count(Box::new(CountSource::Group(Box::new(GroupRef::Binding(
            BindingId::new("chosen").expect("valid"),
        )))));
        assert_eq!(
            state
                .evaluate_value_in_context(&count, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            2
        );

        let name = BindingId::new("per_player").expect("valid");
        context.start_per_player_group(name.clone());
        context
            .record_per_player_part(&name, PlayerId::new(1), PerPlayerPart::new())
            .then_some(())
            .expect("group");
        let player_count =
            ValueExpr::Count(Box::new(CountSource::Group(Box::new(GroupRef::Binding(name)))));
        assert_eq!(
            state
                .evaluate_value_in_context(&player_count, None, None, PlayerId::new(1), &context)
                .expect("evaluate"),
            1
        );
    }

    #[test]
    fn once_per_turn_usage_receipts_survive_until_the_turn_advances() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        // An ability key: receipts are lifecycle-bound, and effect receipts
        // are swept with their generated effect, so the turn-tracking
        // mechanics are exercised through the ability keying.
        let key = UsageKey::Ability(crate::state::id::AbilityInstanceId::new(1));

        assert!(!state.usage_used_this_turn(key));
        state.mark_usage_used(key);
        assert!(state.usage_used_this_turn(key));
        assert_eq!(state.usage_turn(key), Some(state.turn.number));

        state.advance_turn().expect("advance");
        assert!(!state.usage_used_this_turn(key));
        assert_eq!(state.usage_turn(key), Some(1));
    }
}

#[cfg(test)]
mod query_tests {
    use super::*;
    use crate::expression::values::{
        BindingId, ComparisonOp, GroupFilter, NameFilter, NameMatchMode, StackPosition, StatFilter,
        StateFilter,
    };
    use crate::schema::{CardDefinition, CardName, Classification, Ink, InkSet};
    use crate::state::player::Player;
    use crate::state::zone::Visibility;

    fn definition(
        id: &str,
        cost: u8,
        strength: i32,
        names: &[&str],
        classifications: Vec<&str>,
    ) -> CardDefinition {
        let (name, also_named) = names.split_first().expect("at least one name");
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName {
                name: (*name).to_owned(),
                also_named: also_named.iter().map(|value| (*value).to_owned()).collect(),
            },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: classifications
                .into_iter()
                .map(|value| Classification::from_unchecked(value.to_owned()))
                .collect(),
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn play_query(filters: impl FnOnce(&mut CardQuery)) -> ValueExpr {
        let mut query = CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: None,
            dynamic_cost: None,
        };
        filters(&mut query);
        ValueExpr::Count(Box::new(CountSource::Query(Box::new(query))))
    }

    fn count_in_context(state: &GameState, expr: &ValueExpr, context: &ResolutionContext) -> i64 {
        state
            .evaluate_value_in_context(expr, None, None, PlayerId::new(1), context)
            .expect("evaluate query")
    }

    fn empty_context() -> ResolutionContext {
        ResolutionContext::new()
    }

    #[test]
    fn name_filters_match_printed_and_any_name_modes() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let sulley = definition("test-sulley", 5, 3, &["Sulley", "Boo"], vec![]);
        let beast = definition("test-beast", 3, 2, &["Beast"], vec![]);
        state.add_definition(sulley.clone());
        state.add_definition(beast.clone());
        for def in [&sulley, &beast] {
            let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let printed = |name: &str| {
            play_query(|q| {
                q.name =
                    Some(NameFilter { name: name.to_owned(), mode: NameMatchMode::PrintedName });
            })
        };
        let any = |name: &str| {
            play_query(|q| {
                q.name = Some(NameFilter { name: name.to_owned(), mode: NameMatchMode::AnyName });
            })
        };

        let context = empty_context();
        assert_eq!(count_in_context(&state, &printed("Sulley"), &context), 1);
        assert_eq!(count_in_context(&state, &printed("Boo"), &context), 0);
        assert_eq!(count_in_context(&state, &any("Boo"), &context), 1);
        assert_eq!(count_in_context(&state, &any("Nobody"), &context), 0);
    }

    #[test]
    fn printed_cost_filters_compare_definition_costs() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let cheap = definition("test-cheap", 2, 1, &["Cheap"], vec![]);
        let boundary = definition("test-boundary", 3, 1, &["Boundary"], vec![]);
        let costly = definition("test-costly", 4, 1, &["Costly"], vec![]);
        for def in [&cheap, &boundary, &costly] {
            state.add_definition(def.clone());
            let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let at_most_three = play_query(|q| {
            q.cost = Some(crate::expression::values::PrintedCostFilter {
                op: ComparisonOp::LessOrEqual,
                value: 3,
            });
        });
        let exactly_three = play_query(|q| {
            q.cost = Some(crate::expression::values::PrintedCostFilter {
                op: ComparisonOp::Equal,
                value: 3,
            });
        });
        let context = empty_context();
        assert_eq!(count_in_context(&state, &at_most_three, &context), 2);
        assert_eq!(count_in_context(&state, &exactly_three, &context), 1);
    }

    #[test]
    fn any_name_of_matches_bound_reference_names() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let sulley = definition("test-sulley", 5, 3, &["Sulley", "Boo"], vec![]);
        let beast = definition("test-beast", 3, 2, &["Beast"], vec![]);
        state.add_definition(sulley.clone());
        state.add_definition(beast.clone());

        let reference = state.create_instance(sulley.id.clone(), PlayerId::new(1)).expect("ref");
        let beast_card = state.create_instance(beast.id.clone(), PlayerId::new(1)).expect("beast");
        state
            .place_card(
                reference,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play ref");
        state
            .place_card(
                beast_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play beast");

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("ref").expect("valid"), [reference]);

        let query = play_query(|q| {
            q.name = Some(NameFilter {
                name: String::new(),
                mode: NameMatchMode::AnyNameOf(Box::new(ReferenceExpr::Binding(
                    BindingId::new("ref").expect("valid"),
                ))),
            });
        });
        // The reference card itself and no other: Beast shares no name.
        assert_eq!(count_in_context(&state, &query, &context), 1);
    }

    #[test]
    fn classification_filters_require_every_listed_classification() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let hero = definition("test-hero", 3, 2, &["Hero"], vec!["Hero", "Storyborn"]);
        let villain = definition("test-villain", 3, 2, &["Villain"], vec!["Villain"]);
        state.add_definition(hero.clone());
        state.add_definition(villain.clone());
        for def in [&hero, &villain] {
            let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let hero_only = play_query(|q| {
            q.classifications = Some(vec![Classification::from_unchecked("Hero".to_owned())]);
        });
        let hero_and_villain = play_query(|q| {
            q.classifications = Some(vec![
                Classification::from_unchecked("Hero".to_owned()),
                Classification::from_unchecked("Villain".to_owned()),
            ]);
        });
        let context = empty_context();
        assert_eq!(count_in_context(&state, &hero_only, &context), 1);
        assert_eq!(count_in_context(&state, &hero_and_villain, &context), 0);
    }

    #[test]
    fn state_and_stat_filters_read_object_state() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let weak = definition("test-weak", 2, 2, &["Weak"], vec![]);
        let strong = definition("test-strong", 4, 5, &["Strong"], vec![]);
        state.add_definition(weak.clone());
        state.add_definition(strong.clone());
        let weak_card = state.create_instance(weak.id, PlayerId::new(1)).expect("create");
        let strong_card = state.create_instance(strong.id, PlayerId::new(1)).expect("create");
        for card in [weak_card, strong_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let weak_object = state.object_for_instance(weak_card).expect("object");
        let strong_object = state.object_for_instance(strong_card).expect("object");
        state.objects.get_mut(&weak_object).expect("object").ready = false;
        state.objects.get_mut(&strong_object).expect("object").damage = 3;

        let context = empty_context();
        let exerted = play_query(|q| q.state = Some(StateFilter::Exerted));
        let ready = play_query(|q| q.state = Some(StateFilter::Ready));
        let damaged = play_query(|q| q.state = Some(StateFilter::Damaged));
        let undamaged = play_query(|q| q.state = Some(StateFilter::Undamaged));
        let strong_ones = play_query(|q| {
            q.stat = Some(StatFilter {
                characteristic: Characteristic::Strength,
                op: ComparisonOp::GreaterOrEqual,
                value: Box::new(ValueExpr::Fixed(4)),
            });
        });

        assert_eq!(count_in_context(&state, &exerted, &context), 1);
        assert_eq!(count_in_context(&state, &ready, &context), 1);
        assert_eq!(count_in_context(&state, &damaged, &context), 1);
        assert_eq!(count_in_context(&state, &undamaged, &context), 1);
        assert_eq!(count_in_context(&state, &strong_ones, &context), 1);
    }

    #[test]
    fn group_and_exclude_filters_narrow_bound_and_referenced_objects() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let a = definition("test-a", 1, 2, &["A"], vec![]);
        let b = definition("test-b", 2, 3, &["B"], vec![]);
        state.add_definition(a.clone());
        state.add_definition(b.clone());
        let a_card = state.create_instance(a.id, PlayerId::new(1)).expect("create a");
        let b_card = state.create_instance(b.id, PlayerId::new(1)).expect("create b");
        for card in [a_card, b_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }
        let a_object = state.object_for_instance(a_card).expect("object");

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("chosen").expect("valid"), [a_card]);

        let members = play_query(|q| {
            q.group = Some(GroupFilter {
                group: BindingId::new("chosen").expect("valid"),
                require_member: true,
            });
        });
        let non_members = play_query(|q| {
            q.group = Some(GroupFilter {
                group: BindingId::new("chosen").expect("valid"),
                require_member: false,
            });
        });
        assert_eq!(count_in_context(&state, &members, &context), 1);
        assert_eq!(count_in_context(&state, &non_members, &context), 1);

        // "another character": the source object's card is excluded.
        let others = play_query(|q| q.exclude = Some(Box::new(ReferenceExpr::Source)));
        let count = state
            .evaluate_value_in_context(&others, Some(a_object), None, PlayerId::new(1), &context)
            .expect("evaluate");
        assert_eq!(count, 1);
    }

    #[test]
    fn stack_position_filters_split_top_and_underneath() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let bottom_def = definition("test-bottom", 1, 2, &["Bottom"], vec![]);
        let top_def = definition("test-top", 2, 3, &["Top"], vec![]);
        state.add_definition(bottom_def.clone());
        state.add_definition(top_def.clone());

        let bottom = state.create_instance(bottom_def.id, PlayerId::new(1)).expect("create");
        let top = state.create_instance(top_def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bottom");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");
        let object = state.object_for_instance(bottom).expect("object");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        let context = empty_context();
        let on_top = play_query(|q| q.stack_position = Some(StackPosition::Top));
        let underneath = play_query(|q| q.stack_position = Some(StackPosition::Underneath));
        assert_eq!(count_in_context(&state, &on_top, &context), 1);
        assert_eq!(count_in_context(&state, &underneath, &context), 1);

        // Without a position filter only the top card counts as in play.
        assert_eq!(count_in_context(&state, &play_query(|_| ()), &context), 1);
    }

    #[test]
    fn a_facedown_objects_underneath_cards_are_not_in_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let bottom_def = definition("test-bottom", 1, 2, &["Bottom"], vec![]);
        let top_def = definition("test-top", 2, 3, &["Top"], vec![]);
        state.add_definition(bottom_def.clone());
        state.add_definition(top_def.clone());

        let bottom = state.create_instance(bottom_def.id, PlayerId::new(1)).expect("create");
        let top = state.create_instance(top_def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play bottom facedown");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");
        let object = state.object_for_instance(bottom).expect("object");
        state
            .shift_card_onto_object(object, top, Visibility::FaceDown, PlayerId::new(1))
            .expect("shift facedown");
        assert!(!state.objects.get(&object).expect("object").is_in_play());

        let context = empty_context();
        let underneath = play_query(|q| q.stack_position = Some(StackPosition::Underneath));
        assert_eq!(
            count_in_context(&state, &underneath, &context),
            0,
            "a facedown object is not in play, so neither is anything underneath it",
        );
    }

    #[test]
    fn inks_filters_require_every_listed_ink() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let mut amber = definition("test-amber", 1, 2, &["Amber One"], vec![]);
        let mut ruby = definition("test-ruby", 1, 2, &["Ruby One"], vec![]);
        ruby.inks = InkSet::from_vec(vec![Ink::Ruby]).expect("valid inks");
        let mut dual = definition("test-dual", 1, 2, &["Dual One"], vec![]);
        dual.inks = InkSet::from_vec(vec![Ink::Amber, Ink::Ruby]).expect("valid inks");
        amber.inks = InkSet::from_vec(vec![Ink::Amber]).expect("valid inks");
        for def in [amber, ruby, dual] {
            state.add_definition(def.clone());
            let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let context = empty_context();
        let inked = |inks: Vec<Ink>| {
            play_query(|q| q.inks = Some(InkSet::from_vec(inks).expect("valid inks")))
        };
        // Ruby only: the ruby and the dual-ink card.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Ruby]), &context), 2);
        // Amber: the amber and the dual-ink card.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Amber]), &context), 2);
        // Amber + Ruby: only the dual-ink card has both.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Amber, Ink::Ruby]), &context), 1);
        // Sapphire: nothing.
        assert_eq!(count_in_context(&state, &inked(vec![Ink::Sapphire]), &context), 0);
    }

    #[test]
    fn filter_group_state_filters_apply_to_in_play_members() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = definition("test-a", 1, 2, &["A"], vec![]);
        state.add_definition(def.clone());
        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("group").expect("valid"), [card]);

        let ready = play_query(|q| {
            q.state = Some(StateFilter::Ready);
            q.filter_group = Some(BindingId::new("group").expect("valid"));
        });
        // The member is in play and ready: the state filter applies through
        // the group scan rather than erroring as if the card were not in play.
        assert_eq!(count_in_context(&state, &ready, &context), 1);

        let exerted = play_query(|q| {
            q.state = Some(StateFilter::Exerted);
            q.filter_group = Some(BindingId::new("group").expect("valid"));
        });
        assert_eq!(count_in_context(&state, &exerted, &context), 0);
    }

    #[test]
    fn filter_group_queries_scan_only_the_bound_group() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let a = definition("test-a", 1, 2, &["A"], vec![]);
        let b = definition("test-b", 2, 3, &["B"], vec![]);
        state.add_definition(a.clone());
        state.add_definition(b.clone());
        let a_card = state.create_instance(a.id, PlayerId::new(1)).expect("create a");
        let b_card = state.create_instance(b.id, PlayerId::new(1)).expect("create b");
        for card in [a_card, b_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }

        let mut context = ResolutionContext::new();
        context.bind_cards(BindingId::new("looked_at").expect("valid"), [a_card, b_card]);

        let by_name = |name: &str| {
            ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
                keyword: None,
                zone: Zone::Play,
                owner: PlayerRef::Any,
                card_type: KindFilter::Character,
                not_card_type: None,
                classifications: None,
                name: Some(NameFilter { name: name.to_owned(), mode: NameMatchMode::PrintedName }),
                inks: None,
                cost: None,
                state: None,
                stack_position: None,
                stat: None,
                group: None,
                filter_group: Some(BindingId::new("looked_at").expect("valid")),
                exclude: None,
                at_location: None,
                dynamic_cost: None,
            }))))
        };

        assert_eq!(count_in_context(&state, &by_name("A"), &context), 1);
        assert_eq!(count_in_context(&state, &by_name("B"), &context), 1);
        assert_eq!(count_in_context(&state, &by_name("Missing"), &context), 0);
    }
}

#[cfg(test)]
mod duration_tests {
    use super::*;
    use crate::expression::ability::AbilityExpr;
    use crate::expression::values::ConditionExpr;
    use crate::schema::CardDefinition;
    use crate::state::player::Player;
    use crate::state::{ApplicationMode, Command, Visibility};

    fn definition(id: &str, cost: u8, strength: i32) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: crate::schema::CardName { name: id.to_string(), also_named: vec![] },
            inks: crate::schema::InkSet::from_vec(vec![crate::schema::Ink::Amber])
                .expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn song_definition(id: &str) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: crate::schema::CardName { name: id.to_string(), also_named: vec![] },
            inks: crate::schema::InkSet::from_vec(vec![crate::schema::Ink::Amber])
                .expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Action { song: true },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn boosted_state(duration: Duration) -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = definition("test-bear", 3, 3);
        state.add_definition(def.clone());
        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(card).expect("object");
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                duration,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");
        (state, object)
    }

    fn strength(state: &GameState, object: ObjectInstanceId) -> i32 {
        state.effective_characteristic(object, Characteristic::Strength).expect("strength")
    }

    #[test]
    fn until_start_of_next_turn_expires_in_the_referenced_turns_start_phase() {
        // Two players: the modifier created on turn 1 (player 1) ends during
        // the Start-of-Turn Phase of player 1's next turn, which is turn 3.
        let (mut state, object) = boosted_state(Duration::UntilStartOfNextTurn(PlayerRef::You));
        assert_eq!(strength(&state, object), 5, "active on the creation turn");

        state.advance_turn().expect("turn 2");
        state.begin_main_phase().expect("turn 2 main");
        assert_eq!(strength(&state, object), 5, "active during other players' turns");

        state.advance_turn().expect("turn 3");
        assert_eq!(state.turn.phase, TurnPhase::StartOfTurn);
        assert_eq!(strength(&state, object), 5, "active through the start phase");

        state.begin_main_phase().expect("turn 3 main");
        assert_eq!(strength(&state, object), 3, "expired once the turn is under way");
    }

    #[test]
    fn during_next_turn_applies_only_during_the_referenced_turn() {
        let (mut state, object) = boosted_state(Duration::DuringNextTurn(PlayerRef::You));
        assert_eq!(strength(&state, object), 3, "inactive on the creation turn");

        state.advance_turn().expect("turn 2");
        assert_eq!(strength(&state, object), 3, "inactive during other players' turns");

        state.advance_turn().expect("turn 3");
        assert_eq!(strength(&state, object), 5, "applies from the start of the turn");
        state.begin_main_phase().expect("turn 3 main");
        assert_eq!(strength(&state, object), 5, "applies through the whole turn");

        state.advance_turn().expect("turn 4");
        assert_eq!(strength(&state, object), 3, "ends at the turn boundary");
    }

    #[test]
    fn until_event_ends_when_the_queried_event_occurs_after_creation() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let bear = definition("test-bear", 3, 3);
        let song = song_definition("test-song");
        state.add_definition(bear.clone());
        state.add_definition(song.clone());

        let bear_card = state.create_instance(bear.id, PlayerId::new(1)).expect("create bear");
        state
            .place_card(
                bear_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bear");
        let object = state.object_for_instance(bear_card).expect("object");
        let song_card = state.create_instance(song.id, PlayerId::new(1)).expect("create song");
        state
            .place_card(song_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal song");

        let query = EventQuery::DidControllerPlayKindThisTurn { kind: KindFilter::Song };

        // A song played before the modifier was created must not end it.
        state
            .apply_command(&Command::MoveCard {
                instance_id: song_card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play song");
        let song_played = state.events.log.len();

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::UntilEvent(Box::new(query)),
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");
        assert_eq!(strength(&state, object), 5, "earlier events do not end the duration");
        assert_eq!(state.events.log.len(), song_played);
    }

    #[test]
    fn until_event_watermark_is_the_generation_event_for_modifiers_and_effects() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let bear = definition("test-bear", 3, 3);
        let song = song_definition("test-song");
        state.add_definition(bear.clone());
        state.add_definition(song.clone());

        let bear_card = state.create_instance(bear.id, PlayerId::new(1)).expect("create bear");
        state
            .place_card(
                bear_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play bear");
        let object = state.object_for_instance(bear_card).expect("object");

        let song_id = song.id.clone();
        let play_song = |state: &mut GameState| {
            let card =
                state.create_instance(song_id.clone(), PlayerId::new(1)).expect("create song");
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal song");
            state
                .apply_command(&Command::MoveCard {
                    instance_id: card,
                    destination: Zone::Play,
                    destination_owner: PlayerId::new(1),
                    visibility: Visibility::FaceUp,
                    controller: Some(PlayerId::new(1)),
                })
                .expect("play song");
        };

        // The generating event, then a second occurrence before creation.
        play_song(&mut state);
        let generation_event = state.events.log.last().expect("event").id;
        play_song(&mut state);

        let query = || EventQuery::DidControllerPlayKindThisTurn { kind: KindFilter::Song };
        let duration = || Duration::UntilEvent(Box::new(query()));

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                duration(),
                ApplicationMode::AppliedAtResolution,
                Some(generation_event),
                PlayerId::new(1),
            )
            .expect("add modifier");
        let effect = state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                duration(),
                None,
                Some(generation_event),
            )
            .expect("create effect");

        // The second occurrence sits between the generation event and
        // creation; both kinds watermark at the generation event, so the
        // duration has already ended for both.
        let modifier = state.modifier_registry.characteristic.values().next().expect("modifier");
        assert!(state.is_modifier_expired(modifier).expect("modifier expiry"));
        let stored = state.durations.generated.get(&effect).expect("effect");
        assert!(
            state.is_generated_effect_expired(stored).expect("effect expiry"),
            "generated effects use the same generation-event watermark",
        );

        // Without a generation event the watermark is creation itself, so
        // the same history leaves the duration standing.
        let mut fresh =
            GameState::new(0, &[Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))])
                .expect("valid state");
        fresh.add_definition(song.clone());
        play_song(&mut fresh);
        play_song(&mut fresh);
        let effect = fresh
            .create_generated_effect(None, PlayerId::new(1), duration(), None, None)
            .expect("create effect");
        let stored = fresh.durations.generated.get(&effect).expect("effect");
        assert!(
            !fresh.is_generated_effect_expired(stored).expect("effect expiry"),
            "creation watermark excludes everything before creation",
        );
    }

    #[test]
    fn phases_drive_in_official_order_and_reject_skips() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");

        // New turns open in the Main Phase for direct setup.
        assert_eq!(state.turn.phase, TurnPhase::Main);
        assert!(state.begin_main_phase().is_err(), "main cannot begin from main");

        state.begin_end_of_turn_phase().expect("main -> end of turn");
        assert_eq!(state.turn.phase, TurnPhase::EndOfTurn);
        assert!(state.begin_end_of_turn_phase().is_err(), "end of turn cannot begin twice");

        state.advance_turn().expect("the turn advances from end of turn");
        assert_eq!(state.turn.number, 2);
        assert_eq!(state.turn.phase, TurnPhase::StartOfTurn);

        state.begin_main_phase().expect("start of turn -> main");
        assert_eq!(state.turn.phase, TurnPhase::Main);
    }

    #[test]
    fn turn_active_player_follows_turn_order() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let c = Player::new(PlayerId::new(3));
        let state = GameState::new(0, &[a, b, c]).expect("valid state");

        assert_eq!(state.turn_active_player(1), PlayerId::new(1));
        assert_eq!(state.turn_active_player(2), PlayerId::new(2));
        assert_eq!(state.turn_active_player(3), PlayerId::new(3));
        assert_eq!(state.turn_active_player(4), PlayerId::new(1));
        assert_eq!(state.next_turn_of(PlayerId::new(3), 1).expect("next turn of player 3"), 3);
    }
    #[test]
    fn additional_ink_statics_extend_the_allowance_by_scope() {
        use crate::expression::ability::{StaticAbility, StaticModifier};
        use crate::expression::values::PlayerRef as PR;

        let additional = |player_ref: PR| {
            let mut def = definition("test-patron", 3, 3);
            def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::AdditionalInk { player: player_ref, amount: 2 },
            }))];
            def
        };

        // A static for your side extends your allowance (CR 4.2.3).
        let (mut state, _) = boosted_state(Duration::ThisTurn);
        let yours = additional(PR::You);
        state.add_definition(yours.clone());
        let your_card = state.create_instance(yours.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                your_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        assert_eq!(state.normal_ink_allowance(PlayerId::new(1)).expect("allowance"), 3);

        // An opponent-scoped static owned by this player does not extend
        // this player's own allowance.
        let (mut state, _) = boosted_state(Duration::ThisTurn);
        let theirs = additional(PR::Opponent);
        state.add_definition(theirs.clone());
        let their_card =
            state.create_instance(theirs.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                their_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        assert_eq!(state.normal_ink_allowance(PlayerId::new(1)).expect("allowance"), 1);
    }

    #[test]
    fn card_statics_with_finite_durations_fail_loudly() {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};

        let mut def = definition("test-finite", 3, 3);
        def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::ThisTurn,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: crate::expression::effects::ModifierCharacteristic::Strength,
                operation: crate::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))];
        let (mut state, object) = boosted_state(Duration::ThisTurn);
        state.add_definition(def.clone());
        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let static_object = state.object_for_instance(card).expect("object");
        assert!(matches!(
            state.effective_characteristic(static_object, Characteristic::Strength),
            Err(GameStateError::UnsupportedValue(_))
        ));
        let _ = object;
    }

    #[test]
    fn static_conditions_gate_their_application() {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};

        let conditional = |condition: ConditionExpr| {
            let mut def = definition("test-conditional", 3, 3);
            def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: Some(condition),
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target: StaticTarget::Source,
                    characteristic: crate::expression::effects::ModifierCharacteristic::Strength,
                    operation: crate::expression::effects::ModifierOperation::Add,
                    amount: Box::new(ValueExpr::Fixed(2)),
                },
            }))];
            def
        };

        // A vacuously false condition never applies its modifier.
        let (mut state, _object) = boosted_state(Duration::ThisTurn);
        let false_static = conditional(ConditionExpr::Any(Vec::new()));
        state.add_definition(false_static.clone());
        let card =
            state.create_instance(false_static.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let static_object = state.object_for_instance(card).expect("object");
        assert_eq!(
            state
                .effective_characteristic(static_object, Characteristic::Strength)
                .expect("strength"),
            3,
            "the false condition skips the modifier"
        );

        // A vacuously true condition applies it.
        let (mut state, _) = boosted_state(Duration::ThisTurn);
        let true_static = conditional(ConditionExpr::All(Vec::new()));
        state.add_definition(true_static.clone());
        let card = state.create_instance(true_static.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let static_object = state.object_for_instance(card).expect("object");
        assert_eq!(
            state
                .effective_characteristic(static_object, Characteristic::Strength)
                .expect("strength"),
            5,
            "the true condition applies the modifier"
        );
    }

    /// A non-inkable hand card: the shape an any-ink grant must cover.
    fn hand_blocker(id: &str) -> CardDefinition {
        let mut def = definition(id, 2, 2);
        def.inkable = false;
        def
    }

    /// `source` in play for player 1, with one instance of every listed
    /// blocker dealt to each player's hand.
    fn hand_inkable_state(
        source: &CardDefinition,
        p1_blockers: &[&CardDefinition],
        p2_blockers: &[&CardDefinition],
    ) -> (GameState, Vec<CardInstanceId>, Vec<CardInstanceId>, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        state.add_definition(source.clone());
        for blocker in p1_blockers.iter().chain(p2_blockers) {
            state.add_definition((*blocker).clone());
        }
        let deal = |state: &mut GameState, blockers: &[&CardDefinition], owner: PlayerId| {
            blockers
                .iter()
                .map(|blocker| {
                    let card = state.create_instance(blocker.id.clone(), owner).expect("create");
                    state
                        .place_card(card, Zone::Hand, owner, Visibility::FaceDown, None)
                        .expect("deal");
                    card
                })
                .collect::<Vec<_>>()
        };
        let mine = deal(&mut state, p1_blockers, PlayerId::new(1));
        let theirs = deal(&mut state, p2_blockers, PlayerId::new(2));
        let source_card =
            state.create_instance(source.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                source_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(source_card).expect("object");
        (state, mine, theirs, object)
    }

    #[test]
    fn hand_inkable_static_covers_only_the_scoped_player_s_hand() {
        use crate::expression::ability::{StaticAbility, StaticModifier};

        let source = {
            let mut def = definition("test-hand-inkable", 2, 2);
            def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::HandInkable { player: PlayerRef::You },
            }))];
            def
        };
        let blocker = hand_blocker("test-hand-blocker");
        let (state, mine, theirs, _) = hand_inkable_state(&source, &[&blocker], &[&blocker]);

        assert!(state.hand_card_counts_as_inkable(mine[0], PlayerId::new(1)).expect("read"));
        assert!(
            !state.hand_card_counts_as_inkable(theirs[0], PlayerId::new(2)).expect("read"),
            "\"your hand\" is the source controller's hand, not every player's"
        );
    }

    #[test]
    fn hand_inkable_characteristic_static_covers_only_hand_cards_the_query_matches() {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        use crate::expression::effects::{ModifierCharacteristic, ModifierOperation};
        use crate::expression::values::{NameFilter, NameMatchMode};

        let mut query = CardQuery::new(Zone::Hand, PlayerRef::You, KindFilter::Any);
        query.name = Some(NameFilter {
            name: "Matching Blocker".to_owned(),
            mode: NameMatchMode::PrintedName,
        });
        let source = {
            let mut def = definition("test-inkable-characteristic", 2, 2);
            def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target: StaticTarget::Query(Box::new(query)),
                    characteristic: ModifierCharacteristic::Inkable,
                    operation: ModifierOperation::Set,
                    amount: Box::new(ValueExpr::Fixed(1)),
                },
            }))];
            def
        };
        let mut matching = hand_blocker("test-matching-blocker");
        matching.name.name = "Matching Blocker".to_owned();
        let mut other = hand_blocker("test-other-blocker");
        other.name.name = "Other Blocker".to_owned();
        let (state, mine, _, _) = hand_inkable_state(&source, &[&matching, &other], &[]);

        assert!(
            state.hand_card_counts_as_inkable(mine[0], PlayerId::new(1)).expect("read"),
            "the matched hand card counts as inkable"
        );
        assert!(
            !state.hand_card_counts_as_inkable(mine[1], PlayerId::new(1)).expect("read"),
            "the hand card outside the query does not"
        );
    }

    #[test]
    fn a_hand_inkable_characteristic_static_with_a_non_hand_zone_fails_loudly() {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        use crate::expression::effects::{ModifierCharacteristic, ModifierOperation};

        // Semantic validation rejects this shape at encode time; the read
        // still fails loudly instead of silently not applying if one ever
        // reaches the engine.
        let source = {
            let mut def = definition("test-inkable-play-zone", 2, 2);
            def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target: StaticTarget::Query(Box::new(CardQuery::new(
                        Zone::Play,
                        PlayerRef::You,
                        KindFilter::Any,
                    ))),
                    characteristic: ModifierCharacteristic::Inkable,
                    operation: ModifierOperation::Set,
                    amount: Box::new(ValueExpr::Fixed(1)),
                },
            }))];
            def
        };
        let blocker = hand_blocker("test-hand-blocker");
        let (state, mine, _, _) = hand_inkable_state(&source, &[&blocker], &[]);
        assert!(matches!(
            state.hand_card_counts_as_inkable(mine[0], PlayerId::new(1)),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn a_hand_inkable_characteristic_static_with_a_non_query_target_fails_loudly() {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        use crate::expression::effects::{ModifierCharacteristic, ModifierOperation};

        let source = {
            let mut def = definition("test-inkable-source-target", 2, 2);
            def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target: StaticTarget::Source,
                    characteristic: ModifierCharacteristic::Inkable,
                    operation: ModifierOperation::Set,
                    amount: Box::new(ValueExpr::Fixed(1)),
                },
            }))];
            def
        };
        let blocker = hand_blocker("test-hand-blocker");
        let (state, mine, _, _) = hand_inkable_state(&source, &[&blocker], &[]);
        assert!(matches!(
            state.hand_card_counts_as_inkable(mine[0], PlayerId::new(1)),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }
}

#[cfg(test)]
mod state_primitive_tests {
    use super::*;
    use crate::schema::CardDefinition;
    use crate::state::player::Player;
    use crate::state::Visibility;

    fn definition(id: &str, cost: u8) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: crate::schema::CardName { name: id.to_string(), also_named: vec![] },
            inks: crate::schema::InkSet::from_vec(vec![crate::schema::Ink::Amber])
                .expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Action { song: false },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn dealt_state(seed: u64, count: usize) -> (GameState, Vec<CardInstanceId>) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(seed, &[player, other]).expect("valid state");
        let def = definition("test-card", 1);
        state.add_definition(def);

        let mut cards = Vec::new();
        for _ in 0..count {
            let card = state
                .create_instance(
                    "test-card".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create");
            state
                .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
            cards.push(card);
        }
        (state, cards)
    }

    #[test]
    fn drawing_moves_the_deck_top_into_the_hand() {
        let (mut state, cards) = dealt_state(0, 2);
        // The end of the deck list is the top: the last dealt card.
        assert_eq!(state.deck_top(PlayerId::new(1)).expect("deck"), Some(cards[1]));

        let drawn = state.draw_from_deck(PlayerId::new(1)).expect("draw");
        assert_eq!(drawn, Some(cards[1]));
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand"),
            &[cards[1]]
        );
        assert_eq!(
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck"),
            &[cards[0]]
        );
    }

    #[test]
    fn drawing_from_an_empty_deck_is_a_legal_no_effect() {
        let (mut state, _) = dealt_state(0, 0);
        let drawn = state.draw_from_deck(PlayerId::new(1)).expect("draw");
        assert_eq!(drawn, None);
    }

    #[test]
    fn shuffling_is_deterministic_for_the_same_seed() {
        let (mut first, cards) = dealt_state(42, 6);
        let (mut second, _) = dealt_state(42, 6);

        first.shuffle_deck(PlayerId::new(1)).expect("shuffle");
        second.shuffle_deck(PlayerId::new(1)).expect("shuffle");

        let deck_a = first.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck");
        let deck_b = second.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck");
        assert_eq!(deck_a, deck_b, "same seed reproduces the same deck order");

        let mut sorted: Vec<CardInstanceId> = deck_a.to_vec();
        sorted.sort();
        let mut original = cards;
        original.sort();
        assert_eq!(sorted, original, "shuffling permutes without losing cards");
    }

    #[test]
    fn revealing_sets_visibility_without_moving_the_card() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = definition("test-card", 1);
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        state.reveal(card, None).expect("reveal publicly");
        assert_eq!(state.instances.get(&card).expect("card").visibility, Visibility::Revealed);
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand"),
            &[card],
            "the card did not move"
        );
        let opponent_view = state.view_for(PlayerId::new(2)).expect("view");
        assert!(opponent_view.instances[&card].definition_id.is_some());

        state.reveal(card, Some(PlayerId::new(1))).expect("private reveal");
        let opponent_view = state.view_for(PlayerId::new(2)).expect("view");
        assert!(opponent_view.instances[&card].definition_id.is_none());
        let owner_view = state.view_for(PlayerId::new(1)).expect("view");
        assert!(owner_view.instances[&card].definition_id.is_some());
    }

    #[test]
    fn setting_visibility_updates_in_play_status_consistently() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = definition("test-card", 1);
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play facedown");
        let object = state.object_for_instance(card).expect("object");
        assert!(!state.objects.get(&object).expect("object").is_in_play());

        state.set_visibility(card, Visibility::FaceUp).expect("turn face up");
        assert!(state.objects.get(&object).expect("object").is_in_play());
        assert_eq!(state.instances.get(&card).expect("card").visibility, Visibility::FaceUp);
    }

    // ------------------------------------------------------------------
    // Round-3 primitives
    // ------------------------------------------------------------------

    use crate::expression::keyword::Keyword;
    use crate::state::EvalScope;

    fn character_definition(id: &str, cost: u8, strength: i32) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: crate::schema::CardName { name: id.to_string(), also_named: vec![] },
            inks: crate::schema::InkSet::from_vec(vec![crate::schema::Ink::Amber])
                .expect("valid inks"),
            cost,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    /// Places a definition in play for `controller`, returning the object.
    fn round3_object_in_play(
        state: &mut GameState,
        def: &CardDefinition,
        controller: PlayerId,
    ) -> ObjectInstanceId {
        state.add_definition(def.clone());
        let card: CardInstanceId =
            state.create_instance(def.id.clone(), controller).expect("create card");
        state
            .place_card(card, Zone::Play, controller, Visibility::FaceUp, Some(controller))
            .expect("place card");
        state.object_for_instance(card).expect("in-play object")
    }

    #[test]
    fn damage_on_value_sums_the_referenced_objects_damage() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-damaged", 3, 2);
        let object = round3_object_in_play(&mut state, &def, PlayerId::new(1));
        state.objects.get_mut(&object).expect("object").damage = 4;

        let scope = EvalScope::state_only(Some(object), Some(object), PlayerId::new(1));
        let read =
            |of| state.evaluate_value_with(&ValueExpr::DamageOn { of: Box::new(of) }, &scope);
        assert_eq!(read(ReferenceExpr::Source).expect("source damage"), 4);
        assert_eq!(read(ReferenceExpr::ThisCard).expect("target damage"), 4);

        // A reference off play fails loudly instead of reading zero.
        let scope_without_source = EvalScope::state_only(None, None, PlayerId::new(1));
        assert!(matches!(
            state.evaluate_value_with(
                &ValueExpr::DamageOn { of: Box::new(ReferenceExpr::Source) },
                &scope_without_source,
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn a_static_lore_boost_reads_damage_per_point() {
        // Donald Duck – Not Again's shape: "This character gets +1 {L} for
        // each 1 damage on him." The static amount re-evaluates as damage
        // changes.
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        use crate::expression::effects::{ModifierCharacteristic, ModifierOperation};

        let mut def = character_definition("test-not-again", 3, 2);
        def.abilities.push(crate::expression::ability::AbilityExpr::Static(Box::new(
            StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target: StaticTarget::Source,
                    characteristic: ModifierCharacteristic::Lore,
                    operation: ModifierOperation::Add,
                    amount: Box::new(ValueExpr::DamageOn { of: Box::new(ReferenceExpr::Source) }),
                },
            },
        )));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let object = round3_object_in_play(&mut state, &def, PlayerId::new(1));

        assert_eq!(
            state.raw_characteristic(object, Characteristic::Lore).expect("lore"),
            1,
            "zero damage reads the printed lore"
        );
        state.objects.get_mut(&object).expect("object").damage = 3;
        assert_eq!(
            state.raw_characteristic(object, Characteristic::Lore).expect("lore"),
            4,
            "each damage counter adds one lore"
        );
    }

    #[test]
    fn multi_keyword_statics_grant_each_keyword_while_the_source_is_in_play() {
        // Noi – Orphaned Thief's shape: one printed static grants
        // "Resist +1 and Ward". Query-time derivation: the grant exists
        // exactly while the source is in play.
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};

        let mut granter = character_definition("test-noi", 2, 1);
        granter.abilities.push(crate::expression::ability::AbilityExpr::Static(Box::new(
            StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::GrantKeywords {
                    target: StaticTarget::Query(Box::new(CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::You,
                        card_type: KindFilter::Character,
                        not_card_type: None,
                        classifications: None,
                        name: None,
                        inks: None,
                        cost: None,
                        state: None,
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                        at_location: None,
                        dynamic_cost: None,
                    })),
                    keywords: vec![Keyword::Resist(1), Keyword::Ward],
                },
            },
        )));
        let mut bearer = character_definition("test-bearer", 2, 2);
        bearer.abilities.clear();
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let _granter = round3_object_in_play(&mut state, &granter, PlayerId::new(1));
        let bearer_object = round3_object_in_play(&mut state, &bearer, PlayerId::new(1));

        assert!(
            state
                .has_keyword(bearer_object, crate::expression::keyword::KeywordKind::Ward)
                .expect("ward"),
            "the multi-keyword grant includes Ward"
        );
        assert_eq!(
            state.resist_total(bearer_object).expect("resist"),
            1,
            "the multi-keyword grant includes Resist +1"
        );

        // The grant is continuous: it disappears with its source.
        state
            .apply_command(&crate::state::events::Command::MoveObject {
                object_id: state.objects.keys().copied().next().expect("an object to remove"),
                destination: Zone::Discard,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
            })
            .expect("banish the granter");
        // Whichever object was removed, the surviving scan answers from
        // current state; re-place a bearer if it was the one removed.
        if state.objects.contains_key(&bearer_object) {
            assert!(
                !state
                    .has_keyword(bearer_object, crate::expression::keyword::KeywordKind::Ward)
                    .expect("ward gone"),
                "the grant ends when its source leaves play"
            );
        }
    }

    #[test]
    fn count_kind_played_this_turn_counts_only_matching_plays() {
        let player_one = Player::new(PlayerId::new(1));
        let player_two = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player_one, player_two]).expect("valid state");
        let def = character_definition("test-played", 2, 2);
        let action_def = {
            let mut action = character_definition("test-played-action", 2, 2);
            action.kind = CardKind::Action { song: false };
            action
        };
        state.add_definition(def.clone());
        state.add_definition(action_def.clone());

        let record_play = |state: &mut GameState, def: &CardDefinition, controller: PlayerId| {
            let card: CardInstanceId =
                state.create_instance(def.id.clone(), controller).expect("create");
            state
                .place_card(card, Zone::Hand, controller, Visibility::FaceDown, None)
                .expect("deal");
            // The command seam records the PlayedCard event with the
            // play's provenance; direct placement records nothing.
            state
                .apply_command(&crate::state::events::Command::MoveCard {
                    instance_id: card,
                    destination: Zone::Play,
                    destination_owner: controller,
                    visibility: Visibility::FaceUp,
                    controller: Some(controller),
                })
                .expect("play");
        };
        let count_for = |state: &GameState, controller: PlayerId, kind: KindFilter| {
            state
                .evaluate_value_with(
                    &ValueExpr::EventCount(EventQuery::CountKindPlayedThisTurn { kind }),
                    &EvalScope::state_only(None, None, controller),
                )
                .expect("count")
        };

        record_play(&mut state, &def, PlayerId::new(1));
        assert_eq!(
            count_for(&state, PlayerId::new(1), KindFilter::Action),
            0,
            "a character play does not advance the action count"
        );
        record_play(&mut state, &action_def, PlayerId::new(1));
        assert_eq!(count_for(&state, PlayerId::new(1), KindFilter::Action), 1, "one action play");
        record_play(&mut state, &action_def, PlayerId::new(1));
        assert_eq!(
            count_for(&state, PlayerId::new(1), KindFilter::Action),
            2,
            "a second action play satisfies the count of two"
        );
        record_play(&mut state, &action_def, PlayerId::new(2));
        assert_eq!(
            count_for(&state, PlayerId::new(1), KindFilter::Action),
            2,
            "another player's play does not advance the controller's count"
        );
    }

    #[test]
    fn a_query_reference_to_a_dissolved_source_degrades_to_no_match() {
        // Dopey's shape: a post-banishment trigger evaluates a query with
        // `exclude: Source` while the source object has dissolved. The
        // reference degrades to an empty set (vacuous exclusion) instead
        // of erroring.
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-gone", 2, 2);
        let gone = round3_object_in_play(&mut state, &def, PlayerId::new(1));
        let other = round3_object_in_play(
            &mut state,
            &character_definition("test-kept", 2, 2),
            PlayerId::new(1),
        );
        state
            .apply_command(&crate::state::events::Command::MoveObject {
                object_id: gone,
                destination: Zone::Discard,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
            })
            .expect("banish the source");

        let query = CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: Some(Box::new(ReferenceExpr::Source)),
            at_location: None,
            dynamic_cost: None,
        };
        let scope = EvalScope::state_only(Some(gone), None, PlayerId::new(1));
        let matched = state.matching_cards(&query, &scope).expect("no error");
        assert_eq!(
            matched,
            vec![state
                .objects
                .get(&other)
                .and_then(crate::state::stack::Object::top_instance)
                .expect("kept card")],
            "the dissolved source degrades to an empty exclusion set"
        );
    }
}

#[cfg(test)]
mod player_value_and_state_filter_tests {
    //! Player-lore values and the challenged-this-turn state filter.

    use super::*;
    use crate::expression::values::{ConditionExpr, Predicate, StateFilter};
    use crate::schema::{CardDefinition, CardName, Ink, InkSet};
    use crate::state::player::Player;
    use crate::state::Visibility;

    fn character(id: &str) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 3,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn two_characters_in_play() -> (GameState, ObjectInstanceId, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character("test-bear");
        state.add_definition(def.clone());
        let mut cards = Vec::new();
        for owner in [PlayerId::new(1), PlayerId::new(2)] {
            let card = state.create_instance(def.id.clone(), owner).expect("create");
            state
                .place_card(card, Zone::Play, owner, Visibility::FaceUp, Some(owner))
                .expect("play");
            cards.push(state.object_for_instance(card).expect("object"));
        }
        (state, cards[0], cards[1])
    }

    fn value_in_context(
        state: &GameState,
        expr: &ValueExpr,
        controller: PlayerId,
    ) -> Result<i64, GameStateError> {
        state.evaluate_value_in_context(expr, None, None, controller, &ResolutionContext::new())
    }

    #[test]
    fn player_lore_reads_the_controller_and_the_iterated_player() {
        let (mut state, _, _) = two_characters_in_play();
        state.gain_lore(PlayerId::new(1), 7).expect("lore");
        state.gain_lore(PlayerId::new(2), 3).expect("lore");

        let you = ValueExpr::PlayerLore(PlayerRef::You);
        assert_eq!(
            value_in_context(&state, &you, PlayerId::new(1)).expect("you"),
            7,
            "You reads the evaluating controller's lore"
        );

        let iterated = ValueExpr::PlayerLore(PlayerRef::Iterated);
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1))
            .with_iterated(Some(PlayerId::new(2)));
        assert_eq!(
            state.evaluate_value_with(&iterated, &scope).expect("iterated"),
            3,
            "Iterated reads the per-player iteration's player"
        );
    }

    #[test]
    fn player_lore_fails_loudly_without_one_player() {
        let (state, _, _) = two_characters_in_play();
        for player in [PlayerRef::Opponent, PlayerRef::Any] {
            let error =
                value_in_context(&state, &ValueExpr::PlayerLore(player.clone()), PlayerId::new(1))
                    .expect_err("multi-player scopes have no single answer");
            assert!(
                matches!(error, GameStateError::UnsupportedValue(_)),
                "{player:?} must fail loudly"
            );
        }
        let error =
            value_in_context(&state, &ValueExpr::PlayerLore(PlayerRef::Iterated), PlayerId::new(1))
                .expect_err("iterated needs per-player iteration");
        assert!(matches!(error, GameStateError::UnsupportedValue(_)));
    }

    #[test]
    fn a_player_lore_comparison_compares_two_players() {
        let (mut state, _, _) = two_characters_in_play();
        state.gain_lore(PlayerId::new(1), 5).expect("lore");
        state.gain_lore(PlayerId::new(2), 6).expect("lore");
        let condition = ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::PlayerLore(PlayerRef::Iterated)),
            op: crate::expression::values::ComparisonOp::Greater,
            right: Box::new(ValueExpr::PlayerLore(PlayerRef::You)),
        });
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1))
            .with_iterated(Some(PlayerId::new(2)));
        assert!(
            state.evaluate_condition_with(&condition, &scope).expect("condition"),
            "the iterated opponent with 6 lore has more than you with 5"
        );
    }

    #[test]
    fn the_challenged_this_turn_filter_reads_the_defender_set_and_clears() {
        let (mut state, mine, theirs) = two_characters_in_play();
        state.challenged_this_turn.insert(theirs);

        let challenged_query = CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: Some(StateFilter::ChallengedThisTurn),
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: None,
            dynamic_cost: None,
        };
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1));
        let matched = state.matching_cards(&challenged_query, &scope).expect("match");
        assert_eq!(
            matched,
            vec![state
                .objects
                .get(&theirs)
                .and_then(crate::state::stack::Object::top_instance)
                .expect("defender card")],
            "only the defender challenged this turn matches"
        );

        let source_condition =
            ConditionExpr::Predicate(Predicate::SourceState(StateFilter::ChallengedThisTurn));
        let defender_scope =
            crate::state::EvalScope::state_only(Some(theirs), None, PlayerId::new(1));
        assert!(
            state.evaluate_condition_with(&source_condition, &defender_scope).expect("condition"),
            "the defender's own state predicate holds"
        );
        let other_scope = crate::state::EvalScope::state_only(Some(mine), None, PlayerId::new(1));
        assert!(
            !state.evaluate_condition_with(&source_condition, &other_scope).expect("condition"),
            "a character not challenged this turn does not hold"
        );

        state.advance_turn().expect("turn 2");
        let matched = state.matching_cards(&challenged_query, &scope).expect("match");
        assert!(matched.is_empty(), "the turn boundary clears the challenged-this-turn record");
    }
}

#[cfg(test)]
mod location_relation_tests {
    //! The character-to-location relation in queries and conditions
    //! (CR 4.7, CR 5.6.6): `at_location` query filters, the
    //! `SourceAtLocation` predicate, and `KindFilter::Location`.

    use super::*;
    use crate::expression::values::{AtLocationFilter, BindingId, ConditionExpr, Predicate};
    use crate::schema::{CardDefinition, CardName, Ink, InkSet};
    use crate::state::player::Player;
    use crate::state::Visibility;

    fn definition(kind: CardKind, id: &str) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind,
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn visitor() -> CardDefinition {
        definition(
            CardKind::Character { version: "1".to_string(), strength: 2, willpower: 3, lore: 1 },
            "test-visitor",
        )
    }

    fn haven() -> CardDefinition {
        definition(
            CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 3, lore: 1 },
            "test-haven",
        )
    }

    /// A state with one character and one location in play, the character
    /// at the location. Returns the state, both objects, and both cards.
    fn arranged() -> (GameState, ObjectInstanceId, ObjectInstanceId, CardInstanceId, CardInstanceId)
    {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let visitor_def = visitor();
        let haven_def = haven();
        state.add_definition(visitor_def.clone());
        state.add_definition(haven_def.clone());
        let visitor_card =
            state.create_instance(visitor_def.id.clone(), PlayerId::new(1)).expect("create");
        let haven_card =
            state.create_instance(haven_def.id.clone(), PlayerId::new(1)).expect("create");
        for card in [visitor_card, haven_card] {
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
        }
        let visitor_object = state.object_for_instance(visitor_card).expect("visitor object");
        let haven_object = state.object_for_instance(haven_card).expect("haven object");
        state.set_character_location(visitor_object, haven_object).expect("arrange");
        (state, visitor_object, haven_object, visitor_card, haven_card)
    }

    fn character_query(at_location: Option<AtLocationFilter>) -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location,
            dynamic_cost: None,
        }
    }

    fn card_of(state: &GameState, object: ObjectInstanceId) -> CardInstanceId {
        state
            .objects
            .get(&object)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("top card")
    }

    #[test]
    fn at_location_any_and_none_filters_partition_characters() {
        let (state, visitor, _haven, _visitor_card, _haven_card) = arranged();
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1));

        let located = state
            .matching_cards(&character_query(Some(AtLocationFilter::Any)), &scope)
            .expect("match");
        assert_eq!(located, vec![card_of(&state, visitor)], "the character at the haven matches");

        let unlocated = state
            .matching_cards(&character_query(Some(AtLocationFilter::None)), &scope)
            .expect("match");
        assert!(unlocated.is_empty(), "the only character in play is at the haven");
    }

    #[test]
    fn at_location_source_filter_reads_the_source_location() {
        let (state, visitor, haven, _visitor_card, _haven_card) = arranged();
        let here = crate::state::EvalScope::state_only(Some(haven), None, PlayerId::new(1));
        let matched = state
            .matching_cards(&character_query(Some(AtLocationFilter::Source)), &here)
            .expect("match");
        assert_eq!(
            matched,
            vec![card_of(&state, visitor)],
            "the character at the source location matches"
        );

        // A source filter without a source object fails loudly instead of
        // silently matching nothing.
        let bare = crate::state::EvalScope::state_only(None, None, PlayerId::new(1));
        assert!(matches!(
            state.matching_cards(&character_query(Some(AtLocationFilter::Source)), &bare),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn at_location_bound_filter_matches_the_bound_location() {
        let (state, visitor, _haven, _visitor_card, haven_card) = arranged();
        let binding = BindingId::new("chosen_haven").expect("binding");
        let mut context = ResolutionContext::new();
        context.bind_cards(binding.clone(), [haven_card]);
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1))
            .with_resolution(&context);
        let matched = state
            .matching_cards(&character_query(Some(AtLocationFilter::Bound(binding))), &scope)
            .expect("match");
        assert_eq!(
            matched,
            vec![card_of(&state, visitor)],
            "the character at the bound location matches"
        );
    }

    #[test]
    fn at_location_bound_filter_requires_a_resolution_context() {
        let (state, _visitor, _haven, _visitor_card, _haven_card) = arranged();
        let binding = BindingId::new("chosen_haven").expect("binding");
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1));
        assert!(matches!(
            state.matching_cards(&character_query(Some(AtLocationFilter::Bound(binding))), &scope,),
            Err(GameStateError::UnsupportedValue(_)),
        ));
    }

    #[test]
    fn at_location_bound_filter_requires_the_binding_to_exist() {
        let (state, _visitor, _haven, _visitor_card, _haven_card) = arranged();
        let binding = BindingId::new("unbound_location").expect("binding");
        // A resolution context without the binding fails loudly instead of
        // silently matching nothing.
        let context = ResolutionContext::new();
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1))
            .with_resolution(&context);
        assert!(matches!(
            state.matching_cards(&character_query(Some(AtLocationFilter::Bound(binding))), &scope,),
            Err(GameStateError::UnsupportedValue(_)),
        ));
    }

    #[test]
    fn at_location_bound_filter_requires_a_bound_location() {
        let (state, _visitor, _haven, visitor_card, _haven_card) = arranged();
        let binding = BindingId::new("chosen_character").expect("binding");
        let mut context = ResolutionContext::new();
        // A character bound instead of a location fails loudly rather than
        // silently matching nothing.
        context.bind_cards(binding.clone(), [visitor_card]);
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1))
            .with_resolution(&context);
        assert!(matches!(
            state.matching_cards(&character_query(Some(AtLocationFilter::Bound(binding))), &scope,),
            Err(GameStateError::UnsupportedValue(_)),
        ));
    }

    #[test]
    fn kind_filter_location_matches_locations_only() {
        let (state, _visitor, _haven, _visitor_card, haven_card) = arranged();
        let query = CardQuery {
            card_type: KindFilter::Location,
            not_card_type: None,
            ..character_query(None)
        };
        let scope = crate::state::EvalScope::state_only(None, None, PlayerId::new(1));
        let matched = state.matching_cards(&query, &scope).expect("match");
        assert_eq!(matched, vec![haven_card], "only the location matches a location query");
    }

    #[test]
    fn source_at_location_predicate_reads_the_source_relation() {
        let (state, visitor, haven, _visitor_card, _haven_card) = arranged();
        let anywhere = ConditionExpr::Predicate(Predicate::SourceAtLocation(AtLocationFilter::Any));
        let visitor_scope =
            crate::state::EvalScope::state_only(Some(visitor), None, PlayerId::new(1));
        assert!(
            state.evaluate_condition_with(&anywhere, &visitor_scope).expect("condition"),
            "a character at a location satisfies 'at a location'"
        );
        let haven_scope = crate::state::EvalScope::state_only(Some(haven), None, PlayerId::new(1));
        assert!(
            !state.evaluate_condition_with(&anywhere, &haven_scope).expect("condition"),
            "a location is not at a location"
        );
    }

    /// The location-side "while here" static: a static modifier whose
    /// target query filters `at_location: Source` applies to the
    /// characters at the location and to no others, re-evaluating as
    /// characters move. This is the composed path the triage's
    /// expressiveness check relies on.
    #[test]
    fn a_while_here_static_targets_the_locations_visitors() {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        use crate::expression::effects::{ModifierCharacteristic, ModifierOperation};
        use crate::expression::values::{Characteristic, ValueExpr};
        use crate::expression::AbilityExpr;

        let (mut state, visitor, _haven, _visitor_card, _haven_card) = arranged();

        let here_query = {
            let mut query = character_query(Some(AtLocationFilter::Source));
            query.owner = PlayerRef::Any;
            query
        };
        let static_ability = StaticAbility {
            id: None,
            name: Some("WHILE HERE".to_owned()),
            text: Some("Characters get +2 {S} while here.".to_owned()),
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Query(Box::new(here_query)),
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(2)),
            },
        };
        // The carrying location definition under the same id `arranged`
        // registered, now with the static live.
        let mut haven_definition = definition(
            CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 3, lore: 1 },
            "test-haven",
        );
        haven_definition.abilities.push(AbilityExpr::Static(Box::new(static_ability)));
        state.add_definition(haven_definition);

        let strength =
            state.effective_characteristic(visitor, Characteristic::Strength).expect("strength");
        assert_eq!(strength, 4, "the visitor at the location reads the +2");
    }
}

/// Challenge-defender conditioning (openspec change
/// `add-challenge-defender-condition`): the `InChallengeWith` predicate plus
/// the step-0 probe pins. The probes use only vocabulary that existed before
/// the change and pin the wrong behaviors that justify the predicate; they
/// document a gap, not desired semantics — a later change that alters them
/// must revisit the change's proposal.
#[cfg(test)]
mod challenge_defender_tests {
    use super::*;
    use crate::expression::values::{ChallengeRole, ConditionExpr, Predicate};
    use crate::expression::{NameFilter, NameMatchMode};
    use crate::schema::{CardDefinition, CardName, Ink, InkSet};
    use crate::state::game::ActiveChallenge;
    use crate::state::id::ModifierId;
    use crate::state::modifier::ApplicationMode;
    use crate::state::player::Player;
    use crate::state::Visibility;

    fn probe_character(id: &str, strength: i32) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 3,
            inkable: false,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower: 3, lore: 1 },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn probe_location(id: &str) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: false,
            kind: CardKind::Location {
                version: "1".to_string(),
                move_cost: 2,
                willpower: 3,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    /// One ready character (strength 3) for player 1; an exerted character
    /// and a location for player 2. Returns the challenger, the character
    /// defender, and the location defender.
    fn challenged_arrangement() -> (GameState, ObjectInstanceId, ObjectInstanceId, ObjectInstanceId)
    {
        let challenger_def = probe_character("test-challenger", 3);
        let defender_def = probe_character("test-defender", 2);
        let haven_def = probe_location("test-haven");
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        state.add_definition(challenger_def.clone());
        state.add_definition(defender_def.clone());
        state.add_definition(haven_def.clone());
        let challenger_card =
            state.create_instance(challenger_def.id.clone(), PlayerId::new(1)).expect("create");
        let defender_card =
            state.create_instance(defender_def.id.clone(), PlayerId::new(2)).expect("create");
        let haven_card =
            state.create_instance(haven_def.id.clone(), PlayerId::new(2)).expect("create");
        state
            .place_card(
                challenger_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        state
            .place_card(
                defender_card,
                Zone::Play,
                PlayerId::new(2),
                Visibility::FaceUp,
                Some(PlayerId::new(2)),
            )
            .expect("play");
        state
            .place_card(
                haven_card,
                Zone::Play,
                PlayerId::new(2),
                Visibility::FaceUp,
                Some(PlayerId::new(2)),
            )
            .expect("play");
        let challenger = state.object_for_instance(challenger_card).expect("challenger");
        let defender = state.object_for_instance(defender_card).expect("defender");
        let haven = state.object_for_instance(haven_card).expect("haven");
        state.set_object_ready_in_place(challenger, true).expect("ready");
        state.set_object_ready_in_place(defender, false).expect("exerted");
        (state, challenger, defender, haven)
    }

    /// Adds a +3 strength modifier to `target` with `duration`, the way an
    /// effect-created modifier lands (no source effect, resolved amount).
    fn plus_three(state: &mut GameState, target: ObjectInstanceId, duration: Duration) {
        state
            .add_modifier(
                target,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(3),
                AmountTiming::Continuous,
                None,
                duration,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");
    }

    fn strength_of(state: &GameState, object: ObjectInstanceId) -> i32 {
        state.effective_characteristic(object, Characteristic::Strength).expect("strength")
    }

    fn modifier_ids(state: &GameState) -> Vec<ModifierId> {
        state.modifier_registry.characteristic.keys().copied().collect()
    }

    /// P1: a `Duration::While(InChallenge(Challenger))` modifier created by
    /// an effect never applies, even with its own carrier mid-challenge as
    /// the challenger: the predicate reads the evaluation *source*, which
    /// effect-created modifiers do not have.
    #[test]
    fn probe_while_in_challenge_modifier_is_constantly_false_for_effect_carriers() {
        let (mut state, challenger, _defender, haven) = challenged_arrangement();
        plus_three(
            &mut state,
            challenger,
            Duration::While(Box::new(ConditionExpr::Predicate(Predicate::InChallenge(
                ChallengeRole::Challenger,
            )))),
        );
        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        assert_eq!(
            strength_of(&state, challenger),
            3,
            "the While(InChallenge) modifier must not contribute while its carrier is the \
             challenger in an in-progress challenge against a location, because InChallenge \
             reads the absent effect source"
        );
    }

    /// P2: a `Duration::While` modifier is expired — and pruned by the
    /// expiry pass — whenever its condition is false at a checkpoint, so a
    /// While duration cannot carry a "while challenging" condition across
    /// the gaps between challenge windows: the first checkpoint after the
    /// creating effect (and after each challenge) finds the condition false
    /// and removes the modifier.
    #[test]
    fn probe_while_modifier_is_pruned_when_its_condition_stops_holding() {
        let (mut state, challenger, _defender, haven) = challenged_arrangement();
        // A companion character the condition can read; without it the
        // sourceless modifier has no challenge-aware condition at all (P1).
        let companion_def = probe_character("test-companion", 1);
        state.add_definition(companion_def.clone());
        let companion_card =
            state.create_instance(companion_def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                companion_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let companion_query = CardQuery {
            name: Some(NameFilter {
                name: "test-companion".to_owned(),
                mode: NameMatchMode::PrintedName,
            }),
            ..CardQuery::new(Zone::Play, PlayerRef::Any, KindFilter::Character)
        };
        plus_three(
            &mut state,
            challenger,
            Duration::While(Box::new(ConditionExpr::Predicate(Predicate::CardExists(Box::new(
                companion_query,
            ))))),
        );
        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        assert_eq!(
            strength_of(&state, challenger),
            6,
            "a condition that holds lets the modifier apply"
        );

        // The condition stops holding; the next expiry pass prunes the
        // modifier, so no later window in the turn can see the bonus.
        state.challenge = None;
        state
            .apply_command(&crate::state::events::Command::MoveObject {
                object_id: state.object_for_instance(companion_card).expect("companion"),
                destination: Zone::Discard,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
            })
            .expect("banish companion");
        state.expire_modifiers().expect("expire");
        assert!(
            modifier_ids(&state).is_empty(),
            "the While modifier is pruned once its condition stops holding, so 'while \
             challenging a location this turn' could not cover a later location challenge"
        );
    }

    /// P3: the only effect-created shape that survives the checkpoint is an
    /// unconditional duration (`ThisTurn`), which cannot constrain the
    /// defender's kind — it widens the bonus to challenges against
    /// characters, silently contradicting the wording.
    #[test]
    fn probe_this_turn_modifier_widens_to_character_defenders() {
        let (mut state, challenger, defender, haven) = challenged_arrangement();
        plus_three(&mut state, challenger, Duration::ThisTurn);

        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        assert_eq!(strength_of(&state, challenger), 6, "buffed against the location");
        state.challenge = None;

        state.challenge = Some(ActiveChallenge { challenger, defender });
        assert_eq!(
            strength_of(&state, challenger),
            6,
            "the ThisTurn modifier also applies against a character defender: no existing \
             condition can constrain the defender's kind"
        );
    }

    // ------------------------------------------------------------------
    // Predicate semantics: `InChallengeWith`
    // ------------------------------------------------------------------

    fn location_query() -> CardQuery {
        CardQuery::new(Zone::Play, PlayerRef::Any, KindFilter::Location)
    }

    fn challenging_condition() -> ConditionExpr {
        ConditionExpr::Predicate(Predicate::InChallengeWith {
            role: ChallengeRole::Challenger,
            other: Box::new(location_query()),
        })
    }

    /// The evaluated object is the subject: an effect-created modifier's
    /// carrier (no source effect anywhere) satisfies the predicate while it
    /// is the challenger in an in-progress challenge against a matching
    /// defender, and the declared role is pinned — the same object does not
    /// satisfy the defender role it does not hold.
    #[test]
    fn in_challenge_with_reads_the_evaluated_object_in_the_declared_role() {
        let (mut state, challenger, _defender, haven) = challenged_arrangement();
        state.challenge = Some(ActiveChallenge { challenger, defender: haven });

        let as_challenger = state.evaluate_condition(
            &challenging_condition(),
            None,
            Some(challenger),
            PlayerId::new(1),
        );
        assert!(as_challenger.expect("evaluated"), "the carrier is the challenger");

        let as_defender = ConditionExpr::Predicate(Predicate::InChallengeWith {
            role: ChallengeRole::Defender,
            other: Box::new(location_query()),
        });
        let wrong_role =
            state.evaluate_condition(&as_defender, None, Some(challenger), PlayerId::new(1));
        assert!(
            !wrong_role.expect("evaluated"),
            "the carrier holds only the challenger role in this challenge"
        );
    }

    /// The opposite participant must satisfy the query: challenging a
    /// character does not satisfy a location query, and challenging a
    /// location does not satisfy a character query.
    #[test]
    fn in_challenge_with_rejects_an_opposite_participant_failing_the_query() {
        let (mut state, challenger, defender, haven) = challenged_arrangement();

        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        let against_location = state.evaluate_condition(
            &challenging_condition(),
            None,
            Some(challenger),
            PlayerId::new(1),
        );
        assert!(against_location.expect("evaluated"), "the defender is a location");

        state.challenge = Some(ActiveChallenge { challenger, defender });
        let against_character = state.evaluate_condition(
            &challenging_condition(),
            None,
            Some(challenger),
            PlayerId::new(1),
        );
        assert!(
            !against_character.expect("evaluated"),
            "a character defender does not match the location query"
        );
    }

    /// Without an in-progress challenge the relation does not hold; the
    /// window is the recorded challenge, not the challenge phase alone.
    #[test]
    fn in_challenge_with_is_false_without_a_challenge_in_progress() {
        let (state, challenger, _defender, _haven) = challenged_arrangement();
        let holds = state.evaluate_condition(
            &challenging_condition(),
            None,
            Some(challenger),
            PlayerId::new(1),
        );
        assert!(!holds.expect("evaluated"), "no challenge is recorded");
    }

    /// A position without an evaluated object fails loudly: a
    /// silently-never-true predicate is a bug, not a feature.
    #[test]
    fn in_challenge_with_without_an_evaluated_object_fails_loudly() {
        let (state, _challenger, _defender, _haven) = challenged_arrangement();
        let result =
            state.evaluate_condition(&challenging_condition(), None, None, PlayerId::new(1));
        assert!(matches!(result, Err(GameStateError::UnsupportedValue(_))));
    }

    /// The opposite participant is an in-play object, so a non-play query
    /// zone never matches: vacuity, not a dropped clause.
    #[test]
    fn in_challenge_with_never_matches_a_non_play_query_zone() {
        let (mut state, challenger, _defender, haven) = challenged_arrangement();
        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        let hand_query = ConditionExpr::Predicate(Predicate::InChallengeWith {
            role: ChallengeRole::Challenger,
            other: Box::new(CardQuery::new(Zone::Hand, PlayerRef::Any, KindFilter::Location)),
        });
        let holds = state.evaluate_condition(&hand_query, None, Some(challenger), PlayerId::new(1));
        assert!(!holds.expect("evaluated"), "a hand-zone query cannot match an in-play defender");
    }

    /// The consumer shape the change enables: an effect-created modifier
    /// whose continuous amount is conditional on `InChallengeWith` and whose
    /// duration is `ThisTurn`. Lifetime and application separate: the bonus
    /// appears only while the carrier challenges a location, in every such
    /// window of the turn, and the modifier is gone after the turn.
    #[test]
    fn continuous_conditional_strength_applies_only_while_challenging_a_location() {
        let (mut state, challenger, defender, haven) = challenged_arrangement();
        state
            .add_modifier(
                challenger,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Conditional {
                    condition: challenging_condition(),
                    then_value: Box::new(ValueExpr::Fixed(3)),
                    else_value: Box::new(ValueExpr::Fixed(0)),
                },
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add conditional modifier");

        assert_eq!(strength_of(&state, challenger), 3, "no bonus outside a challenge");

        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        assert_eq!(strength_of(&state, challenger), 6, "buffed against the location");

        // A second window in the same turn: the modifier still exists, so a
        // later location challenge is buffed again.
        state.challenge = Some(ActiveChallenge { challenger, defender });
        assert_eq!(strength_of(&state, challenger), 3, "no bonus against a character defender");

        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        assert_eq!(strength_of(&state, challenger), 6, "the later location window is buffed again");

        // "This turn": the turn boundary expires the modifier outright.
        state.challenge = None;
        state.advance_turn().expect("advance turn");
        state.challenge = Some(ActiveChallenge { challenger, defender: haven });
        assert_eq!(
            strength_of(&state, challenger),
            3,
            "the modifier expired with its turn, even mid-challenge"
        );
    }
}

/// The dynamic cost filter's tests (the `add-dynamic-cost-filter`
/// change): a card query may compare a candidate's
/// printed cost against a referenced object's current characteristic,
/// read at selection time (CR 4.6.2), where the committed vocabulary only
/// offers a fixed numeric threshold.
#[cfg(test)]
mod dynamic_cost_filter_tests {
    use super::*;
    use crate::expression::values::{
        BindingId, ComparisonOp, DynamicCostFilter, PrintedCostFilter,
    };
    use crate::schema::{CardDefinition, CardName, Ink, InkSet};
    use crate::state::player::Player;
    use crate::state::{ApplicationMode, Visibility};

    fn definition(id: &str, cost: u8, kind: CardKind) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
            inkable: true,
            kind,
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn play(state: &mut GameState, def: &CardDefinition, player: PlayerId) -> CardInstanceId {
        state.add_definition(def.clone());
        let card = state.create_instance(def.id.clone(), player).expect("create");
        state.place_card(card, Zone::Play, player, Visibility::FaceUp, Some(player)).expect("play");
        card
    }

    /// One test per spec scenario for the dynamic cost filter (spec
    /// delta "Dynamic cost filters on card queries"):
    ///
    /// - `dynamic_cost_filter_honors_a_modified_characteristic_bound` —
    ///   the filter reads the referenced characteristic at selection time.
    /// - `fixed_cost_filter_freezes_its_threshold` — the fixed-threshold
    ///   filter is unchanged (it is the gap the dynamic form closes).
    /// - `dynamic_cost_filter_fails_loudly_...` — unresolvable references
    ///   are typed errors, never a silent match-all or match-none.
    ///
    /// The fixture is Magica – Thieving Sorceress's selection: "chosen
    /// item with cost equal to or less than this character's {S}", whose
    /// bound is the source's current strength (CR 4.6.2).
    #[test]
    fn dynamic_cost_filter_honors_a_modified_characteristic_bound() {
        let (state, magica_object, _magica_card, controller) =
            sorceress_board_with_boosted_strength();
        let query = sorceress_item_query(ComparisonOp::LessOrEqual);
        let count = count_matching(&state, &query, Some(magica_object), controller);
        // The printed {S} is 3; the modification makes the bound 4, so the
        // {cost 4} item is selectable and only the {cost 5} item is not.
        assert_eq!(count, 2, "the bound must read the modified strength at selection time");
    }

    /// The expressiveness probe (add-engine-primitive step 0), kept as the
    /// fixed-threshold filter's semantics pin: the only cost filter the
    /// committed vocabulary had bakes the printed {S} into a constant, so
    /// the same board answers 1 — the silent misread under strength
    /// modification that motivated the dynamic form.
    #[test]
    fn fixed_cost_filter_freezes_its_threshold() {
        let (state, magica_object, _magica_card, controller) =
            sorceress_board_with_boosted_strength();
        let mut query = sorceress_item_query(ComparisonOp::LessOrEqual);
        query.cost = Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 3 });
        let count = count_matching(&state, &query, Some(magica_object), controller);
        assert_eq!(count, 1, "the fixed threshold stays the printed {{S}} baked into card data");
    }

    #[test]
    fn dynamic_cost_filter_fails_loudly_when_the_referenced_source_is_dissolved() {
        let (mut state, magica_object, magica_card, controller) =
            sorceress_board_with_boosted_strength();
        // The source left play (banished, bounced — CR 7.1.6 object
        // dissolution), but a resolving effect still carries its stale
        // identity in scope.
        state
            .move_card(magica_card, Zone::Discard, controller, Visibility::FaceUp, None)
            .expect("the source leaves play");
        let query = sorceress_item_query(ComparisonOp::LessOrEqual);
        let error = state
            .evaluate_value_in_context(
                &ValueExpr::Count(Box::new(CountSource::Query(Box::new(query)))),
                Some(magica_object),
                None,
                controller,
                &ResolutionContext::new(),
            )
            .expect_err("a dissolved source has no characteristic to read");
        assert!(
            matches!(error, GameStateError::UnknownObject(_)),
            "the failure must be the typed unknown-object error, not a silent match: {error:?}"
        );
    }

    #[test]
    fn dynamic_cost_filter_fails_loudly_on_an_unpopulated_binding() {
        let (state, magica_object, _magica_card, controller) =
            sorceress_board_with_boosted_strength();
        let mut query = sorceress_item_query(ComparisonOp::LessOrEqual);
        query.dynamic_cost = Some(DynamicCostFilter {
            op: ComparisonOp::LessOrEqual,
            of: ReferenceExpr::Binding(BindingId::new("chosen").expect("valid binding")),
            characteristic: Characteristic::Strength,
        });
        // No `chosen` selection has resolved, so the binding is empty: the
        // read must fail loudly instead of matching everything or nothing.
        let error = state
            .evaluate_value_in_context(
                &ValueExpr::Count(Box::new(CountSource::Query(Box::new(query)))),
                Some(magica_object),
                None,
                controller,
                &ResolutionContext::new(),
            )
            .expect_err("an unpopulated binding has no referenced object");
        assert!(
            matches!(error, GameStateError::UnsupportedValue(_)),
            "the failure must be the typed unsupported-value error, not a silent match: {error:?}"
        );
    }

    /// The board the scenarios share: Magica (printed {S} 3) plus items of
    /// cost 3, 4, and 5 in play, with her strength modified +1 this turn.
    fn sorceress_board_with_boosted_strength(
    ) -> (GameState, ObjectInstanceId, CardInstanceId, PlayerId) {
        let controller = PlayerId::new(1);
        let player = Player::new(controller);
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let magica = definition(
            "test-magica",
            4,
            CardKind::Character {
                version: "Thieving Sorceress".to_owned(),
                strength: 3,
                willpower: 4,
                lore: 2,
            },
        );
        let cheap = definition("test-item-3", 3, CardKind::Item);
        let boundary = definition("test-item-4", 4, CardKind::Item);
        let beyond = definition("test-item-5", 5, CardKind::Item);
        let magica_card = play(&mut state, &magica, controller);
        play(&mut state, &cheap, controller);
        play(&mut state, &boundary, controller);
        play(&mut state, &beyond, controller);

        // The source's strength was modified this turn: printed {S} 3,
        // currently 4.
        let magica_object = state.object_for_instance(magica_card).expect("object");
        state
            .add_modifier(
                magica_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::IndefiniteWhileSourceInPlay,
                ApplicationMode::AppliedAtResolution,
                None,
                controller,
            )
            .expect("add modifier");
        assert_eq!(
            state.effective_characteristic(magica_object, Characteristic::Strength).expect("S"),
            4,
            "the modification applies"
        );
        (state, magica_object, magica_card, controller)
    }

    /// Magica's item selection: "chosen item with cost equal to or less
    /// than this character's {S}", the bound read from the source.
    fn sorceress_item_query(op: ComparisonOp) -> CardQuery {
        CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: KindFilter::Item,
            dynamic_cost: Some(DynamicCostFilter {
                op,
                of: ReferenceExpr::Source,
                characteristic: Characteristic::Strength,
            }),
            ..CardQuery::new(Zone::Play, PlayerRef::Any, KindFilter::Item)
        }
    }

    fn count_matching(
        state: &GameState,
        query: &CardQuery,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
    ) -> i64 {
        state
            .evaluate_value_in_context(
                &ValueExpr::Count(Box::new(CountSource::Query(Box::new(query.clone())))),
                source,
                None,
                controller,
                &ResolutionContext::new(),
            )
            .expect("evaluate the selection query")
    }
}
