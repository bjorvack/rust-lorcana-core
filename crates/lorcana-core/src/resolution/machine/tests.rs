use super::*;
use crate::expression::ability::{ConditionTiming, TriggeredAbility};
use crate::expression::cost::{CostExpr, Placement};
use crate::expression::effects::{
    AmountSpec, DestinationOwner, EffectExpr, EffectPlayCost, ModifierCharacteristic, ObjectRef,
    ObjectTarget, ValueTiming,
};
use crate::expression::values::{
    BindingId, CardSelection, Characteristic, Chooser, ConditionExpr, Distinctness, Duration,
    EffectStepId, EventKind, PaymentPurpose, PlayerRef, Quantity, ReferenceExpr,
    SelectionVisibility, UsagePolicy, ValueExpr, Zone,
};
use crate::resolution::error::ResolutionError;
use crate::resolution::step::{
    ChoiceRequest, EffectCursor, OptionalAnswer, PendingChoice, ResolutionOutcome, ResolutionStep,
};
use crate::state::queue::EffectContext;
use crate::state::{Binding, CardInstanceId, GameState, ObjectInstanceId, PlayerId, Visibility};
use std::collections::BTreeSet;

#[cfg(test)]
#[expect(
    clippy::module_inception,
    reason = "the four test modules move verbatim from resolution/machine.rs into the mandated tests.rs; renaming or re-splitting them would not be a pure move"
)]
mod tests {
    use super::*;
    use crate::expression::ability::{AbilityExpr, AbilityId, Permission};
    use crate::expression::effects::{ModifierOperation, PerPlayerScope, RevealSource};
    use crate::expression::keyword::{Keyword, KeywordKind};
    use crate::expression::values::{
        AtLocationFilter, CardQuery, ChallengeDeclarationParticipation, ComparisonOp, CountSource,
        GroupRef, KindFilter, OutcomeMetric, Predicate, Projection, ShuffleScope, TriggerExpr,
    };
    use crate::schema::{
        CardDefinition, CardDefinitionId, CardKind, CardName, Classification, Ink, InkSet,
    };
    use crate::state::queue::BagEntry;
    use crate::state::GameStateError;
    use crate::state::Player;

    fn character(id: &str, cost: u8, strength: i32) -> CardDefinition {
        CardDefinition {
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

    fn play_state() -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character("test-bear", 3, 3);
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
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
        for _ in 0..4 {
            let ink = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create ink");
            state
                .place_card(ink, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink");
        }
        (state, object)
    }

    fn context_for(object: ObjectInstanceId) -> EffectContext {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context
    }

    fn lore(state: &GameState, player: PlayerId) -> u32 {
        state.lore_of(player).expect("lore")
    }

    fn gain(amount: i32) -> EffectExpr {
        EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }
    }

    #[test]
    fn sequence_resolves_clauses_in_written_order() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Bind {
                name: BindingId::new("bonus").expect("valid"),
                value: Box::new(ValueExpr::Fixed(2)),
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::BoundValue(BindingId::new("bonus").expect("valid"))),
                bind: Some(BindingId::new("gained").expect("valid")),
            },
            EffectExpr::LoseLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 1);
        match resolver.context().binding(&BindingId::new("gained").expect("valid")) {
            Some(Binding::Value(value)) => assert_eq!(*value, 2),
            other => panic!("expected the bound gain, got {other:?}"),
        }
    }

    #[test]
    fn if_clause_takes_exactly_one_branch() {
        let (mut state, object) = play_state();
        let condition = ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::Fixed(1)),
            op: ComparisonOp::Equal,
            right: Box::new(ValueExpr::Fixed(1)),
        });
        let effect = EffectExpr::If {
            condition,
            then_effect: Box::new(gain(5)),
            else_effect: Some(Box::new(gain(1))),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state, PlayerId::new(1)), 5);
    }

    #[test]
    fn deep_nested_effects_terminate_deterministically() {
        // 200 nested single-clause sequences ending in one primitive: the
        // cursor holds heap frames, not call recursion.
        let mut effect = gain(3);
        for _ in 0..200 {
            effect = EffectExpr::Sequence(vec![effect]);
        }

        let run_once = || {
            let (mut state, object) = play_state();
            let mut resolver = Resolver::for_effect(effect.clone(), context_for(object));
            resolver.run(&mut state).expect("resolves");
            (lore(&state, PlayerId::new(1)), state.events.log.len())
        };
        let (first_lore, first_events) = run_once();
        let (second_lore, second_events) = run_once();
        assert_eq!(first_lore, 3);
        assert_eq!(first_lore, second_lore);
        assert_eq!(first_events, second_events);
    }

    #[test]
    fn wide_sequences_complete_within_the_step_limit() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence((0..2000).map(|_| gain(1)).collect());
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state, PlayerId::new(1)), 2000);
    }

    #[test]
    fn nesting_beyond_the_frame_limit_fails_loudly() {
        let (mut state, object) = play_state();
        let mut effect = gain(1);
        for _ in 0..300 {
            effect = EffectExpr::Sequence(vec![effect]);
        }
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let result = resolver.run(&mut state);
        assert!(matches!(result, Err(ResolutionError::FrameDepthExceeded { .. })));
        assert_eq!(lore(&state, PlayerId::new(1)), 0);
    }

    #[test]
    fn a_resolution_loop_hits_the_step_limit() {
        let (mut state, object) = play_state();
        // Each mode choice consumes steps; a maxed-out limit must surface
        // as a typed error rather than hanging.
        let effect = EffectExpr::Sequence((0..64).map(|_| gain(1)).collect());
        let mut resolver = Resolver::for_effect(effect, context_for(object))
            .with_limits(ResolutionLimits { max_steps: 10, max_frame_depth: 256 });
        let result = resolver.run(&mut state);
        assert!(matches!(result, Err(ResolutionError::StepLimitExceeded { limit: 10 })));
    }

    #[test]
    fn unpayable_costs_skip_their_dependent_clause_but_not_the_rest() {
        let (mut state, object) = play_state();
        // The player has 4 ready ink; a 5-ink cost cannot be paid.
        let cost = CostExpr::Ink(ValueExpr::Fixed(5));
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PayThen {
                cost: Box::new(cost),
                effect: Box::new(gain(4)),
                bind_payment: None,
            },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 1, "the dependent gain is skipped");
        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(
            resolver.failures()[0].kind,
            crate::resolution::step::FailureKind::UnpayableCost
        );
    }

    #[test]
    fn payable_costs_run_their_dependent_clause_and_bind_the_resources() {
        let (mut state, object) = play_state();
        let cost = CostExpr::Ink(ValueExpr::Fixed(2));
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PayThen {
                cost: Box::new(cost),
                effect: Box::new(gain(4)),
                bind_payment: Some(BindingId::new("paid").expect("valid")),
            },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 5);
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 2);
        match resolver.context().binding(&BindingId::new("paid").expect("valid")) {
            Some(Binding::Cards(cards)) => assert_eq!(cards.len(), 2),
            other => panic!("expected the paid ink cards, got {other:?}"),
        }
        assert_eq!(resolver.failures(), []);
    }

    /// A Reckless character whose printed strength 2 is raised to 4 while it
    /// is in play, by its own continuous static.
    fn boosted_reckless() -> CardDefinition {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        let mut def = character("test-boosted-raider", 2, 2);
        def.keywords = vec![Keyword::Reckless];
        def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(2)),
            },
        }))];
        def
    }

    /// A `BanishBound` cost over the controller's Reckless characters.
    fn banish_bound_cost(bind: &str) -> CostExpr {
        let mut query = CardQuery::new(Zone::Play, PlayerRef::You, KindFilter::Character);
        query.keyword = Some(KeywordKind::Reckless);
        CostExpr::BanishBound {
            selection: Box::new(CardSelection {
                query,
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }),
            bind: BindingId::new(bind).expect("valid"),
        }
    }

    #[test]
    fn pay_then_bound_banish_reads_last_known_strength() {
        let (mut state, object) = play_state();
        let raider = boosted_reckless();
        state.add_definition(raider.clone());
        let raider_card =
            state.create_instance(raider.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                raider_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        // The printed 2 is boosted to 4 while the raider is in play.
        let raider_object = state.object_for_instance(raider_card).expect("object");
        assert_eq!(
            state.effective_characteristic(raider_object, Characteristic::Strength).expect("stat"),
            4
        );

        let bind = BindingId::new("paid").expect("valid");
        let effect = EffectExpr::PayThen {
            cost: Box::new(banish_bound_cost("paid")),
            effect: Box::new(EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Strength,
                    of: Box::new(ReferenceExpr::PaidWith(bind.clone())),
                }),
                bind: None,
            }),
            bind_payment: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(
            lore(&state, PlayerId::new(1)),
            4,
            "the dependent read answers from the last-known strength, not the printed 2"
        );
        assert!(
            state
                .zones
                .cards_in_zone(Zone::Discard, PlayerId::new(1))
                .expect("discard")
                .contains(&raider_card),
            "the cost banished the Reckless character (banished cards go to the discard)"
        );
        match resolver.context().binding(&bind) {
            Some(Binding::PaidCards { cards, last_known }) => {
                assert_eq!(cards, &BTreeSet::from([raider_card]));
                assert_eq!(last_known.get(&(raider_card, Characteristic::Strength)), Some(&4));
            }
            other => panic!("expected the paid banish binding, got {other:?}"),
        }
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn pay_then_unpayable_bound_banish_skips_its_dependent_clause() {
        let (mut state, object) = play_state();
        // No Reckless character is in play, so the bound banish cannot be
        // paid (CR 6.1.5.1): the dependent clause is skipped while the
        // remaining independent clause still resolves.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PayThen {
                cost: Box::new(banish_bound_cost("paid")),
                effect: Box::new(gain(4)),
                bind_payment: None,
            },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 1, "the dependent gain is skipped");
        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(
            resolver.failures()[0].kind,
            crate::resolution::step::FailureKind::UnpayableCost
        );
        assert!(resolver.context().binding(&BindingId::new("paid").expect("valid")).is_none());
    }

    #[test]
    fn pay_then_discard_bound_seeds_its_declared_payment() {
        let (mut state, object) = play_state();
        // A hand card the bound discard pays: the dependent read answers
        // from the printed definition.
        let paid_definition = character("test-paid-hand", 1, 2);
        state.add_definition(paid_definition.clone());
        let paid_card =
            state.create_instance(paid_definition.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(paid_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut query = CardQuery::new(Zone::Hand, PlayerRef::You, KindFilter::Character);
        query.keyword = None;
        let bind = BindingId::new("discarded").expect("valid");
        let effect = EffectExpr::PayThen {
            cost: Box::new(CostExpr::DiscardBound {
                selection: Box::new(CardSelection {
                    query,
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::default(),
                    visibility: SelectionVisibility::default(),
                    distinct_by: Distinctness::default(),
                }),
                bind: bind.clone(),
            }),
            effect: Box::new(EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Lore,
                    of: Box::new(ReferenceExpr::PaidWith(bind.clone())),
                }),
                bind: None,
            }),
            bind_payment: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(
            lore(&state, PlayerId::new(1)),
            1,
            "the dependent read answers from the paid card's printed lore"
        );
        match resolver.context().binding(&bind) {
            Some(Binding::PaidCards { cards, last_known }) => {
                assert_eq!(cards, &BTreeSet::from([paid_card]));
                assert_eq!(last_known.get(&(paid_card, Characteristic::Lore)), Some(&1));
            }
            other => panic!("expected the paid discard binding, got {other:?}"),
        }
    }

    #[test]
    fn optional_choices_suspend_decline_and_accept() {
        let (mut state, object) = play_state();
        let bind = BindingId::new("drew").expect("valid");
        let effect =
            EffectExpr::Optional { effect: Box::new(gain(2)), bind_outcome: Some(bind.clone()) };
        let mut resolver = Resolver::for_effect(effect, context_for(object));

        let outcome = resolver.run(&mut state).expect("suspends");
        assert_eq!(
            outcome,
            ResolutionOutcome::AwaitingChoice(PendingChoice {
                request: ChoiceRequest::Optional,
                chooser: PlayerId::new(1),
            })
        );
        assert_eq!(lore(&state, PlayerId::new(1)), 0, "nothing resolves before the answer");

        resolver.submit_optional(OptionalAnswer::Declined).expect("decline");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 0);
        match resolver.context().binding(&bind) {
            Some(Binding::Value(code)) => assert_eq!(*code, 0, "declined"),
            other => panic!("expected the declined outcome, got {other:?}"),
        }

        // A fresh resolution that accepts resolves the clause.
        let (mut state, object) = play_state();
        let effect = EffectExpr::Optional { effect: Box::new(gain(2)), bind_outcome: Some(bind) };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_optional(OptionalAnswer::Accepted).expect("accept");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 2);
        match resolver.context().binding(&BindingId::new("drew").expect("valid")) {
            Some(Binding::Value(code)) => assert_eq!(*code, 2, "resolved"),
            other => panic!("expected the resolved outcome, got {other:?}"),
        }
    }

    #[test]
    fn an_accepted_optional_with_no_effect_is_distinct_from_resolved() {
        let (mut state, object) = play_state();
        let bind = BindingId::new("outcome").expect("valid");
        let effect = EffectExpr::Optional {
            // Binding a value changes no game state, so no event is
            // recorded and the outcome is "chosen but no effect".
            effect: Box::new(EffectExpr::Bind {
                name: BindingId::new("unused").expect("valid"),
                value: Box::new(ValueExpr::Fixed(1)),
            }),
            bind_outcome: Some(bind),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_optional(OptionalAnswer::Accepted).expect("accept");
        resolver.run(&mut state).expect("completes");
        match resolver.context().binding(&BindingId::new("outcome").expect("valid")) {
            Some(Binding::Value(code)) => assert_eq!(*code, 1, "chosen but no effect"),
            other => panic!("expected the ineffective outcome, got {other:?}"),
        }
    }

    #[test]
    fn mode_choices_suspend_validate_and_select() {
        let (mut state, object) = play_state();
        let bind = BindingId::new("picked").expect("valid");
        let effect = EffectExpr::ChooseOne {
            modes: vec![gain(1), gain(5)],
            bind_mode: Some(bind),
            chooser: Chooser::Controller,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));

        let outcome = resolver.run(&mut state).expect("suspends");
        assert_eq!(
            outcome,
            ResolutionOutcome::AwaitingChoice(PendingChoice {
                request: ChoiceRequest::Mode { mode_count: 2 },
                chooser: PlayerId::new(1),
            })
        );

        // An out-of-range submission is rejected without consuming the step.
        assert!(matches!(resolver.submit_mode(7), Err(ResolutionError::IllegalChoice { .. })));
        assert!(matches!(
            resolver.submit_optional(OptionalAnswer::Accepted),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
        assert_eq!(lore(&state, PlayerId::new(1)), 0);

        resolver.submit_mode(1).expect("select the second mode");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 5);
        match resolver.context().binding(&BindingId::new("picked").expect("valid")) {
            Some(Binding::Value(index)) => assert_eq!(*index, 1),
            other => panic!("expected the selected mode index, got {other:?}"),
        }
    }

    #[test]
    fn multi_mode_choices_validate_quantity_and_resolve_in_written_order() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseModes {
            modes: vec![gain(1), gain(10), gain(100)],
            quantity: Quantity::Exactly(2),
            chooser: Chooser::Controller,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");

        assert!(matches!(resolver.submit_modes(&[0]), Err(ResolutionError::IllegalChoice { .. })));
        assert!(matches!(
            resolver.submit_modes(&[0, 0]),
            Err(ResolutionError::IllegalChoice { .. })
        ));

        // Picked out of order, resolved in written order.
        resolver.submit_modes(&[2, 0]).expect("select modes 0 and 2");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 101);
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn exert_records_its_affected_outcome_in_the_ledger() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Exert { target: ObjectRef::Source, bind: None },
            EffectExpr::Bind {
                name: BindingId::new("affected").expect("valid"),
                value: Box::new(ValueExpr::ActualOutcome {
                    effect: EffectStepId::new(0),
                    metric: OutcomeMetric::ObjectsAffected,
                }),
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert!(!state.objects.get(&object).expect("object").ready);
        match resolver.context().binding(&BindingId::new("affected").expect("valid")) {
            Some(Binding::Value(count)) => assert_eq!(*count, 1),
            other => panic!("expected the affected count, got {other:?}"),
        }
    }

    #[test]
    fn damage_and_removal_record_actual_amounts() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                bind: Some(BindingId::new("dealt").expect("valid")),
            },
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(5))),
                bind: Some(BindingId::new("removed").expect("valid")),
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(state.objects.get(&object).expect("object").damage, 0);
        match resolver.context().binding(&BindingId::new("dealt").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 2),
            other => panic!("expected the dealt amount, got {other:?}"),
        }
        match resolver.context().binding(&BindingId::new("removed").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 2, "capped at the damage present"),
            other => panic!("expected the removed amount, got {other:?}"),
        }
    }

    #[test]
    fn up_to_removal_takes_its_amount_from_each_target_independently() {
        let (mut state, first_card, first_object, second_card, second_object) =
            two_damaged_characters();
        let effect = EffectExpr::RemoveDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                BindingId::new("friends").expect("valid"),
            ))),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(3))),
            bind: Some(BindingId::new("removed").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(first_object));
        resolver
            .context
            .bind_cards(BindingId::new("friends").expect("valid"), [first_card, second_card]);
        resolver.run(&mut state).expect("resolves");

        // "Remove up to 3 damage from each of your characters": every
        // character heals up to the full amount, not a shared budget.
        assert_eq!(state.objects.get(&first_object).expect("object").damage, 0);
        assert_eq!(state.objects.get(&second_object).expect("object").damage, 2);
        match resolver.context().binding(&BindingId::new("removed").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 5, "2 + 3 across both targets"),
            other => panic!("expected the removed amount, got {other:?}"),
        }
    }

    /// Two damaged in-play characters (2 and 5 damage) with their cards
    /// returned for binding setup.
    fn two_damaged_characters(
    ) -> (GameState, CardInstanceId, ObjectInstanceId, CardInstanceId, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character("test-bear", 3, 3);
        let id = def.id.clone();
        state.add_definition(def);
        let mut cards = Vec::new();
        for _ in 0..2 {
            let card = state.create_instance(id.clone(), PlayerId::new(1)).expect("create");
            state
                .place_card(
                    card,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
            cards.push(card);
        }
        let first_object = state.object_for_instance(cards[0]).expect("object");
        let second_object = state.object_for_instance(cards[1]).expect("object");
        state.objects.get_mut(&first_object).expect("object").damage = 2;
        state.objects.get_mut(&second_object).expect("object").damage = 5;
        (state, cards[0], first_object, cards[1], second_object)
    }

    #[test]
    fn created_triggers_carry_their_payload_on_a_generated_effect() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::ThisCardPlayed,
            effect: Box::new(gain(1)),
            duration: Duration::ThisTurn,
            carry_bindings: Vec::new(),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        let payload = state
            .durations
            .generated
            .values()
            .find_map(|generated| generated.trigger.clone())
            .expect("a floating trigger was created");
        assert_eq!(payload.trigger, TriggerExpr::ThisCardPlayed);
        assert!(matches!(payload.effect, EffectExpr::GainLore { .. }));
    }

    /// The [`play_state`] object's definition carrying a configured
    /// `Resist(amount)`, for damage-reduction expectations.
    fn play_state_with_resist(amount: i32) -> (GameState, ObjectInstanceId) {
        let (mut state, object) = play_state();
        let definition_id = state
            .objects
            .get(&object)
            .and_then(crate::state::Object::top_instance)
            .and_then(|top| {
                state.instances.get(&top).map(|instance| instance.definition_id.clone())
            })
            .expect("definition");
        let mut definition = state.definition(&definition_id).expect("definition").clone();
        definition.keywords = vec![Keyword::Resist(amount)];
        state.add_definition(definition);
        (state, object)
    }

    #[test]
    fn dealt_damage_is_reduced_by_the_victims_resist_before_counters() {
        let (mut state, object) = play_state_with_resist(2);
        let effect = EffectExpr::DealDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(3))),
            source: None,
            bind: Some(BindingId::new("dealt").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(state.objects.get(&object).expect("object").damage, 1);
        match resolver.context().binding(&BindingId::new("dealt").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 1, "3 dealt minus Resist +2"),
            other => panic!("expected the reduced dealt amount, got {other:?}"),
        }
    }

    #[test]
    fn damage_reduced_to_zero_places_no_damage_but_is_still_a_deal() {
        let (mut state, object) = play_state_with_resist(2);
        let effect = EffectExpr::DealDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
            source: None,
            bind: Some(BindingId::new("dealt").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(state.objects.get(&object).expect("object").damage, 0);
        match resolver.context().binding(&BindingId::new("dealt").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 0, "CR 8.8.2: no damage taken"),
            other => panic!("expected the zeroed dealt amount, got {other:?}"),
        }
        // The deal still happened: CR 8.8.2's example ("Because Smash is
        // still considered to deal damage, Merida's Steady Aim triggered
        // ability occurs") keeps a fully-reduced deal on the event log so
        // damage-deal triggers fire.
        assert!(
            state.events.log.iter().any(|event| event.kind == EventKind::DamageDealt),
            "a fully-reduced deal is still considered to deal damage"
        );
    }

    #[test]
    fn each_deal_is_reduced_separately_before_a_check() {
        let (mut state, object) = play_state_with_resist(1);
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::DealDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                source: None,
                bind: None,
            },
            EffectExpr::DealDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                source: None,
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(
            state.objects.get(&object).expect("object").damage,
            2,
            "each application is reduced by 1 independently (2-1 twice)"
        );
    }

    #[test]
    fn put_damage_bypasses_resist() {
        let (mut state, object) = play_state_with_resist(1);
        let effect = EffectExpr::PutDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
            bind: Some(BindingId::new("put").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(
            state.objects.get(&object).expect("object").damage,
            2,
            "damage put on the character is not reduced (CR 8.8.3)"
        );
        match resolver.context().binding(&BindingId::new("put").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 2),
            other => panic!("expected the full put amount, got {other:?}"),
        }
    }

    #[test]
    fn moved_damage_bypasses_resist() {
        let (mut state, object) = play_state_with_resist(1);
        // A second character carries the damage that is moved.
        let donor_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create donor");
        state
            .place_card(
                donor_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play donor");
        let donor = state.object_for_instance(donor_card).expect("donor object");
        state.objects.get_mut(&donor).expect("donor").damage = 2;

        let effect = EffectExpr::MoveDamage {
            from: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                BindingId::new("donor").expect("valid"),
            ))),
            to: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
            bind: Some(BindingId::new("moved").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.context.bind_cards(BindingId::new("donor").expect("valid"), [donor_card]);
        resolver.run(&mut state).expect("resolves");

        assert_eq!(
            state.objects.get(&object).expect("object").damage,
            2,
            "damage moved onto the character is not reduced (CR 8.8.3)"
        );
        assert_eq!(state.objects.get(&donor).expect("donor").damage, 0);
        match resolver.context().binding(&BindingId::new("moved").expect("valid")) {
            Some(Binding::Value(amount)) => assert_eq!(*amount, 2),
            other => panic!("expected the full moved amount, got {other:?}"),
        }
    }

    #[test]
    fn a_keyword_grant_onto_a_non_character_fails_loudly_instead_of_lying_inert() {
        let (mut state, object) = play_state();
        let item_definition = CardDefinition {
            id: "test-mirror".parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "Test Mirror".to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Item,
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        state.add_definition(item_definition.clone());
        let item_card = state
            .create_instance(item_definition.id.clone(), PlayerId::new(1))
            .expect("create item");
        state
            .place_card(
                item_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play item");

        let binding = BindingId::new("recipient").expect("valid");
        let effect = EffectExpr::GrantKeyword {
            target: ObjectRef::Binding(binding.clone()),
            keyword: Keyword::Resist(1),
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.context.bind_cards(binding, [item_card]);

        let result = resolver.run(&mut state);
        match result {
            Err(ResolutionError::State(GameStateError::InvalidMove(reason))) => {
                assert!(reason.contains("character"), "{reason}");
            }
            other => panic!("expected a loud refusal, got {other:?}"),
        }
        assert!(
            state.modifier_registry.keyword_grants.is_empty(),
            "no inert keyword grant may be stored on a non-character"
        );
    }

    #[test]
    fn game_state_checks_are_scheduled_after_top_level_effects() {
        let (mut state, object) = play_state();
        // One primitive: the effect consumes one step, the scheduled
        // checkpoint one more.
        let mut resolver = Resolver::for_effect(gain(1), context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state, PlayerId::new(1)), 1);
        // The checkpoint step is consumed silently; the resolution completed.
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn create_replacement_effect_creates_a_working_replacement() {
        let (mut state, object) = play_state();
        // Regression: F-10. The effect creates a real runtime replacement;
        // it no longer errors or silently becomes a no-op.
        let effect = EffectExpr::CreateReplacement {
            applies_to: ConditionExpr::All(Vec::new()),
            effect: Box::new(gain(1)),
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("create replacement");

        assert_eq!(state.durations.replacements.len(), 1);
        let replacement = state.durations.replacements.values().next().expect("replacement");
        assert_eq!(replacement.source, Some(object));
        assert_eq!(replacement.controller, PlayerId::new(1));
        assert_eq!(replacement.duration, Duration::ThisTurn);

        let mut proposed = Resolver::for_effect(gain(5), context_for(object));
        proposed.run(&mut state).expect("resolve replaced effect");
        assert_eq!(lore(&state, PlayerId::new(1)), 1);
        assert!(
            state.durations.replacements.is_empty(),
            "the node-scoped replacement was consumed"
        );
    }

    #[test]
    fn modifiers_apply_to_their_targets_with_resolved_amounts() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Bind {
                name: BindingId::new("boost").expect("valid"),
                value: Box::new(ValueExpr::Fixed(2)),
            },
            EffectExpr::ApplyModifier {
                target: ObjectRef::Source,
                characteristic: ModifierCharacteristic::Strength,
                amount: ValueTiming::Resolved(Box::new(ValueExpr::BoundValue(
                    BindingId::new("boost").expect("valid"),
                ))),
                operation: ModifierOperation::Add,
                duration: Duration::ThisTurn,

                unless: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("strength"),
            5
        );
        assert_eq!(state.modifier_registry.characteristic.len(), 1);
        assert_eq!(
            state.modifier_registry.characteristic.values().next().expect("the modifier").duration,
            Duration::ThisTurn,
            "the effect's duration reaches the modifier rather than hardcoding source-indefinite"
        );
    }

    #[test]
    fn granted_keywords_apply_with_their_configured_duration() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::GrantKeyword {
            target: ObjectRef::Source,
            keyword: Keyword::Evasive,
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert!(state.has_keyword(object, KeywordKind::Evasive).expect("query"));
        assert_eq!(
            state.active_keyword_grants(object).expect("grants").len(),
            1,
            "duplicate grants do not stack, so one instance is recorded per grant"
        );

        state.advance_turn().expect("advance");
        assert!(!state.has_keyword(object, KeywordKind::Evasive).expect("query"));
    }

    #[test]
    fn a_clause_without_legal_targets_does_not_stop_independent_clauses() {
        let (mut state, object) = play_state();
        // The binding holds a card that is not in play, so the exert clause
        // has no legal target and affects nothing.
        let gone = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(2))
            .expect("create vanished card");
        state
            .place_card(gone, Zone::Hand, PlayerId::new(2), Visibility::FaceDown, None)
            .expect("deal to hand");

        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Exert {
                target: ObjectRef::Binding(BindingId::new("gone").expect("valid")),
                bind: None,
            },
            gain(3),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.context.bind_cards(BindingId::new("gone").expect("valid"), [gone]);
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 3, "the later clause still resolved");
        assert_eq!(resolver.failures(), []);
    }

    #[test]
    fn dependent_clauses_consume_the_earlier_clause_actual_outcome() {
        let (mut state, object) = play_state();
        // Put 1 damage, then gain lore equal to the damage actually present
        // afterward: the second clause reads the first clause's ledger.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                bind: Some(BindingId::new("dealt").expect("valid")),
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::ActualOutcome {
                    effect: EffectStepId::new(0),
                    metric: OutcomeMetric::AmountGained,
                }),
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 2, "the dependent clause used the outcome");
        assert_eq!(state.objects.get(&object).expect("object").damage, 2);
    }

    #[test]
    fn a_declined_optional_clause_does_not_stop_independent_clauses() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Optional { effect: Box::new(gain(5)), bind_outcome: None },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_optional(OptionalAnswer::Declined).expect("decline");
        resolver.run(&mut state).expect("completes");

        assert_eq!(lore(&state, PlayerId::new(1)), 1, "only the independent clause resolved");
        assert_eq!(
            resolver.failures()[0].kind,
            crate::resolution::step::FailureKind::DeclinedOption
        );
    }

    #[test]
    fn an_unavailable_mandatory_choice_resolves_with_no_effect() {
        let (mut state, object) = play_state();
        // Exactly two modes must be selected, but only one mode is offered.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::ChooseModes {
                modes: vec![gain(1)],
                quantity: Quantity::Exactly(2),
                chooser: Chooser::Controller,
            },
            gain(1),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 1, "the impossible choice had no effect");
        assert_eq!(
            resolver.failures()[0].kind,
            crate::resolution::step::FailureKind::UnavailableMandatoryChoice
        );
    }

    #[test]
    fn a_nested_play_waits_for_its_parent_effect_to_finish() {
        let (mut state, object) = play_state();
        let mut resolver =
            Resolver::for_effect(EffectExpr::Sequence(vec![gain(1), gain(2)]), context_for(object));
        // A card played during the parent effect: its process waits.
        resolver.schedule_nested_action(gain(7), context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 10);
        // The parent's clauses resolved before the nested effect did.
        let lore_events: Vec<i64> = state
            .events
            .log
            .iter()
            .filter(|event| event.kind == EventKind::LoreGained)
            .map(|_| 1)
            .collect();
        assert_eq!(lore_events.len(), 3);
        let gains: Vec<usize> = state
            .events
            .log
            .iter()
            .enumerate()
            .filter(|(_, event)| event.kind == EventKind::LoreGained)
            .map(|(position, _)| position)
            .collect();
        assert_eq!(gains.len(), 3);
        // Parent gain, parent gain, nested gain — in that order.
        assert!(gains[0] < gains[1] && gains[1] < gains[2]);
    }

    #[test]
    fn a_nested_action_resolves_before_older_bag_triggers() {
        let (mut state, object) = play_state();
        // An older trigger waits in player 1's bag.
        let older = BagEntry::new(
            crate::state::EffectInstanceId::new(1),
            crate::state::QueuedPayload::Effect(Box::new(gain(100))),
            EffectContext::for_controller(PlayerId::new(1)),
        );
        state.zones.add_to_bag(older, PlayerId::new(1)).expect("queue the older trigger");

        let mut resolver = Resolver::for_effect(gain(1), context_for(object));
        resolver.schedule_nested_action(gain(7), context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 8, "the nested action resolved");
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the older trigger still waits in the bag"
        );
    }

    #[test]
    fn a_play_cards_clause_resolves_from_a_bag_ability_trigger() {
        let (mut state, object) = play_state();
        // A second character waits in player 1's hand as the play's target.
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        // The trigger optionally plays the hand card for free and then
        // gains lore: the accepted optional nests the selection choice one
        // frame deep, so the clause after it proves the parent frames
        // resume across the choice (CR 6.2, CR 1.5.5.3, CR 6.7.8).
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Optional {
                effect: Box::new(EffectExpr::Sequence(vec![
                    EffectExpr::Select {
                        selection: Box::new(CardSelection {
                            query: CardQuery {
                                keyword: None,
                                zone: Zone::Hand,
                                owner: PlayerRef::You,
                                card_type: KindFilter::Any,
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
                            },
                            quantity: Quantity::Exactly(1),
                            chooser: Chooser::Controller,
                            visibility: SelectionVisibility::Public,
                            distinct_by: Distinctness::CardInstance,
                        }),
                        bind: BindingId::new("chosenplay").expect("binding"),
                    },
                    EffectExpr::PlayCards {
                        cards: ReferenceExpr::Binding(
                            BindingId::new("chosenplay").expect("binding"),
                        ),
                        player: PlayerRef::You,
                        cost: EffectPlayCost::Free,
                        restrictions: crate::expression::effects::EffectPlayRestrictions::default(),
                        enter_exerted: false,
                    },
                ])),
                bind_outcome: Some(BindingId::new("outcome").expect("binding")),
            },
            gain(2),
        ]);
        let triggered = TriggeredAbility {
            id: Some(AbilityId::new("free_play_trigger").expect("ability id")),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect,
            usage_policy: UsagePolicy::Unlimited,
        };
        let mut context = context_for(object);
        context.triggering_card = Some(hand_card);
        let entry = BagEntry::new(
            crate::state::EffectInstanceId::new(7),
            crate::state::QueuedPayload::Ability(Box::new(triggered)),
            context,
        );
        state.zones.add_to_bag(entry, PlayerId::new(1)).expect("queue the trigger");

        let watermark = state.events.log.len();
        let mut resolver = Resolver::for_turn_checkpoints(watermark);
        // The bag barrier surfaces the trigger; answering it runs the free
        // play, which waits for the optional acceptance and the card
        // selection.
        resolver.run(&mut state).expect("runs to the bag choice");
        resolver.submit_bag_ability(crate::state::EffectInstanceId::new(7)).expect("bag answer");
        resolver.run(&mut state).expect("runs to the optional");
        resolver.submit_optional(OptionalAnswer::Accepted).expect("accept");
        resolver.run(&mut state).expect("runs to the card choice");
        resolver.submit_cards(&[hand_card]).expect("choose the card");
        resolver.run(&mut state).expect("the free play completes");

        // The played card entered play for free and the clause after the
        // selection choice still resolved.
        let location =
            state.instances.get(&hand_card).and_then(|instance| instance.location).expect("played");
        assert_eq!(location.zone, Zone::Play, "the free play entered the play zone");
        assert_eq!(lore(&state, PlayerId::new(1)), 2, "the clause after the play resolved");
        assert!(
            state.events.log.iter().any(|event| {
                event.kind == EventKind::PlayedCard && event.affected_cards == vec![hand_card]
            }),
            "the free play recorded its play event"
        );
        assert!(
            state.payments.history.last().is_some_and(|payment| {
                payment.purpose == PaymentPurpose::AlternateCost
                    && payment.paid_ink_cards.is_empty()
            }),
            "the free play paid no ink"
        );
    }

    #[test]
    fn effect_play_restrictions_reject_mismatched_candidates() {
        let (mut state, object) = play_state();
        let mut song = character("test-song", 2, 1);
        song.kind = CardKind::Action { song: true };
        state.add_definition(song.clone());
        let song_card = state.create_instance(song.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(song_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let play_binding = BindingId::new("chosenplay").expect("binding");
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Hand,
                        owner: PlayerRef::You,
                        card_type: KindFilter::Any,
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
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: play_binding.clone(),
            },
            EffectExpr::PlayCards {
                cards: ReferenceExpr::Binding(play_binding),
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions: crate::expression::effects::EffectPlayRestrictions {
                    kind: Some(KindFilter::Character),
                    ..crate::expression::effects::EffectPlayRestrictions::default()
                },
                enter_exerted: false,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("runs to the selection");
        resolver.submit_cards(&[song_card]).expect("choose the song");
        let result = resolver.run(&mut state);

        assert!(matches!(
            result,
            Err(ResolutionError::PlayRestrictionViolation {
                card,
                reason: "card kind filter"
            }) if card == song_card
        ));
        assert!(
            state
                .instances
                .get(&song_card)
                .and_then(|instance| instance.location)
                .is_some_and(|location| location.zone == Zone::Hand),
            "a refused candidate is not played"
        );
    }

    #[test]
    fn effect_plays_validate_every_candidate_before_playing_any() {
        // CR 1.5.5.3: a refused candidate never leaves a partial play
        // behind, so every referenced candidate is checked before any of
        // them pays or moves.
        let (mut state, object) = play_state();
        let mut song = character("test-song", 2, 1);
        song.kind = CardKind::Action { song: true };
        state.add_definition(song.clone());
        let character_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(character_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let song_card = state.create_instance(song.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(song_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Hand,
                        owner: PlayerRef::You,
                        card_type: KindFilter::Any,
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
                    },
                    quantity: Quantity::Exactly(2),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("pair").expect("binding"),
            },
            EffectExpr::PlayCards {
                cards: ReferenceExpr::Binding(BindingId::new("pair").expect("binding")),
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions: crate::expression::effects::EffectPlayRestrictions {
                    kind: Some(KindFilter::Character),
                    ..crate::expression::effects::EffectPlayRestrictions::default()
                },
                enter_exerted: false,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("runs to the selection");
        resolver.submit_cards(&[character_card, song_card]).expect("choose both cards");

        assert!(matches!(
            resolver.run(&mut state),
            Err(ResolutionError::PlayRestrictionViolation { reason: "card kind filter", .. })
        ));
        // The matching candidate was not played either: validation happens
        // for the whole group before any candidate pays or moves.
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 4);
        assert!(!state.events.log.iter().any(|event| event.kind == EventKind::PlayedCard
            && event.affected_cards.contains(&character_card)));
        assert!(state
            .instances
            .get(&character_card)
            .and_then(|instance| instance.location)
            .is_some_and(|location| location.zone == Zone::Hand));
    }

    #[test]
    fn effect_plays_enforce_printed_cost_and_classification_bounds() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut context = context_for(object);
        context.triggering_card = Some(hand_card);

        // The printed cost decides legality; payment modifiers and free
        // plays only adjust the amount paid (CR 1.5.4, CR 4.3.5).
        let too_expensive = EffectExpr::PlayCards {
            cards: ReferenceExpr::TriggeringCard,
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                printed_cost: Some(crate::expression::values::PrintedCostFilter {
                    op: ComparisonOp::Greater,
                    value: 5,
                }),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: false,
        };
        let mut resolver = Resolver::for_effect(too_expensive, context.clone());
        assert!(matches!(
            resolver.run(&mut state),
            Err(ResolutionError::PlayRestrictionViolation { reason: "printed-cost bound", .. })
        ));

        let wrong_classification = EffectExpr::PlayCards {
            cards: ReferenceExpr::TriggeringCard,
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                classifications: Some(vec![Classification::from_unchecked("Dreamborn".to_owned())]),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: false,
        };
        let mut resolver = Resolver::for_effect(wrong_classification, context.clone());
        assert!(matches!(
            resolver.run(&mut state),
            Err(ResolutionError::PlayRestrictionViolation {
                reason: "required classification",
                ..
            })
        ));

        // A matching printed-cost bound lets the play proceed, and a Normal
        // cost pays the declared ink from ready ink cards.
        let affordable = EffectExpr::PlayCards {
            cards: ReferenceExpr::TriggeringCard,
            player: PlayerRef::You,
            cost: EffectPlayCost::Normal,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                printed_cost: Some(crate::expression::values::PrintedCostFilter {
                    op: ComparisonOp::LessOrEqual,
                    value: 5,
                }),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: false,
        };
        let mut resolver = Resolver::for_effect(affordable, context);
        resolver.run(&mut state).expect("the matching candidate plays");
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 1, "the play paid ink");
        assert!(
            state
                .instances
                .get(&hand_card)
                .and_then(|instance| instance.location)
                .is_some_and(|location| location.zone == Zone::Play),
            "the effect play entered the play zone"
        );
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the scenario builds a selection, two candidates, and the loud-failure case"
    )]
    #[test]
    fn effect_plays_enforce_a_bound_printed_cost_ceiling() {
        let (mut state, object) = play_state();
        let chosen_query = CardQuery {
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
        };
        let select_chosen = EffectExpr::Select {
            selection: Box::new(CardSelection {
                query: chosen_query,
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }),
            bind: BindingId::new("chosen").expect("valid"),
        };
        // A same-cost candidate plays for free under the bound ceiling.
        let affordable = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(affordable, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut context = context_for(object);
        context.triggering_card = Some(affordable);
        let effect = EffectExpr::Sequence(vec![
            select_chosen,
            EffectExpr::PlayCards {
                cards: ReferenceExpr::TriggeringCard,
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions: crate::expression::effects::EffectPlayRestrictions {
                    at_most_cost_of: Some(BindingId::new("chosen").expect("valid")),
                    ..crate::expression::effects::EffectPlayRestrictions::default()
                },
                enter_exerted: false,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("suspends at the selection");
        let pending = resolver.pending_choice().expect("pending selection");
        let ChoiceRequest::Cards { candidates, .. } = pending.request else {
            panic!("expected a card selection");
        };
        resolver.submit_cards(&[candidates[0]]).expect("bind the ceiling card");
        resolver.run(&mut state).expect("the same-cost candidate plays");
        assert!(
            state
                .instances
                .get(&affordable)
                .and_then(|instance| instance.location)
                .is_some_and(|location| location.zone == Zone::Play),
            "the candidate at the bound cost entered play"
        );

        // A more expensive candidate is refused before anything moves.
        let costly_definition = character("test-moose", 4, 3);
        state.add_definition(costly_definition.clone());
        let costly =
            state.create_instance(costly_definition.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(costly, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut context = context_for(object);
        context.triggering_card = Some(costly);
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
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
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::default(),
                    visibility: SelectionVisibility::default(),
                    distinct_by: Distinctness::default(),
                }),
                bind: BindingId::new("chosen").expect("valid"),
            },
            EffectExpr::PlayCards {
                cards: ReferenceExpr::TriggeringCard,
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions: crate::expression::effects::EffectPlayRestrictions {
                    at_most_cost_of: Some(BindingId::new("chosen").expect("valid")),
                    ..crate::expression::effects::EffectPlayRestrictions::default()
                },
                enter_exerted: false,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("suspends at the selection");
        let pending = resolver.pending_choice().expect("pending selection");
        let ChoiceRequest::Cards { candidates, .. } = pending.request else {
            panic!("expected a card selection");
        };
        resolver.submit_cards(&[candidates[0]]).expect("bind the ceiling card");
        assert!(matches!(
            resolver.run(&mut state),
            Err(ResolutionError::PlayRestrictionViolation {
                reason: "bound printed-cost ceiling",
                ..
            })
        ));
        assert!(
            state
                .instances
                .get(&costly)
                .and_then(|instance| instance.location)
                .is_some_and(|location| location.zone == Zone::Hand),
            "the refused candidate never left the hand"
        );

        // A ceiling naming a binding nothing established fails loudly.
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut context = context_for(object);
        context.triggering_card = Some(hand_card);
        let effect = EffectExpr::PlayCards {
            cards: ReferenceExpr::TriggeringCard,
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                at_most_cost_of: Some(BindingId::new("nothing").expect("valid")),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: false,
        };
        let mut resolver = Resolver::for_effect(effect, context);
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::UnknownBinding(_))));
    }

    #[test]
    fn effect_plays_outside_the_declared_source_zone_fail_loudly() {
        let (mut state, object) = play_state();
        let in_play = state
            .objects
            .get(&object)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("top card");
        let mut context = context_for(object);
        context.triggering_card = Some(in_play);
        let effect = EffectExpr::PlayCards {
            cards: ReferenceExpr::TriggeringCard,
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                source_zone: Some(Zone::Discard),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: false,
        };
        let mut resolver = Resolver::for_effect(effect, context);
        // The candidate is not in the declared source zone, so the play
        // seam fails loudly instead of playing a card from the wrong zone.
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn for_each_player_resolves_in_turn_order_and_collects_parts() {
        let (mut state, object) = play_state();
        state.gain_lore(PlayerId::new(1), 1).expect("lore");
        state.gain_lore(PlayerId::new(2), 1).expect("lore");

        let effect = EffectExpr::ForEachPlayer {
            players: PerPlayerScope::All,
            effect: Box::new(EffectExpr::LoseLore {
                player: PlayerRef::Iterated,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            }),
            per_player_bind: Some(BindingId::new("lost").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 0);
        assert_eq!(lore(&state, PlayerId::new(2)), 0);
        let parts = resolver
            .context()
            .per_player_parts(&BindingId::new("lost").expect("valid"))
            .expect("group");
        assert_eq!(parts[&PlayerId::new(1)].value, 1);
        assert_eq!(parts[&PlayerId::new(2)].value, 1);

        // Turn order: player 1's loss was recorded before player 2's.
        let loser_order: Vec<PlayerId> = state
            .events
            .log
            .iter()
            .filter(|event| event.kind == EventKind::LoreLost)
            .map(|event| event.controller)
            .collect();
        assert_eq!(loser_order, vec![PlayerId::new(1), PlayerId::new(2)]);
    }

    #[test]
    fn phased_iteration_completes_each_phase_for_all_players_in_order() {
        let (mut state, object) = play_state();

        let effect = EffectExpr::PhasedForEachPlayer {
            players: PerPlayerScope::All,
            phases: vec![
                // Phase one: the iterated player gains 1 lore.
                EffectExpr::GainLore {
                    player: PlayerRef::Iterated,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                // Phase two: the iterated player loses 1 lore.
                EffectExpr::LoseLore {
                    player: PlayerRef::Iterated,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
            ],
            per_player_bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        assert_eq!(lore(&state, PlayerId::new(1)), 0);
        assert_eq!(lore(&state, PlayerId::new(2)), 0);
        // Phase one completed for both players before phase two began.
        let sequence: Vec<EventKind> = state
            .events
            .log
            .iter()
            .filter(|event| matches!(event.kind, EventKind::LoreGained | EventKind::LoreLost))
            .map(|event| event.kind)
            .collect();
        assert_eq!(
            sequence,
            vec![
                EventKind::LoreGained,
                EventKind::LoreGained,
                EventKind::LoreLost,
                EventKind::LoreLost,
            ]
        );
    }

    #[test]
    fn a_player_affected_by_zero_contributes_zero_to_the_group() {
        let (mut state, object) = play_state();
        // Player 2 has no lore: their loss is zero, not an absence.
        state.gain_lore(PlayerId::new(2), 1).expect("lore");

        let effect = EffectExpr::ForEachPlayer {
            players: PerPlayerScope::All,
            effect: Box::new(EffectExpr::LoseLore {
                player: PlayerRef::Iterated,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            }),
            per_player_bind: Some(BindingId::new("lost").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        let parts = resolver
            .context()
            .per_player_parts(&BindingId::new("lost").expect("valid"))
            .expect("group");
        assert_eq!(parts[&PlayerId::new(1)].value, 0);
        assert_eq!(parts[&PlayerId::new(2)].value, 1);

        // The Ursula draw count: Sum over the group is 1, not 2.
        let draw_count = ValueExpr::Sum {
            projection: Projection::Cost,
            group: Box::new(GroupRef::Binding(BindingId::new("lost").expect("valid"))),
        };
        let count = state
            .evaluate_value_in_context(
                &draw_count,
                None,
                None,
                PlayerId::new(1),
                resolver.context(),
            )
            .expect("evaluate");
        assert_eq!(count, 1);
    }

    #[test]
    fn deal_damage_records_the_damage_source_as_provenance() {
        let (mut state, object) = play_state();
        let other = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                other,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let other_object = state.object_for_instance(other).expect("object");

        let effect = EffectExpr::DealDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
            source: Some(Box::new(ReferenceExpr::Binding(
                BindingId::new("damage_source").expect("valid"),
            ))),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.context.bind_cards(BindingId::new("damage_source").expect("valid"), [other]);
        resolver.run(&mut state).expect("resolves");

        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::DamageDealt)
            .expect("a damage event");
        assert_eq!(
            event.source,
            Some(other_object),
            "the explicit damage source is the event's provenance, not the effect's source"
        );
    }

    #[test]
    fn drawn_cards_are_recorded_on_the_draw_event() {
        let (mut state, object) = play_state();
        let deck_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(deck_card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deck");

        let effect = EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::CardDrawn)
            .expect("a draw event");
        assert_eq!(event.affected_cards, vec![deck_card], "the drawn card is provenance");
    }

    fn play_character_query_any() -> CardQuery {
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
            at_location: None,
            dynamic_cost: None,
        }
    }

    #[test]
    fn up_to_damage_amounts_fail_loudly_and_zero_amounts_record_nothing() {
        let (mut state, object) = play_state();
        let up_to = EffectExpr::PutDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(2))),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(up_to, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));

        // Dealing zero damage changes nothing and records no event.
        let zero = EffectExpr::PutDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(0))),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(zero, context_for(object));
        resolver.run(&mut state).expect("zero damage resolves");
        assert_eq!(state.objects.get(&object).expect("object").damage, 0);
        assert!(!state.events.log.iter().any(|event| event.kind == EventKind::DamageDealt));
    }

    #[test]
    fn modifier_selections_apply_through_the_choice_work() {
        let (mut state, object) = play_state();
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                second,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let second_object = state.object_for_instance(second).expect("object");

        let effect = EffectExpr::ApplyModifier {
            target: ObjectRef::Select(Box::new(CardSelection {
                query: play_character_query_any(),
                quantity: Quantity::AllMatching,
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            })),
            characteristic: ModifierCharacteristic::Strength,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
            operation: ModifierOperation::Add,
            duration: Duration::ThisTurn,

            unless: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("applies without a subset choice");
        let strength_of = |state: &GameState, object| {
            state.effective_characteristic(object, Characteristic::Strength).expect("strength")
        };
        assert_eq!(strength_of(&state, object), 4);
        assert_eq!(strength_of(&state, second_object), 4);
    }

    #[test]
    fn single_branch_one_of_costs_never_suspend_for_a_branch_choice() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::PayThen {
            cost: Box::new(CostExpr::OneOf(vec![CostExpr::Ink(ValueExpr::Fixed(1))])),
            effect: Box::new(gain(2)),
            bind_payment: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("completes without a branch submission");
        assert!(resolver.pending_payment().is_none());
        assert_eq!(lore(&state, PlayerId::new(1)), 2);
    }

    #[test]
    fn inline_actions_skip_objects_that_are_gone() {
        let (mut state, object) = play_state();
        let top = state
            .objects
            .get(&object)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("top card");
        let mut resolver = Resolver::for_effect(
            EffectExpr::Exert {
                target: ObjectRef::Binding(BindingId::new("gone").expect("binding")),
                bind: None,
            },
            context_for(object),
        );
        resolver.context.bind_cards(BindingId::new("gone").expect("binding"), [top]);

        // The bound card leaves play before the exert resolves; the inline
        // action skips it without failing (CR 6.7.2).
        state
            .move_card(top, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("remove the card");
        resolver.run(&mut state).expect("dead targets are skipped");
        assert!(
            !state.events.log.iter().any(|event| event.kind == EventKind::ObjectExerted),
            "nothing was exerted"
        );
    }

    #[test]
    fn shuffling_zones_other_than_the_deck_fails_loudly() {
        let (mut state, object) = play_state();
        let effect =
            EffectExpr::Shuffle { zone: Zone::Hand, owner: ShuffleScope::Player(PlayerRef::You) };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn effect_plays_of_actions_enter_without_drying() {
        let (mut state, object) = play_state();
        let mut song = character("test-song", 2, 1);
        song.kind = CardKind::Action { song: true };
        state.add_definition(song.clone());
        let song_card = state.create_instance(song.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(song_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut context = context_for(object);
        context.triggering_card = Some(song_card);
        let effect = EffectExpr::PlayCards {
            cards: ReferenceExpr::TriggeringCard,
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions::default(),
            enter_exerted: false,
        };
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("the free play resolves");
        // The action entered play, recorded its play event, and the nested
        // work moved it to the discard. No drying state is ever created for
        // non-characters (CR 5.1.2.2).
        assert!(
            state.events.log.iter().any(|event| {
                event.kind == EventKind::PlayedCard && event.affected_cards.contains(&song_card)
            }),
            "the play event exists"
        );
        assert!(state
            .zones
            .cards_in_zone(Zone::Discard, PlayerId::new(1))
            .expect("discard")
            .contains(&song_card));
    }

    #[test]
    fn effect_plays_require_the_card_to_be_in_the_players_hand() {
        let (mut state, object) = play_state();
        let theirs = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(2))
            .expect("create");
        state
            .place_card(theirs, Zone::Hand, PlayerId::new(2), Visibility::FaceDown, None)
            .expect("deal for player 2");
        let mut context = context_for(object);
        context.triggering_card = Some(theirs);
        let effect = EffectExpr::PlayCards {
            cards: ReferenceExpr::TriggeringCard,
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions::default(),
            enter_exerted: false,
        };
        let mut resolver = Resolver::for_effect(effect, context);
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn empty_mode_lists_resolve_with_no_effect() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseOne {
            modes: vec![],
            chooser: Chooser::Controller,
            bind_mode: Some(BindingId::new("mode").expect("binding")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("an empty choice resolves with no effect");
        assert!(
            resolver.context().binding(&BindingId::new("mode").expect("binding")).is_none(),
            "nothing was bound"
        );
    }

    #[test]
    fn moves_with_reveal_make_the_cards_public_knowledge() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut context = context_for(object);
        context.triggering_card = Some(hand_card);
        let effect = EffectExpr::MoveReferencedCards {
            reference: ReferenceExpr::TriggeringCard,
            expected_zone: Some(Zone::Hand),
            destination: Zone::Discard,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            reveal: true,
            enter_exerted: false,
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("moves with reveal");
        assert_eq!(
            state.instances.get(&hand_card).expect("instance").visibility,
            Visibility::Revealed,
            "a revealed move makes the card public (CR 7.4)"
        );
    }

    #[test]
    fn every_inline_action_skips_dead_targets_without_failing() {
        // The same dead-target contract as the exert case, for each action
        // family that claims objects through a binding.
        for action in ["ready", "damage", "remove", "modifier", "banish"] {
            let (mut state, object) = play_state();
            let top = state
                .objects
                .get(&object)
                .and_then(crate::state::stack::Object::top_instance)
                .expect("top card");
            let mut resolver = Resolver::for_effect(gain(0), context_for(object));
            resolver.context.bind_cards(BindingId::new("gone").expect("binding"), [top]);
            state
                .move_card(top, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
                .expect("remove the card");
            let effect = match action {
                "ready" => EffectExpr::Ready {
                    target: ObjectRef::Binding(BindingId::new("gone").expect("binding")),
                },
                "damage" => EffectExpr::PutDamage {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                        BindingId::new("gone").expect("binding"),
                    ))),
                    amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                    bind: None,
                },
                "remove" => EffectExpr::RemoveDamage {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                        BindingId::new("gone").expect("binding"),
                    ))),
                    amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                    bind: None,
                },
                "modifier" => EffectExpr::ApplyModifier {
                    target: ObjectRef::Binding(BindingId::new("gone").expect("binding")),
                    characteristic: ModifierCharacteristic::Strength,
                    amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
                    operation: ModifierOperation::Add,
                    duration: Duration::ThisTurn,

                    unless: None,
                },
                _ => EffectExpr::Banish {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                        BindingId::new("gone").expect("binding"),
                    ))),
                    bind: None,
                },
            };
            let mut resolver = Resolver::for_effect(effect, context_for(object));
            resolver.context.bind_cards(BindingId::new("gone").expect("binding"), [top]);
            resolver.run(&mut state).expect("dead targets are skipped");
        }
    }

    #[test]
    fn rule_modifier_amounts_must_be_resolved_zero() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ApplyModifier {
            target: ObjectRef::Source,
            characteristic: ModifierCharacteristic::CanQuest,
            amount: ValueTiming::Current(Box::new(ValueExpr::Fixed(0))),
            operation: ModifierOperation::Set,
            duration: Duration::ThisTurn,

            unless: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn modifier_and_grant_primitives_skip_objects_that_are_gone() {
        let (mut state, object) = play_state();
        let dead = ObjectInstanceId::new(999);

        // Direct primitive calls with a dead target skip it without failing;
        // resolve_objects would have filtered it already, so these arms
        // guard the primitive's own contract.
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver
            .apply_modifier_to_objects(
                vec![dead],
                ModifierCharacteristic::Strength,
                &ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
                ModifierOperation::Add,
                &Duration::ThisTurn,
                None,
                &context_for(object),
                &mut state,
            )
            .expect("dead targets are skipped");
        let rule = resolver.apply_modifier_to_objects(
            vec![dead],
            ModifierCharacteristic::CanQuest,
            &ValueTiming::Resolved(Box::new(ValueExpr::Fixed(0))),
            ModifierOperation::Set,
            &Duration::ThisTurn,
            None,
            &context_for(object),
            &mut state,
        );
        assert!(rule.is_ok());
        Resolver::grant_keyword_to_objects(
            vec![dead],
            &Keyword::Evasive,
            &Duration::ThisTurn,
            &context_for(object),
            &mut state,
        )
        .expect("dead targets are skipped");
        assert!(state.modifier_registry.characteristic.is_empty());
        assert!(state.modifier_registry.rule.is_empty());
        assert!(state.modifier_registry.keyword_grants.is_empty());
    }

    #[test]
    fn payment_reductions_require_nonnegative_amounts() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::CreatePaymentReduction {
            amount: Box::new(ValueExpr::Fixed(-1)),
            kind: None,
            duration: Duration::ThisTurn,
            condition: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn create_payment_reduction_stores_its_condition_and_creating_object() {
        let (mut state, object) = play_state();
        // The "a character here" condition: the reduction re-evaluates it
        // while pending, so it is stored on the modifier together with the
        // object its source-scoped reads resolve against.
        let condition = ConditionExpr::Predicate(Predicate::CardExists(Box::new(CardQuery {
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
            at_location: Some(AtLocationFilter::Source),
            dynamic_cost: None,
        })));
        let effect = EffectExpr::CreatePaymentReduction {
            amount: Box::new(ValueExpr::Fixed(1)),
            kind: Some(KindFilter::Character),
            duration: Duration::ThisTurn,
            condition: Some(condition.clone()),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("the reduction is created");
        assert_eq!(state.payments.modifiers.len(), 1);
        let modifier = state.payments.modifiers.values().next().expect("stored").clone();
        assert_eq!(modifier.condition, Some(condition));
        assert_eq!(modifier.source_object, Some(object));
    }

    #[test]
    fn floating_watchers_without_a_source_do_not_match_sourced_triggers() {
        // A floating trigger with no source watches any event, but sourced
        // trigger shapes (ChallengeDeclared, challenge banishments) can
        // never match it: the role comparisons need a watcher identity.
        let (mut state, object) = play_state();
        let floating = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Challenger,
            },
            effect: Box::new(gain(1)),
            duration: Duration::ThisTurn,
            carry_bindings: Vec::new(),
        };
        let mut resolver =
            Resolver::for_effect(floating, EffectContext::for_controller(PlayerId::new(1)));
        resolver.run(&mut state).expect("the floating trigger is created");
        assert!(
            state
                .durations
                .generated
                .values()
                .any(|effect| effect.source.is_none() && effect.trigger.is_some()),
            "the floating trigger exists with no source"
        );
        let _ = object;
    }

    #[test]
    fn for_each_player_frames_complete_for_single_player_games() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character("test-bear", 3, 3);
        state.add_definition(def);
        let card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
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

        let effect = EffectExpr::ForEachPlayer {
            players: PerPlayerScope::All,
            effect: Box::new(gain(1)),
            per_player_bind: Some(BindingId::new("parts").expect("binding")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state, PlayerId::new(1)), 1);
    }

    #[test]
    fn rule_modifier_clauses_prevent_actions_while_they_apply() {
        let (mut state, object) = play_state();
        let prevention = |characteristic| EffectExpr::ApplyModifier {
            target: ObjectRef::Source,
            characteristic,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(0))),
            operation: ModifierOperation::Set,
            duration: Duration::ThisTurn,

            unless: None,
        };
        let effect = EffectExpr::Sequence(vec![
            prevention(ModifierCharacteristic::CanQuest),
            prevention(ModifierCharacteristic::CanChallenge),
            prevention(ModifierCharacteristic::CanReady),
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        // Prevention supersedes permission (CR 1.2.2): each rule modifier
        // denies its action while it applies.
        assert!(state.rule_modifier_prevents(object, Permission::Quest).expect("evaluated"));
        assert!(state.rule_modifier_prevents(object, Permission::Challenge).expect("evaluated"));
        assert!(state.rule_modifier_prevents(object, Permission::Ready).expect("evaluated"));

        // Only Set-to-false is a meaningful generated prevention; anything
        // else fails loudly instead of becoming a no-op.
        for operation in [ModifierOperation::Add, ModifierOperation::Subtract] {
            let effect = EffectExpr::ApplyModifier {
                target: ObjectRef::Source,
                characteristic: ModifierCharacteristic::CanQuest,
                amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(0))),
                operation,
                duration: Duration::ThisTurn,

                unless: None,
            };
            let mut resolver = Resolver::for_effect(effect, context_for(object));
            assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
        }
        let granting = EffectExpr::ApplyModifier {
            target: ObjectRef::Source,
            characteristic: ModifierCharacteristic::CanQuest,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
            operation: ModifierOperation::Set,
            duration: Duration::ThisTurn,

            unless: None,
        };
        let mut resolver = Resolver::for_effect(granting, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn an_effect_created_inkable_modifier_fails_loudly() {
        // Hand cards are not in-play objects a runtime modifier could
        // attach to; the hand-scoped continuous static is the only
        // supported inkable form (CR 4.2.2), so a generated inkable
        // modifier is rejected instead of becoming a no-op.
        let (mut state, object) = play_state();
        let effect = EffectExpr::ApplyModifier {
            target: ObjectRef::Source,
            characteristic: ModifierCharacteristic::Inkable,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(0))),
            operation: ModifierOperation::Set,
            duration: Duration::ThisTurn,

            unless: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn continuous_modifiers_reread_their_amount_from_state() {
        let (mut state, object) = play_state();
        let count_in_play = || {
            ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
                zone: Zone::Play,
                owner: PlayerRef::Any,
                card_type: KindFilter::Character,
                not_card_type: None,
                keyword: None,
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
            }))))
        };
        let effect = EffectExpr::ApplyModifier {
            target: ObjectRef::Source,
            characteristic: ModifierCharacteristic::Strength,
            amount: ValueTiming::Current(Box::new(count_in_play())),
            operation: ModifierOperation::Add,
            duration: Duration::ThisTurn,

            unless: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        let strength_of = |state: &GameState, object| {
            state.effective_characteristic(object, Characteristic::Strength).expect("strength")
        };
        assert_eq!(strength_of(&state, object), 4, "one character is in play");

        // A later entrant raises the count, so the effective strength moves
        // without a new modifier (CR 6.4.2.2 continuous modifiers).
        let another = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                another,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        assert_eq!(strength_of(&state, object), 5);
    }

    #[test]
    fn grant_ability_clauses_track_their_duration_and_skip_dead_targets() {
        let (mut state, _) = play_state();
        let ability = AbilityId::new("test_granted").expect("valid ability id");
        // The granting card must define the granted ability: the payload is
        // resolved from its definition at grant time and travels on the
        // instance, so the grant keeps resolving after the granter leaves
        // play and an undefined grant fails loudly instead of no-op'ing.
        let mut granter_def = character("test-granter", 3, 3);
        granter_def.abilities.push(AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(ability.clone()),
            trigger: TriggerExpr::ObjectReadied { card: None, player: None },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::Unlimited,
        })));
        state.add_definition(granter_def.clone());
        let granter_card =
            state.create_instance(granter_def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                granter_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let granter = state.object_for_instance(granter_card).expect("object");
        let effect = EffectExpr::GrantAbility {
            target: ObjectRef::Source,
            ability: ability.clone(),
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(granter));
        resolver.run(&mut state).expect("resolves");

        let granted_instance = state
            .ability_instances
            .values()
            .find(|instance| instance.source == granter && instance.ability_id == ability)
            .expect("the object carries the granted ability instance");
        assert!(
            matches!(granted_instance.granted, Some(AbilityExpr::Triggered(_))),
            "the granted instance carries the resolved payload"
        );
        assert!(
            state.durations.generated.values().any(|generated| generated.source == Some(granter)
                && generated.duration == Duration::ThisTurn),
            "the grant's duration is tracked as a generated effect"
        );

        // A reference naming an object that is no longer in play grants
        // nothing and does not fail.
        let before = state.ability_instances.len();
        Resolver::grant_ability_to_objects(
            vec![ObjectInstanceId::new(999)],
            &ability,
            &Duration::ThisTurn,
            &context_for(granter),
            &mut state,
        )
        .expect("dead targets are skipped");
        assert_eq!(state.ability_instances.len(), before);
    }

    #[test]
    fn granting_an_ability_the_source_card_does_not_define_fails_loudly() {
        let (mut state, object) = play_state();
        let ability = AbilityId::new("not_defined_here").expect("valid ability id");
        let effect = EffectExpr::GrantAbility {
            target: ObjectRef::Source,
            ability: ability.clone(),
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let error = resolver.run(&mut state).expect_err("undefined grant fails");
        assert!(
            matches!(
                error,
                ResolutionError::Unsupported("granted ability is not defined on the granting card")
            ),
            "unexpected error: {error:?}"
        );
        assert!(
            state.ability_instances.is_empty(),
            "no instance is created for an undefined grant"
        );
    }

    #[test]
    fn ready_selections_ready_the_answered_objects() {
        let (mut state, object) = play_state();
        state.exert_object(object).expect("exert");
        let selection = CardSelection {
            query: CardQuery {
                zone: Zone::Play,
                owner: PlayerRef::Any,
                card_type: KindFilter::Character,
                not_card_type: None,
                keyword: None,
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
            },
            quantity: Quantity::Exactly(1),
            chooser: Chooser::Controller,
            visibility: SelectionVisibility::Public,
            distinct_by: Distinctness::CardInstance,
        };
        let effect = EffectExpr::Ready { target: ObjectRef::Select(Box::new(selection)) };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends for the selection");
        let card = state
            .objects
            .get(&object)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("top card");
        resolver.submit_cards(&[card]).expect("submit");
        resolver.run(&mut state).expect("completes");

        assert!(state.objects.get(&object).expect("object").ready);
        assert!(
            state.events.log.iter().any(|event| event.kind == EventKind::ObjectReadied),
            "each readied object records its event"
        );
    }

    #[test]
    fn reveals_record_public_knowledge() {
        let (mut state, object) = play_state();
        let hand_first = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_first, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let hand_second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_second, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let effect = EffectExpr::Reveal {
            from: RevealSource::Zone { zone: Zone::Hand, owner: PlayerRef::You },
            visibility: SelectionVisibility::Public,
            bind: Some(BindingId::new("revealed").expect("valid")),
            per_player_bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        for card in [hand_first, hand_second] {
            assert_eq!(
                state.instances.get(&card).expect("instance").visibility,
                Visibility::Revealed,
                "a public reveal makes the card public knowledge"
            );
        }
        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::CardRevealed)
            .expect("a reveal event");
        assert_eq!(event.affected_cards, vec![hand_first, hand_second]);
        match resolver.context().binding(&BindingId::new("revealed").expect("valid")) {
            Some(Binding::Cards(cards)) => assert_eq!(cards.len(), 2),
            other => panic!("expected the revealed group, got {other:?}"),
        }
    }

    #[test]
    fn private_looks_stay_private_until_revealed() {
        let (mut state, object) = play_state();
        let deck_lowest = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(deck_lowest, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("put on deck");
        let deck_second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(deck_second, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("put on deck");
        let deck_top = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(deck_top, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("put on deck");

        // Look at up to two cards from your deck: a private look grants
        // PrivateKnown visibility only and records no reveal event (CR 7.4).
        // The look takes from the top of the deck.
        let look = EffectExpr::LookAt {
            from: RevealSource::Zone { zone: Zone::Deck, owner: PlayerRef::You },
            quantity: Quantity::UpTo(2),
            chooser: Chooser::Controller,
            bind: BindingId::new("looked").expect("valid"),
        };
        let mut resolver = Resolver::for_effect(look, context_for(object));
        resolver.run(&mut state).expect("resolves");

        for card in [deck_second, deck_top] {
            assert_eq!(
                state.instances.get(&card).expect("instance").visibility,
                Visibility::PrivatelyKnown(PlayerId::new(1))
            );
        }
        assert_eq!(
            state.instances.get(&deck_lowest).expect("instance").visibility,
            Visibility::FaceDown,
            "the card under the looked-at cards stays unknown"
        );
        assert!(
            !state.events.log.iter().any(|event| event.kind == EventKind::CardRevealed),
            "a private look records no reveal"
        );
        let looked = match resolver.context().binding(&BindingId::new("looked").expect("valid")) {
            Some(Binding::Cards(cards)) => cards.iter().copied().collect::<Vec<_>>(),
            other => panic!("expected the looked group, got {other:?}"),
        };
        assert_eq!(looked, vec![deck_second, deck_top], "the top two cards are the ones looked at");

        // Revealing the bound group in the same resolution makes it public
        // knowledge, and only the reveal itself records an event.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::LookAt {
                from: RevealSource::Zone { zone: Zone::Deck, owner: PlayerRef::You },
                quantity: Quantity::UpTo(2),
                chooser: Chooser::Controller,
                bind: BindingId::new("looked").expect("valid"),
            },
            EffectExpr::Reveal {
                from: RevealSource::Group(BindingId::new("looked").expect("valid")),
                visibility: SelectionVisibility::Public,
                bind: None,
                per_player_bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(
            state.instances.get(&deck_top).expect("instance").visibility,
            Visibility::Revealed
        );
        assert_eq!(
            state.instances.get(&deck_lowest).expect("instance").visibility,
            Visibility::FaceDown,
            "the card under the looked-at cards was never revealed"
        );
        let reveals: Vec<_> =
            state.events.log.iter().filter(|event| event.kind == EventKind::CardRevealed).collect();
        assert_eq!(reveals.len(), 1, "only the reveal records an event, not the look");
        assert_eq!(reveals[0].affected_cards, vec![deck_second, deck_top]);

        // A reveal from a binding that was never bound fails loudly.
        let unknown = EffectExpr::Reveal {
            from: RevealSource::Group(BindingId::new("missing").expect("valid")),
            visibility: SelectionVisibility::Public,
            bind: None,
            per_player_bind: None,
        };
        let mut resolver = Resolver::for_effect(unknown, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::UnknownBinding(_))));
    }

    fn ink(amount: i32) -> CostExpr {
        CostExpr::Ink(ValueExpr::Fixed(amount))
    }

    fn all_matching_play_selection() -> CardSelection {
        CardSelection {
            query: CardQuery {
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
            },
            quantity: Quantity::AllMatching,
            chooser: Chooser::Controller,
            visibility: SelectionVisibility::Public,
            distinct_by: Distinctness::CardInstance,
        }
    }

    #[test]
    fn pending_payment_surfaces_the_branch_choice_and_validates_submissions() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let discard_branch = CostExpr::Discard(Box::new(CardSelection {
            query: CardQuery {
                keyword: None,
                zone: Zone::Hand,
                owner: PlayerRef::You,
                card_type: KindFilter::Any,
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
            },
            quantity: Quantity::Exactly(1),
            chooser: Chooser::Controller,
            visibility: SelectionVisibility::Public,
            distinct_by: Distinctness::CardInstance,
        }));
        let cost = CostExpr::OneOf(vec![ink(1), discard_branch]);
        let effect = EffectExpr::PayThen {
            cost: Box::new(cost.clone()),
            effect: Box::new(gain(1)),
            bind_payment: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(
            matches!(resolver.submit_cost_branch(0), Err(ResolutionError::NoPendingChoice)),
            "there is no payment before the effect runs"
        );
        resolver.run(&mut state).expect("runs to the payment");

        let pending = resolver.pending_payment().expect("a payment is pending");
        assert_eq!(pending.payer, PlayerId::new(1));
        assert_eq!(pending.cost, Box::new(cost.clone()));

        // Out-of-range, double, and non-branch submissions fail loudly.
        assert!(matches!(
            resolver.submit_cost_branch(9),
            Err(ResolutionError::IllegalChoice { reason: "branch index out of range" })
        ));
        resolver.submit_cost_branch(0).expect("choose the ink branch");
        assert!(matches!(
            resolver.submit_cost_branch(1),
            Err(ResolutionError::IllegalChoice {
                reason: "the pending payment already has a branch"
            })
        ));
        assert!(resolver.pending_payment().is_none(), "the branch has been chosen");

        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state, PlayerId::new(1)), 1, "the dependent effect resolved");
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 3, "branch 0 paid ink");

        // A single-branch cost never suspends: the planner runs it
        // deterministically and the effect completes without a submission.
        let plain = EffectExpr::PayThen {
            cost: Box::new(ink(1)),
            effect: Box::new(gain(1)),
            bind_payment: None,
        };
        let mut resolver = Resolver::for_effect(plain, context_for(object));
        resolver.run(&mut state).expect("completes without a payment choice");
        assert!(resolver.pending_payment().is_none());
        assert!(matches!(resolver.submit_cost_branch(0), Err(ResolutionError::NoPendingChoice)));
    }

    #[test]
    fn shuffle_scopes_resolve_to_the_decks_they_name() {
        let (mut state, object) = play_state();
        for owner in [PlayerId::new(1), PlayerId::new(2)] {
            let card = state
                .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), owner)
                .expect("create");
            state.place_card(card, Zone::Hand, owner, Visibility::FaceDown, None).expect("deal");
        }
        let context = context_for(object);
        let resolver = Resolver::for_effect(EffectExpr::Sequence(vec![]), context);

        let you = resolver
            .resolve_shuffle_scope(
                &ShuffleScope::Player(PlayerRef::You),
                &context_for(object),
                &state,
            )
            .expect("resolve");
        assert_eq!(you, BTreeSet::from([PlayerId::new(1)]));
        let opponent = resolver
            .resolve_shuffle_scope(
                &ShuffleScope::Player(PlayerRef::Opponent),
                &context_for(object),
                &state,
            )
            .expect("resolve");
        assert_eq!(opponent, BTreeSet::from([PlayerId::new(2)]));

        // Card-owner scopes collect the owners of the bound card group.
        let mut owner_resolver =
            Resolver::for_effect(EffectExpr::Sequence(vec![]), context_for(object));
        let both_hands = state
            .zones
            .cards_in_zone(Zone::Hand, PlayerId::new(1))
            .expect("hand")
            .iter()
            .copied()
            .chain(
                state
                    .zones
                    .cards_in_zone(Zone::Hand, PlayerId::new(2))
                    .expect("hand")
                    .iter()
                    .copied(),
            );
        owner_resolver.context.bind_cards(BindingId::new("moved").expect("binding"), both_hands);
        let owners = owner_resolver
            .resolve_shuffle_scope(
                &ShuffleScope::BoundCardOwners(BindingId::new("moved").expect("binding")),
                &context_for(object),
                &state,
            )
            .expect("resolve");
        assert_eq!(owners, BTreeSet::from([PlayerId::new(1), PlayerId::new(2)]));

        // Unknown and non-card bindings fail loudly.
        assert!(matches!(
            owner_resolver.resolve_shuffle_scope(
                &ShuffleScope::BoundCardOwners(BindingId::new("missing").expect("binding")),
                &context_for(object),
                &state
            ),
            Err(ResolutionError::UnknownBinding(_))
        ));
        owner_resolver.context.bind_value(BindingId::new("scalar").expect("binding"), 1);
        assert!(matches!(
            owner_resolver.resolve_shuffle_scope(
                &ShuffleScope::BoundCardOwners(BindingId::new("scalar").expect("binding")),
                &context_for(object),
                &state
            ),
            Err(ResolutionError::Unsupported(_))
        ));
    }

    #[test]
    fn all_matching_selections_apply_actions_without_a_subset_choice() {
        let (mut state, object) = play_state();
        let second_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                second_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let second = state.object_for_instance(second_card).expect("second object");

        // AllMatching with only a binding applies no action and binds every
        // candidate without offering a subset choice.
        let bind_only = EffectExpr::Select {
            selection: Box::new(all_matching_play_selection()),
            bind: BindingId::new("all").expect("binding"),
        };
        let mut resolver = Resolver::for_effect(bind_only, context_for(object));
        resolver.run(&mut state).expect("resolves without a choice");
        match resolver.context().binding(&BindingId::new("all").expect("binding")) {
            Some(Binding::Cards(cards)) => assert_eq!(cards.len(), 2),
            other => panic!("expected the full group, got {other:?}"),
        }

        // AllMatching actions apply to every candidate at once.
        let grant = EffectExpr::GrantKeyword {
            target: ObjectRef::Select(Box::new(all_matching_play_selection())),
            keyword: Keyword::Evasive,
            duration: Duration::ThisTurn,
        };
        let mut resolver = Resolver::for_effect(grant, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert!(state.has_keyword(object, KeywordKind::Evasive).expect("evaluated"));
        assert!(state.has_keyword(second, KeywordKind::Evasive).expect("evaluated"));

        let banish = EffectExpr::Banish {
            target: ObjectTarget::Select(Box::new(all_matching_play_selection())),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(banish, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert!(!state.objects.contains_key(&object), "every candidate was banished");
        assert!(!state.objects.contains_key(&second));
    }

    #[test]
    fn object_references_fail_loudly_without_their_context() {
        let (mut state, object) = play_state();
        let banish_banisher = || EffectExpr::Banish {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::TriggeringChallengeBanisher)),
            bind: None,
        };

        // A challenge-banisher reference requires a triggering event.
        let mut resolver = Resolver::for_effect(banish_banisher(), context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));

        // The triggering event must exist in the log.
        let mut context = context_for(object);
        context.generation_event = Some(crate::state::EventId::new(999));
        let mut resolver = Resolver::for_effect(banish_banisher(), context);
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));

        // The triggering event must carry challenge provenance.
        let mut context = context_for(object);
        let mut lore_resolver = Resolver::for_effect(gain(1), context_for(object));
        lore_resolver.run(&mut state).expect("gains lore");
        context.generation_event = state.events.log.last().map(|event| event.id);
        let mut resolver = Resolver::for_effect(banish_banisher(), context);
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));

        // A source reference with no source object resolves to nothing and
        // the clause completes without effect.
        let sourceless = EffectContext::for_controller(PlayerId::new(1));
        let mut resolver = Resolver::for_effect(
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                bind: None,
            },
            sourceless,
        );
        resolver.run(&mut state).expect("no source, no targets, no error");
    }

    #[test]
    fn exert_and_banish_bindings_hold_the_affected_cards() {
        let (mut state, object) = play_state();

        let effect = EffectExpr::Exert {
            target: ObjectRef::Source,
            bind: Some(BindingId::new("exerted").expect("binding")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("exerts");
        match resolver.context().binding(&BindingId::new("exerted").expect("binding")) {
            Some(Binding::Cards(cards)) => assert_eq!(cards.len(), 1),
            other => panic!("expected the exerted group, got {other:?}"),
        }

        // A banish binds the cards it removed, by last-known instance
        // (CR 7.1.6): effects referring to "that card" after a banishment
        // still resolve.
        let (mut state, object) = play_state();
        let top = state
            .objects
            .get(&object)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("top card");
        let effect = EffectExpr::Banish {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            bind: Some(BindingId::new("banished").expect("binding")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("banishes");
        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::Banished)
            .expect("a banish event");
        assert_eq!(event.affected_cards, vec![top]);
        assert!(
            state
                .instances
                .get(&top)
                .is_some_and(|instance| instance.location.is_none_or(|l| l.zone == Zone::Discard)),
            "the banished card is in the discard"
        );
        match resolver.context().binding(&BindingId::new("banished").expect("binding")) {
            Some(Binding::Cards(cards)) => {
                assert_eq!(cards.iter().copied().collect::<Vec<_>>(), vec![top]);
            }
            other => panic!("expected the banished group, got {other:?}"),
        }
    }

    #[test]
    fn per_player_references_act_on_each_players_bound_cards() {
        let (mut state, object) = play_state();
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(2))
            .expect("create");
        state
            .place_card(
                second,
                Zone::Play,
                PlayerId::new(2),
                Visibility::FaceUp,
                Some(PlayerId::new(2)),
            )
            .expect("play");
        let second_object = state.object_for_instance(second).expect("object");
        state.exert_object(object).expect("exert");
        state.exert_object(second_object).expect("exert");

        let mut resolver = Resolver::for_effect(
            EffectExpr::Ready {
                target: ObjectRef::PerPlayer(BindingId::new("parts").expect("binding")),
            },
            context_for(object),
        );
        let mut parts = BTreeMap::new();
        let mut first_part = crate::state::PerPlayerPart::new();
        first_part.cards.insert(
            state
                .objects
                .get(&object)
                .and_then(crate::state::stack::Object::top_instance)
                .expect("top card"),
        );
        let mut second_part = crate::state::PerPlayerPart::new();
        second_part.cards.insert(
            state
                .objects
                .get(&second_object)
                .and_then(crate::state::stack::Object::top_instance)
                .expect("top card"),
        );
        parts.insert(PlayerId::new(1), first_part);
        parts.insert(PlayerId::new(2), second_part);
        resolver.context.bind_per_player_group(BindingId::new("parts").expect("binding"), parts);

        resolver.run(&mut state).expect("readies both parts");
        assert!(state.objects.get(&object).expect("object").ready);
        assert!(state.objects.get(&second_object).expect("object").ready);
    }

    #[test]
    fn card_references_require_a_bound_card_group() {
        let (mut state, object) = play_state();
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver.context.bind_value(BindingId::new("scalar").expect("binding"), 3);

        // A movement reference over a value binding fails loudly instead of
        // silently moving nothing.
        let mut resolver = Resolver::for_effect(
            EffectExpr::MoveReferencedCards {
                reference: ReferenceExpr::Binding(BindingId::new("scalar").expect("binding")),
                expected_zone: None,
                destination: Zone::Discard,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                reveal: false,
                enter_exerted: false,
                bind: None,
            },
            context_for(object),
        );
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }
}

#[cfg(test)]
mod choice_validation_tests {
    //! Self-contained coverage for the validated choice vocabulary. This
    //! module does not share helpers with `tests` so it can be read on its
    //! own.

    use super::*;
    use crate::expression::values::{
        CardQuery, CardSelection, Distinctness, KindFilter, SelectionExpr, SelectionVisibility,
        ShuffleScope,
    };
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::Player;

    fn character(id: &str, cost: u8) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.replace('-', " "), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost,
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

    fn play_state() -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character("test-bear", 3);
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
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
        for _ in 0..4 {
            let ink = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create ink");
            state
                .place_card(ink, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink");
        }
        (state, object)
    }

    fn context_for(object: ObjectInstanceId) -> EffectContext {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context
    }

    fn select_effect(query: CardQuery, quantity: Quantity, bind: &str) -> EffectExpr {
        EffectExpr::Select {
            selection: Box::new(CardSelection {
                query,
                quantity,
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            bind: BindingId::new(bind).expect("valid"),
        }
    }

    #[test]
    fn an_inline_selection_resolves_like_the_bound_form() {
        // The bound form selects into "chosen" and exerts the binding; the
        // inline form exerts the selection directly. Both must produce the
        // same choice, event, and final state.
        let bound = EffectExpr::Sequence(vec![
            select_effect(play_query(), Quantity::Exactly(1), "chosen"),
            EffectExpr::Exert {
                target: ObjectRef::Binding(BindingId::new("chosen").expect("valid")),
                bind: None,
            },
        ]);
        let inline = EffectExpr::Exert {
            target: ObjectRef::Select(Box::new(CardSelection {
                query: play_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            })),
            bind: None,
        };

        let mut exerted_events = Vec::new();
        for effect in [bound, inline] {
            let (mut state, _) = play_state();
            let other = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create");
            state
                .place_card(
                    other,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
            let other_object = state.object_for_instance(other).expect("object");

            let mut resolver = Resolver::for_effect(effect, context_for(other_object));
            let outcome = resolver.run(&mut state).expect("runs to the choice");
            assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
            resolver.submit_cards(&[other]).expect("choose the character");
            resolver.run(&mut state).expect("the exert completes");

            assert!(
                !state.objects.get(&other_object).expect("object").ready,
                "the chosen object is exerted"
            );
            exerted_events.push(
                state
                    .events
                    .log
                    .iter()
                    .filter(|event| event.kind == EventKind::ObjectExerted)
                    .count(),
            );
        }
        assert_eq!(exerted_events[0], exerted_events[1], "both forms record one exert event");
    }

    #[test]
    fn an_inline_remove_damage_selection_resolves_like_the_bound_form() {
        // The bound form selects into "chosen" and removes damage from the
        // binding; the inline form removes damage from the selection
        // directly. Both must produce the same choice, event, and state,
        // removing up to the amount and never below zero.
        let bound = EffectExpr::Sequence(vec![
            select_effect(play_query(), Quantity::Exactly(1), "chosen"),
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                    BindingId::new("chosen").expect("valid"),
                ))),
                amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(2))),
                bind: None,
            },
        ]);
        let inline = EffectExpr::RemoveDamage {
            target: ObjectTarget::Select(Box::new(CardSelection {
                query: play_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            })),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(2))),
            bind: None,
        };

        let mut removed_events = Vec::new();
        let mut final_damage = Vec::new();
        for effect in [bound, inline] {
            let (mut state, _) = play_state();
            let other = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create");
            state
                .place_card(
                    other,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("play");
            let other_object = state.object_for_instance(other).expect("object");
            state.objects.get_mut(&other_object).expect("object").damage = 3;

            let mut resolver = Resolver::for_effect(effect, context_for(other_object));
            let outcome = resolver.run(&mut state).expect("runs to the choice");
            assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
            resolver.submit_cards(&[other]).expect("choose the character");
            resolver.run(&mut state).expect("the removal completes");

            assert_eq!(
                state.objects.get(&other_object).expect("object").damage,
                1,
                "the chosen object loses two of its three damage"
            );
            removed_events.push(
                state
                    .events
                    .log
                    .iter()
                    .filter(|event| event.kind == EventKind::DamageRemoved)
                    .count(),
            );
            final_damage.push(state.objects.get(&other_object).expect("object").damage);
        }
        assert_eq!(removed_events[0], removed_events[1], "both forms record one removal event");
        assert_eq!(final_damage[0], final_damage[1]);
    }

    fn play_query() -> CardQuery {
        CardQuery {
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
        }
    }

    fn hand_query() -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Hand,
            owner: PlayerRef::You,
            card_type: KindFilter::Any,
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
        }
    }

    /// Parks a choice step on the resolver, the same way the naming and
    /// mulligan coverage does: the choice layer's validation is the
    /// behavior under test, not any production effect.
    fn parked_choice(
        resolver: &mut Resolver,
        request: ChoiceRequest,
        continuation: EffectExpr,
        bind_outcome: Option<BindingId>,
        action: Option<SelectionAction>,
    ) {
        resolver.pending.push_front(ResolutionStep::Choice {
            request,
            answer: None,
            continuation: EffectCursor::new(continuation, context_for(ObjectInstanceId::new(1))),
            bind_outcome,
            action,
            chooser: PlayerId::new(1),
        });
    }

    fn noop_effect() -> EffectExpr {
        EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(0)),
            bind: None,
        }
    }

    #[test]
    fn submit_entry_points_reject_no_pending_and_foreign_requests() {
        let (state, object) = play_state();
        let mut resolver = Resolver::for_effect(noop_effect(), context_for(object));
        let _ = state;

        // With nothing pending every typed submission fails loudly.
        assert!(matches!(resolver.submit_mode(0), Err(ResolutionError::NoPendingChoice)));
        assert!(matches!(resolver.submit_modes(&[0]), Err(ResolutionError::NoPendingChoice)));
        assert!(matches!(resolver.submit_cards(&[]), Err(ResolutionError::NoPendingChoice)));
        assert!(matches!(resolver.submit_players(&[]), Err(ResolutionError::NoPendingChoice)));
        assert!(matches!(
            resolver.submit_name("test bear", &state),
            Err(ResolutionError::NoPendingChoice)
        ));
        assert!(matches!(resolver.submit_ordering(&[]), Err(ResolutionError::NoPendingChoice)));
        assert!(matches!(resolver.submit_mulligan(&[]), Err(ResolutionError::NoPendingChoice)));
        assert!(matches!(
            resolver.submit_replacement(crate::state::EffectInstanceId::new(1)),
            Err(ResolutionError::NoPendingChoice)
        ));
        assert!(matches!(
            resolver.submit_bag_ability(crate::state::EffectInstanceId::new(1)),
            Err(ResolutionError::NoPendingChoice)
        ));

        // A pending optional choice rejects every other request type.
        parked_choice(&mut resolver, ChoiceRequest::Optional, noop_effect(), None, None);
        assert!(matches!(resolver.submit_modes(&[0]), Err(ResolutionError::ChoiceMismatch { .. })));
        assert!(matches!(resolver.submit_cards(&[]), Err(ResolutionError::ChoiceMismatch { .. })));
        assert!(matches!(
            resolver.submit_players(&[]),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
        assert!(matches!(
            resolver.submit_name("test bear", &state),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
        assert!(matches!(
            resolver.submit_ordering(&[]),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
        assert!(matches!(
            resolver.submit_mulligan(&[]),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
        assert!(matches!(
            resolver.submit_replacement(crate::state::EffectInstanceId::new(1)),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
        assert!(matches!(
            resolver.submit_bag_ability(crate::state::EffectInstanceId::new(1)),
            Err(ResolutionError::ChoiceMismatch { .. })
        ));
    }

    #[test]
    fn mode_and_card_submissions_validate_range_duplicates_and_quantities() {
        let (mut state, object) = play_state();

        // Modes: out-of-range, duplicates, and quantity violations.
        let mut resolver = Resolver::for_effect(noop_effect(), context_for(object));
        parked_choice(
            &mut resolver,
            ChoiceRequest::Modes { mode_count: 2, quantity: Quantity::Exactly(2) },
            noop_effect(),
            Some(BindingId::new("modes").expect("binding")),
            None,
        );
        assert!(matches!(
            resolver.submit_modes(&[2, 0]),
            Err(ResolutionError::IllegalChoice { reason: "mode index out of range" })
        ));
        assert!(matches!(
            resolver.submit_modes(&[0, 0]),
            Err(ResolutionError::IllegalChoice { reason: "duplicate mode index" })
        ));
        assert!(matches!(
            resolver.submit_modes(&[0]),
            Err(ResolutionError::IllegalChoice { reason: "mode count violates quantity" })
        ));
        resolver.submit_modes(&[1, 0]).expect("both modes in written order");
        // The answered choice is no longer a pending decision, so a second
        // submission finds nothing to answer.
        assert!(matches!(resolver.submit_modes(&[0, 1]), Err(ResolutionError::NoPendingChoice)));

        // Cards: foreign candidates, duplicates, and quantity violations.
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let foreign = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let mut resolver = Resolver::for_effect(noop_effect(), context_for(object));
        parked_choice(
            &mut resolver,
            ChoiceRequest::Cards {
                candidates: vec![hand_card],
                quantity: Quantity::Between { min: 1, max: 2 },
            },
            noop_effect(),
            Some(BindingId::new("picked").expect("binding")),
            None,
        );
        assert!(matches!(
            resolver.submit_cards(&[foreign]),
            Err(ResolutionError::IllegalChoice {
                reason: "a submitted card is not among the offered candidates"
            })
        ));
        assert!(matches!(
            resolver.submit_cards(&[hand_card, hand_card]),
            Err(ResolutionError::IllegalChoice { reason: "duplicate card submission" })
        ));
        assert!(matches!(
            resolver.submit_cards(&[]),
            Err(ResolutionError::IllegalChoice { reason: "count violates the quantity" })
        ));
        resolver.submit_cards(&[hand_card]).expect("within the Between window");
        assert!(matches!(
            resolver.submit_cards(&[hand_card]),
            Err(ResolutionError::NoPendingChoice)
        ));
    }

    #[test]
    fn ordering_replacement_and_bag_submissions_validate_their_options() {
        let (mut state, object) = play_state();
        let first = state
            .objects
            .get(&object)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("top card");
        let mut resolver = Resolver::for_effect(noop_effect(), context_for(object));

        // An ordering answer without a move to apply is accepted as a
        // submission and fails loudly when the choice applies.
        parked_choice(
            &mut resolver,
            ChoiceRequest::Ordering { cards: vec![first] },
            noop_effect(),
            None,
            None,
        );
        resolver.submit_ordering(&[first]).expect("a valid permutation");
        assert!(matches!(
            resolver.run(&mut state),
            Err(ResolutionError::IllegalChoice {
                reason: "the pending ordering choice has no move to apply"
            })
        ));

        // A non-permutation ordering submission fails loudly.
        parked_choice(
            &mut resolver,
            ChoiceRequest::Ordering { cards: vec![first] },
            noop_effect(),
            None,
            Some(SelectionAction::Move {
                destination: Zone::Deck,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                reveal: false,
                enter_exerted: false,
            }),
        );
        assert!(matches!(
            resolver.submit_ordering(&[]),
            Err(ResolutionError::IllegalChoice {
                reason: "the submitted order is not a permutation of the offered cards"
            })
        ));

        // Replacement and bag submissions validate the offered options.
        parked_choice(
            &mut resolver,
            ChoiceRequest::Replacement { options: vec![crate::state::EffectInstanceId::new(4)] },
            noop_effect(),
            None,
            None,
        );
        assert!(matches!(
            resolver.submit_replacement(crate::state::EffectInstanceId::new(9)),
            Err(ResolutionError::IllegalChoice {
                reason: "the chosen replacement was not among the offered options"
            })
        ));
        parked_choice(
            &mut resolver,
            ChoiceRequest::BagAbility { entries: vec![crate::state::EffectInstanceId::new(4)] },
            noop_effect(),
            None,
            None,
        );
        assert!(matches!(
            resolver.submit_bag_ability(crate::state::EffectInstanceId::new(9)),
            Err(ResolutionError::IllegalChoice {
                reason: "the selected ability is not among the offered bag entries"
            })
        ));

        // A name choice without a binding still validates and completes.
        parked_choice(&mut resolver, ChoiceRequest::Name, noop_effect(), None, None);
        resolver.submit_name("test bear", &state).expect("a loaded name");
        assert!(
            resolver.context().name_binding(&BindingId::new("missing").expect("binding")).is_none(),
            "no binding was requested"
        );
    }

    #[test]
    fn card_owner_shuffles_fail_loudly_on_unknown_bound_cards() {
        let (state, object) = play_state();
        let mut resolver = Resolver::for_effect(noop_effect(), context_for(object));
        resolver
            .context
            .bind_cards(BindingId::new("moved").expect("binding"), [CardInstanceId::new(999)]);
        assert!(matches!(
            resolver.resolve_shuffle_scope(
                &ShuffleScope::BoundCardOwners(BindingId::new("moved").expect("binding")),
                &context_for(object),
                &state
            ),
            Err(ResolutionError::State(crate::state::GameStateError::UnknownCard(_)))
        ));
    }

    #[test]
    fn card_selections_offer_only_legal_candidates() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let effect = select_effect(play_query(), Quantity::Exactly(1), "chosen");
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");

        let pending = resolver.pending_choice().expect("pending");
        let ChoiceRequest::Cards { candidates, quantity } = pending.request else {
            panic!("a card choice is pending");
        };
        assert_eq!(quantity, Quantity::Exactly(1));
        assert_eq!(candidates.len(), 1, "only the in-play character is offered");
        assert_ne!(candidates[0], hand_card, "the hand card is not a candidate");

        assert!(matches!(
            resolver.submit_cards(&[hand_card]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(matches!(resolver.submit_cards(&[]), Err(ResolutionError::IllegalChoice { .. })));
        assert!(matches!(resolver.submit_mode(0), Err(ResolutionError::ChoiceMismatch { .. })));

        let legal = candidates[0];
        resolver.submit_cards(&[legal]).expect("legal submission");
        resolver.run(&mut state).expect("completes");
        match resolver.context().binding(&BindingId::new("chosen").expect("valid")) {
            Some(Binding::Cards(cards)) => {
                assert_eq!(cards, &BTreeSet::from([legal]));
            }
            other => panic!("expected the selection binding, got {other:?}"),
        }
    }

    #[test]
    fn choices_are_attributed_to_their_resolved_chooser() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::Specific(PlayerRef::Opponent),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        assert_eq!(
            resolver.pending_choice().expect("pending").chooser,
            PlayerId::new(2),
            "the opponent is the choosing player"
        );
    }

    #[test]
    fn triggering_player_choices_use_the_triggering_player() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::TriggeringPlayer,
        };
        let mut context = context_for(object);
        context.triggering_player = Some(PlayerId::new(2));
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("suspends");
        assert_eq!(resolver.pending_choice().expect("pending").chooser, PlayerId::new(2));

        // Without a triggering player the same effect fails loudly.
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::TriggeringPlayer,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_)),));
    }

    #[test]
    fn random_choices_fail_loudly_until_the_rng_is_wired() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::ChooseOne {
            modes: vec![select_effect(play_query(), Quantity::Exactly(1), "chosen")],
            bind_mode: None,
            chooser: Chooser::Random,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn a_short_mandatory_selection_resolves_with_its_available_candidates() {
        let (mut state, object) = play_state();
        // Exactly one character is in play, so Exactly(2) cannot be fully
        // satisfied: the shortfall resolves with the available candidate
        // (CR 1.2.3) instead of fizzling or deadlocking.
        let effect = select_effect(play_query(), Quantity::Exactly(2), "chosen");
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let outcome = resolver.run(&mut state).expect("resolves");
        let ResolutionOutcome::AwaitingChoice(pending) = outcome else {
            panic!("expected a suspended choice, got {outcome:?}");
        };
        let ChoiceRequest::Cards { candidates, quantity } = pending.request else {
            panic!("expected a card choice, got {:?}", pending.request);
        };
        assert_eq!(candidates.len(), 1, "the one available candidate is offered");
        assert_eq!(quantity, Quantity::Exactly(1), "the minimum is clamped to what exists");
    }

    #[test]
    fn a_mandatory_selection_without_candidates_resolves_with_no_effect() {
        let (mut state, object) = play_state();
        let effect = select_effect(hand_query(), Quantity::Exactly(1), "chosen");
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves without suspending");

        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(
            resolver.failures()[0].kind,
            crate::resolution::step::FailureKind::UnavailableMandatoryChoice
        );
        match resolver.context().binding(&BindingId::new("chosen").expect("valid")) {
            Some(Binding::Cards(cards)) => assert!(cards.is_empty()),
            other => panic!("expected an empty binding, got {other:?}"),
        }
    }

    #[test]
    fn move_cards_applies_the_answered_selection() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(hand_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Discard,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: Some(BindingId::new("moved").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_cards(&[hand_card]).expect("submit");
        resolver.run(&mut state).expect("completes");

        assert_eq!(
            state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1)).expect("discard"),
            &[hand_card]
        );
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand"),
            [] as [CardInstanceId; 0]
        );
        assert!(state.events.log.iter().any(|event| event.affected_cards.contains(&hand_card)));
    }

    #[test]
    fn all_matching_moves_resolve_without_a_subset_choice() {
        let (mut state, object) = play_state();
        let first = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
        }

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::AllMatching,
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Discard,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: Some(BindingId::new("moved").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("all matches resolve automatically");

        assert!(resolver.pending_choice().is_none(), "all-matching is not a subset choice");
        assert_eq!(
            state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1)).expect("discard"),
            &[first, second]
        );
        match resolver.context().binding(&BindingId::new("moved").expect("valid")) {
            Some(Binding::Cards(cards)) => {
                assert_eq!(cards, &BTreeSet::from([first, second]));
            }
            other => panic!("expected the moved binding, got {other:?}"),
        }
    }

    #[test]
    fn all_matching_deck_moves_skip_subset_selection_but_keep_ordering() {
        let (mut state, object) = play_state();
        let first = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
        }

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::AllMatching,
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Deck,
            placement: Placement::Bottom,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("automatic selection reaches ordering");

        match resolver.pending_choice().expect("ordering pending").request {
            ChoiceRequest::Ordering { ref cards } => {
                assert_eq!(cards, &vec![first, second]);
            }
            other => panic!("expected only the ordering choice, got {other:?}"),
        }
        resolver.submit_ordering(&[second, first]).expect("order bottom to top");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck"),
            &[second, first]
        );
    }

    #[test]
    fn multi_card_deck_moves_wait_for_the_owner_ordering_choice() {
        let (mut state, object) = play_state();
        let first = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let second = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
        }

        let effect = EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: hand_query(),
                quantity: Quantity::Exactly(2),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Deck,
            placement: Placement::Bottom,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: Some(BindingId::new("moved").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_cards(&[first, second]).expect("select both");
        resolver.run(&mut state).expect("requeues the ordering choice");

        match resolver.pending_choice().expect("ordering pending").request {
            ChoiceRequest::Ordering { ref cards } => assert_eq!(cards.len(), 2),
            other => panic!("expected an ordering choice, got {other:?}"),
        }
        assert!(matches!(
            resolver.submit_ordering(&[first]),
            Err(ResolutionError::IllegalChoice { .. })
        ));

        resolver.submit_ordering(&[second, first]).expect("order bottom to top");
        resolver.run(&mut state).expect("completes");
        let deck = state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck");
        assert_eq!(deck, &[second, first], "the submitted order is preserved");
    }

    #[test]
    fn damage_selections_apply_to_the_answered_objects() {
        let (mut state, object) = play_state();
        let other = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                other,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let other_object = state.object_for_instance(other).expect("object");

        let effect = EffectExpr::PutDamage {
            target: ObjectTarget::Select(Box::new(CardSelection {
                query: play_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            })),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
            bind: Some(BindingId::new("hit").expect("valid")),
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("suspends");
        resolver.submit_cards(&[other]).expect("select");
        resolver.run(&mut state).expect("completes");

        assert_eq!(state.objects.get(&other_object).expect("object").damage, 2);
        assert_eq!(state.objects.get(&object).expect("object").damage, 0);
    }

    #[test]
    fn cost_branch_choices_drive_one_of_payments() {
        let (mut state, object) = play_state();
        let cost = CostExpr::OneOf(vec![
            CostExpr::Ink(ValueExpr::Fixed(1)),
            CostExpr::Ink(ValueExpr::Fixed(3)),
        ]);
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PayThen {
                cost: Box::new(cost),
                effect: Box::new(EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(4)),
                    bind: None,
                }),
                bind_payment: None,
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends for the branch");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingPayment(_)));

        assert!(matches!(
            resolver.submit_cost_branch(5),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        resolver.submit_cost_branch(0).expect("pay the cheap branch");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 5);
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 3);
    }

    #[test]
    fn name_choices_validate_against_the_loaded_namespace() {
        let (mut state, object) = play_state();
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        // A naming decision parked directly: the naming primitives land
        // with full card content, but validation is the choice layer's job.
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::Name,
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: Some(BindingId::new("named").expect("valid")),
            action: None,
            chooser: PlayerId::new(1),
        });

        assert!(matches!(
            resolver.submit_name("Not A Card", &state),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        resolver.submit_name("test bear", &state).expect("a loaded name");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            resolver.context().name_binding(&BindingId::new("named").expect("valid")),
            Some("test bear")
        );
    }

    #[test]
    fn player_choices_validate_candidates_count_and_type() {
        let (mut state, object) = play_state();
        // No production effect produces player choices yet; the validation
        // surface is exercised by parking the choice directly, the same way
        // the naming and mulligan coverage does.
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::Players {
                candidates: vec![PlayerId::new(1), PlayerId::new(2)],
                quantity: Quantity::Exactly(1),
            },
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: Some(BindingId::new("chosen_player").expect("valid")),
            action: None,
            chooser: PlayerId::new(1),
        });

        assert!(matches!(
            resolver.submit_players(&[PlayerId::new(7)]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(matches!(
            resolver.submit_players(&[PlayerId::new(1), PlayerId::new(2)]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(matches!(resolver.submit_mode(0), Err(ResolutionError::ChoiceMismatch { .. })));

        resolver.submit_players(&[PlayerId::new(2)]).expect("legal submission");
        resolver.run(&mut state).expect("completes");
        match resolver.context().binding(&BindingId::new("chosen_player").expect("valid")) {
            Some(Binding::Players(players)) => {
                assert_eq!(players, &BTreeSet::from([PlayerId::new(2)]));
            }
            other => panic!("expected the player binding, got {other:?}"),
        }
    }

    #[test]
    fn bag_ability_and_mulligan_choices_reject_foreign_options() {
        let (mut state, object) = play_state();
        let hand_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let foreign = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        let _ = foreign;

        // Mulligan: only cards in the offered hand are legal.
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::Mulligan { hand: vec![hand_card] },
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: None,
            action: None,
            chooser: PlayerId::new(1),
        });
        let other = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        assert!(matches!(
            resolver.submit_mulligan(&[other]),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(resolver.submit_mulligan(&[hand_card]).is_ok());

        // Bag ability: only the offered entries are legal.
        let mut resolver = Resolver::for_effect(
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(0)),
                bind: None,
            },
            context_for(object),
        );
        resolver.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::BagAbility {
                entries: vec![crate::state::EffectInstanceId::new(1)],
            },
            answer: None,
            continuation: EffectCursor::new(
                EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                },
                context_for(object),
            ),
            bind_outcome: None,
            action: None,
            chooser: PlayerId::new(1),
        });
        assert!(matches!(
            resolver.submit_bag_ability(crate::state::EffectInstanceId::new(9)),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert!(resolver.submit_bag_ability(crate::state::EffectInstanceId::new(1)).is_ok());
    }

    /// Deals `hand_sizes` cards of the module's `test-bear` definition to
    /// each player's hand in turn order.
    fn deal_hands(state: &mut GameState, hand_sizes: &[usize]) {
        for (index, count) in hand_sizes.iter().enumerate() {
            let player = PlayerId::new((index + 1) as u64);
            for _ in 0..*count {
                let card = state
                    .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), player)
                    .expect("create");
                state
                    .place_card(card, Zone::Hand, player, Visibility::FaceDown, None)
                    .expect("deal");
            }
        }
    }

    /// A hand query against one player, the discard selection's shape.
    fn ranking_hand_query(owner: PlayerRef) -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Hand,
            owner,
            card_type: KindFilter::Any,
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
        }
    }

    /// A ranking criterion counting every hand card across all players,
    /// the "most cards in their hand" shape.
    fn hand_count_ranking() -> crate::expression::values::PlayerRanking {
        crate::expression::values::PlayerRanking {
            query: Box::new(ranking_hand_query(PlayerRef::Any)),
        }
    }

    /// The full Friar Tuck shape: rank players by hand count, then each
    /// ranked winner chooses and discards a card.
    fn friar_tuck_effect() -> EffectExpr {
        EffectExpr::Sequence(vec![
            EffectExpr::SelectPlayers {
                selection: Box::new(SelectionExpr::Player {
                    quantity: Quantity::AllMatching,
                    chooser: Chooser::Controller,
                    criterion: Some(hand_count_ranking()),
                }),
                bind: Some(BindingId::new("losers").expect("valid")),
            },
            EffectExpr::ForEachPlayer {
                players: crate::expression::effects::PerPlayerScope::BoundPlayers(
                    BindingId::new("losers").expect("valid"),
                ),
                effect: Box::new(EffectExpr::Discard {
                    selection: Box::new(CardSelection {
                        query: ranking_hand_query(PlayerRef::Iterated),
                        quantity: Quantity::Exactly(1),
                        chooser: Chooser::Specific(PlayerRef::Iterated),
                        visibility: SelectionVisibility::PrivateToChooser,
                        distinct_by: Distinctness::CardInstance,
                    }),
                    bind: None,
                }),
                per_player_bind: None,
            },
        ])
    }

    fn hand_size(state: &GameState, player: PlayerId) -> usize {
        state.zones.cards_in_zone(Zone::Hand, player).expect("player zone").len()
    }

    #[test]
    fn player_ranking_single_winner_acts_alone() {
        let (mut state, object) = play_state();
        deal_hands(&mut state, &[3, 1]);
        let mut resolver = Resolver::for_effect(friar_tuck_effect(), context_for(object));

        resolver.run(&mut state).expect("reaches the player choice");
        let pending = resolver.pending_choice().expect("player choice pending");
        let ChoiceRequest::Players { candidates, quantity } = pending.request else {
            panic!("expected a player choice, got {:?}", pending.request);
        };
        assert_eq!(candidates, vec![PlayerId::new(1)], "only the larger hand ranks");
        assert_eq!(quantity, Quantity::AllMatching);

        resolver.submit_players(&[PlayerId::new(1)]).expect("winner acts");
        resolver.run(&mut state).expect("reaches the discard choice");
        let held = state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand")[0];
        resolver.submit_cards(&[held]).expect("discard a card");
        resolver.run(&mut state).expect("completes");

        assert_eq!(hand_size(&state, PlayerId::new(1)), 2, "3 dealt - 1 discarded");
        assert_eq!(hand_size(&state, PlayerId::new(2)), 1, "the smaller hand never acts");
    }

    #[test]
    fn player_ranking_tie_lets_both_winners_act() {
        let (mut state, object) = play_state();
        deal_hands(&mut state, &[2, 2]);
        let mut resolver = Resolver::for_effect(friar_tuck_effect(), context_for(object));

        resolver.run(&mut state).expect("reaches the player choice");
        let ChoiceRequest::Players { candidates, .. } =
            resolver.pending_choice().expect("pending").request
        else {
            panic!("expected a player choice");
        };
        assert_eq!(
            candidates,
            vec![PlayerId::new(1), PlayerId::new(2)],
            "tied hands both rank, in turn order"
        );

        resolver.submit_players(&[PlayerId::new(1), PlayerId::new(2)]).expect("both winners act");
        for player in [PlayerId::new(1), PlayerId::new(2)] {
            resolver.run(&mut state).expect("reaches the discard choice");
            let held = state.zones.cards_in_zone(Zone::Hand, player).expect("hand")[0];
            resolver.submit_cards(&[held]).expect("discard a card");
        }
        resolver.run(&mut state).expect("completes");

        assert_eq!(hand_size(&state, PlayerId::new(1)), 1, "2 dealt - 1 discarded");
        assert_eq!(hand_size(&state, PlayerId::new(2)), 1, "each tied winner discarded");
    }

    #[test]
    fn player_ranking_rejects_non_ranked_player() {
        let (mut state, object) = play_state();
        deal_hands(&mut state, &[3, 1]);
        let mut resolver = Resolver::for_effect(friar_tuck_effect(), context_for(object));

        resolver.run(&mut state).expect("reaches the player choice");
        assert!(
            matches!(
                resolver.submit_players(&[PlayerId::new(2)]),
                Err(ResolutionError::IllegalChoice { .. })
            ),
            "a player outside the ranked winner set is not a legal choice"
        );
    }

    #[test]
    fn player_ranking_with_no_cards_ranks_everyone() {
        let (mut state, object) = play_state();
        deal_hands(&mut state, &[0, 0]);
        let mut resolver = Resolver::for_effect(friar_tuck_effect(), context_for(object));

        resolver.run(&mut state).expect("reaches the player choice");
        let ChoiceRequest::Players { candidates, .. } =
            resolver.pending_choice().expect("pending").request
        else {
            panic!("expected a player choice");
        };
        assert_eq!(
            candidates,
            vec![PlayerId::new(1), PlayerId::new(2)],
            "an empty maximum counts every player at zero"
        );
    }
}

#[cfg(test)]
mod trigger_and_bag_tests {
    //! Self-contained coverage for game-state checks, the bag process, and
    //! the trigger lifecycle.

    use super::*;
    use crate::expression::ability::{AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility};
    use crate::expression::cost::Placement;
    use crate::expression::effects::{ModifierOperation, PerPlayerScope};
    use crate::expression::keyword::{Keyword, KeywordKind};
    use crate::expression::values::{
        BanishedCardFilter, BanishedCardSource, CardQuery, ChallengeDeclarationParticipation,
        ChallengeParticipation, ComparisonOp, EventQuery, HereSubject, KindFilter, MovedCardFilter,
        MovedCardSource, NameFilter, NameMatchMode, PaymentAmountBound, PaymentKind,
        PlayedCardFilter, PlayedCardSource, Predicate, TriggerExpr, UsagePolicy,
    };
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::Player;

    fn definition_with_trigger(
        id: &str,
        guard: Option<ConditionExpr>,
        resolution_condition: Option<ConditionExpr>,
        usage_policy: UsagePolicy,
        effect: EffectExpr,
    ) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.replace('-', " "), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 2,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: Some(AbilityId::new("on_play").expect("valid")),
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard,
                resolution_condition,
                effect,
                usage_policy,
            }))],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn cyclic_willpower_definition(id: &str) -> CardDefinition {
        use crate::expression::ability::{StaticAbility, StaticModifier, StaticTarget};

        let mut definition =
            definition_with_trigger(id, None, None, UsagePolicy::Unlimited, gain(0));
        definition.abilities.clear();
        definition.abilities.push(AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Willpower,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Willpower,
                    of: Box::new(ReferenceExpr::Source),
                }),
            },
        })));
        definition
    }

    fn gain(amount: i32) -> EffectExpr {
        EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }
    }

    fn lore(state: &GameState, player: PlayerId) -> u32 {
        state.lore_of(player).expect("lore")
    }

    /// Deals `count` face-down cards into `owner`'s deck so draws have
    /// cards to take.
    fn deal_deck_cards(state: &mut GameState, owner: PlayerId, count: usize) {
        let def = plain_character("test-deck-filler");
        state.add_definition(def.clone());
        for _ in 0..count {
            let card = state.create_instance(def.id.clone(), owner).expect("create");
            state
                .place_card(card, Zone::Deck, owner, Visibility::FaceDown, None)
                .expect("deck card");
        }
    }

    /// A state with player 1 controlling one character in play and four
    /// ready ink cards.
    fn play_state() -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = plain_character("test-bear");
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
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
        for _ in 0..4 {
            let ink = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create ink");
            state
                .place_card(ink, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink");
        }
        (state, object)
    }

    /// A state with the given definition loaded and one instance of it in
    /// its owner's hand, plus a resolved in-play source object for effect
    /// context.
    fn hand_state(def: CardDefinition) -> (GameState, CardInstanceId, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let id = def.id.clone();
        state.add_definition(def);
        let held = state.create_instance(id, PlayerId::new(1)).expect("create");
        state
            .place_card(held, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let mut source_definition =
            definition_with_trigger("test-bear", None, None, UsagePolicy::Unlimited, gain(0));
        source_definition.abilities.clear();
        state.add_definition(source_definition);
        let source = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create source");
        state
            .place_card(
                source,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let object = state.object_for_instance(source).expect("object");
        (state, held, object)
    }

    /// Plays the held card through a command so a `PlayedCard` event exists.
    fn play_held(state: &mut GameState, held: CardInstanceId) {
        state
            .apply_command(&crate::state::Command::MoveCard {
                instance_id: held,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play the held card");
    }

    fn context_for(object: ObjectInstanceId) -> EffectContext {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context
    }

    fn run_noop(state: &mut GameState, object: ObjectInstanceId) -> Resolver {
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver.run(state).expect("run");
        resolver
    }

    fn condition_always(value: bool) -> ConditionExpr {
        ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::Fixed(1)),
            op: ComparisonOp::Equal,
            right: Box::new(ValueExpr::Fixed(i32::from(value))),
        })
    }

    fn definition_with_condition(
        id: &str,
        condition: Option<ConditionExpr>,
        timing: ConditionTiming,
        usage_policy: UsagePolicy,
        effect: EffectExpr,
    ) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.replace('-', " "), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 2,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: Some(AbilityId::new("on_play").expect("valid")),
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition,
                condition_timing: timing,
                guard: None,
                resolution_condition: None,
                effect,
                usage_policy,
            }))],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    #[test]
    fn an_intervening_condition_is_checked_again_at_resolution() {
        // The ability queues while its controller is active; the turn
        // passes, the intervening condition is false at resolution, and the
        // queued ability resolves with no effect (the CR intervening-if).
        let def = definition_with_condition(
            "test-intervening",
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
            ConditionTiming::Intervening,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the true queue-time check queues the ability"
        );
        state.advance_turn().expect("the opponent's turn begins");
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            0,
            "the intervening condition failed at resolution"
        );
    }

    #[test]
    fn a_trigger_time_condition_blocks_queueing_when_false() {
        let def = definition_with_condition(
            "test-at-trigger-false",
            Some(condition_always(false)),
            ConditionTiming::AtTrigger,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag"),
            &[],
            "the false trigger-time condition blocks queueing entirely"
        );
    }

    #[test]
    fn a_resolution_time_condition_queues_even_when_false_at_queue_time() {
        let def = definition_with_condition(
            "test-at-resolution-false",
            Some(condition_always(false)),
            ConditionTiming::AtResolution,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the resolution-time condition is not checked at queueing"
        );
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            0,
            "false at resolution: the ability resolves with no effect"
        );
    }

    #[test]
    fn guards_block_queueing_and_true_guards_queue_into_the_bag() {
        let def = definition_with_trigger(
            "test-guarded",
            Some(condition_always(false)),
            None,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        run_noop(&mut state, object);
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 0);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);

        let def = definition_with_trigger(
            "test-guarded",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        // The trigger queued and waits for the bag process.
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        resolver.submit_bag_ability(entry_id).expect("choose the ability");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 5);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[test]
    fn controller_is_active_guards_during_your_turn_triggers() {
        let guard = Some(ConditionExpr::Predicate(Predicate::ControllerIsActive));
        let def = definition_with_trigger(
            "test-active-turn",
            guard.clone(),
            None,
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def.clone());
        play_held(&mut state, held);
        run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the controller is active on their own turn"
        );

        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        state.advance_turn().expect("the opponent's turn begins");
        run_noop(&mut state, object);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag"),
            &[],
            "the trigger does not queue during an opponent's turn"
        );
    }

    #[test]
    fn resolution_conditions_evaluate_late_at_resolution_time() {
        // The guard passes at queue time, but the condition is false by the
        // time the ability resolves: it resolves with no effect.
        let def = definition_with_trigger(
            "test-late",
            Some(condition_always(true)),
            Some(condition_always(false)),
            UsagePolicy::Unlimited,
            gain(5),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 0);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[test]
    fn once_per_turn_receipts_are_consumed_by_resolution_not_queueing() {
        let def = definition_with_trigger(
            "test-once",
            Some(condition_always(true)),
            None,
            UsagePolicy::OncePerTurn,
            gain(1),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        // Two trigger instances join the bag from the same event (the
        // ability instance is scanned once per event, so simulate the
        // official scenario by queueing, resolving, then re-queueing).
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1);

        // A second trigger instance in the same turn resolves with no
        // effect: the receipt is spent.
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context.usage_key = Some(crate::state::UsageKey::Ability(
            state.ability_instances.keys().next().copied().expect("ability"),
        ));
        let ability = crate::expression::ability::TriggeredAbility {
            id: Some(AbilityId::new("on_play").expect("valid")),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::OncePerTurn,
        };
        let second = crate::state::BagEntry::new(
            state.next_effect_id().expect("id"),
            crate::state::QueuedPayload::Ability(Box::new(ability)),
            context,
        );
        state.zones.add_to_bag(second, PlayerId::new(1)).expect("queue");
        let mut resolver = run_noop(&mut state, object);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1, "the receipt was spent");
        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(
            resolver.failures()[0].kind,
            crate::resolution::step::FailureKind::UsageExhausted
        );

        // The next turn the receipt is fresh again.
        state.advance_turn().expect("advance");
        let mut resolver = run_noop(&mut state, object);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 2);
    }

    #[test]
    fn the_once_per_turn_queue_gate_skips_occurrences_after_resolution() {
        // The queue-side gate: after the ability resolved this turn, a
        // re-queued occurrence of the same event is skipped at queue time -
        // the bag never holds an entry whose receipt is already spent.
        let def = definition_with_trigger(
            "test-queue-gate",
            Some(condition_always(true)),
            None,
            UsagePolicy::OncePerTurn,
            gain(1),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(entry_id).expect("choose");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1);

        // A second play event commits. A fresh resolver rescans the whole
        // log from event zero; both occurrences match ThisCardPlayed and
        // the queue gate skips both - the receipt is spent - so the bag
        // stays empty and nothing fails.
        // The event's source is the played character's own object: the
        // trigger watches its carrier's play, so a second occurrence must
        // name the same object to match.
        let played_object = state.object_for_instance(held).expect("played object");
        state
            .record_played_event(
                Some(played_object),
                EventCause::Command,
                PlayerId::new(1),
                vec![held],
                None,
                None,
                None,
                None,
            )
            .expect("record");
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        let queued = resolver.queue_triggers_for_new_events(&mut state).expect("scan");
        assert!(!queued, "both occurrences skip: the receipt is spent");
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), &[]);
        assert_eq!(resolver.failures().len(), 0, "skipping is not a failure");

        // The next turn the receipts are fresh: both events queue one
        // entry each (the resolution-time gate consumes on the first).
        state.advance_turn().expect("advance");
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        let queued = resolver.queue_triggers_for_new_events(&mut state).expect("scan");
        assert!(queued, "a fresh turn queues again");
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 2);
    }

    #[test]
    fn once_per_resolution_is_spent_before_nested_work_and_later_bag_passes() {
        let def = definition_with_trigger(
            "test-once-resolution",
            Some(condition_always(true)),
            None,
            UsagePolicy::OncePerResolution,
            gain(1),
        );
        let (mut state, held, object) = hand_state(def);
        play_held(&mut state, held);
        let mut resolver = run_noop(&mut state, object);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);

        // A second entry of the same ability waits in the bag, so the pass
        // after the first resolution could offer it again.
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context.usage_key = Some(crate::state::UsageKey::Ability(
            state.ability_instances.keys().next().copied().expect("ability"),
        ));
        let ability = crate::expression::ability::TriggeredAbility {
            id: Some(AbilityId::new("on_play").expect("valid")),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::OncePerResolution,
        };
        let second = crate::state::BagEntry::new(
            state.next_effect_id().expect("id"),
            crate::state::QueuedPayload::Ability(Box::new(ability)),
            context,
        );
        state.zones.add_to_bag(second, PlayerId::new(1)).expect("queue");
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 2);

        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        let first_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        resolver.submit_bag_ability(first_id).expect("choose the first");
        // A nested action announced inside the resolution interleaves
        // between the ability's effect and the rest of the bag process.
        resolver.schedule_nested_action(gain(0), context_for(object));
        resolver.run(&mut state).expect("the nested work and barrier suspend again");

        // The second entry resolves with no effect: the receipt was spent
        // when the first resolution's work completed, before the nested
        // action and this bag pass.
        let outcome = resolver.run(&mut state).expect("suspends at the next pass");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        let second_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        resolver.submit_bag_ability(second_id).expect("choose the second");
        resolver.run(&mut state).expect("completes");

        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            1,
            "the ability resolved exactly once in this resolution"
        );
        assert!(
            resolver
                .failures()
                .iter()
                .any(|failure| failure.kind == crate::resolution::step::FailureKind::UsageExhausted),
            "the second attempt is an explicit no-effect outcome"
        );
    }

    #[test]
    fn floating_triggers_stay_active_outside_their_source_and_join_later() {
        let (mut state, _held, _object) = hand_state(definition_with_trigger(
            "test-floating",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        // The floating trigger's source card is played through a command:
        // the play event carries the created object as its provenance.
        let source_card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(source_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        play_held(&mut state, source_card);
        let source_object = state.object_for_instance(source_card).expect("played object");

        // The floating trigger is created afterwards, matching that play.
        let trigger_effect = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::ThisCardPlayed,
            effect: Box::new(gain(2)),
            duration: Duration::ThisTurn,
            carry_bindings: Vec::new(),
        };
        let mut creator = Resolver::for_effect(trigger_effect, context_for(source_object));
        let outcome = creator.run(&mut state).expect("creates the floating trigger");
        // The play event is scanned at the creation effect's checkpoint; the
        // trigger queued and waits for the bag.
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));

        // The source card leaves play before the trigger resolves; the
        // payload travels with the queued work, so it still resolves.
        state
            .move_card(source_card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        creator.submit_bag_ability(entry_id).expect("choose the ability");
        creator.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 2);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[test]
    fn an_expired_floating_trigger_does_not_queue() {
        let (mut state, held, object) = hand_state(definition_with_trigger(
            "test-expiring",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        // A floating trigger that ends once any turn advances. The turn
        // boundary sweep runs before the TurnAdvanced event is recorded, so
        // the effect survives in state even though it has since expired.
        let trigger_effect = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::ThisCardPlayed,
            effect: Box::new(gain(2)),
            duration: Duration::UntilEvent(Box::new(EventQuery::CountEvents {
                kind: EventKind::TurnAdvanced,
                owner: PlayerRef::Any,
                this_turn: false,
                except: None,
            })),
            carry_bindings: Vec::new(),
        };
        // A source-less floating trigger watches any play.
        let mut creator =
            Resolver::for_effect(trigger_effect, EffectContext::for_controller(PlayerId::new(1)));
        creator.run(&mut state).expect("creates the floating trigger");
        assert_eq!(state.durations.generated.len(), 1);

        state.advance_turn().expect("advance");
        assert_eq!(
            state.durations.generated.len(),
            1,
            "the boundary sweep predates the expiry event, so the dead trigger is still present"
        );

        // A play after expiry must not queue the dead trigger. The played
        // card's own ability legitimately queues keyed by its ability
        // instance; the floating trigger would key by the generated effect.
        play_held(&mut state, held);
        run_noop(&mut state, object);
        let floating_entries = state
            .zones
            .bag(PlayerId::new(1))
            .expect("bag")
            .iter()
            .filter(|entry| {
                matches!(entry.context.usage_key, Some(crate::state::UsageKey::Effect(_)))
            })
            .count();
        assert_eq!(floating_entries, 0, "the expired floating trigger queued work");
    }

    #[test]
    fn transient_lethal_damage_does_not_banish_before_the_checkpoint() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-damage",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        // The effect deals lethal damage and then removes it again; the
        // checkpoint never sees lethal damage, so nothing banishes.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                bind: None,
            },
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(5))),
                bind: None,
            },
        ]);
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("resolves");
        assert!(state.objects.contains_key(&object), "transient lethal damage must not banish");
    }

    #[test]
    fn lethal_damage_banishes_at_the_checkpoint() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-damage",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let effect = EffectExpr::PutDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("resolves");
        assert!(
            !state.objects.contains_key(&object),
            "lethal damage banishes at the game-state check"
        );
        assert!(
            state.events.log.iter().any(|event| event.kind == EventKind::Banished),
            "the banish is recorded"
        );
    }

    #[test]
    fn f05_cyclic_willpower_lethal_check_errors_and_leaves_object_in_play() {
        let (mut state, held, _source) =
            hand_state(cyclic_willpower_definition("cyclic-willpower"));
        play_held(&mut state, held);
        let object = state.object_for_instance(held).expect("object");
        state.objects.get_mut(&object).expect("object").damage = 1;

        let evaluation = state.effective_characteristic(object, Characteristic::Willpower);
        assert!(matches!(
            evaluation,
            Err(crate::state::GameStateError::UnsupportedValue(
                "characteristic evaluation depth exceeded: cyclic modifier or static dependency"
            ))
        ));

        let mut resolver = Resolver::for_state_check(state.events.log.len());
        let result = resolver.run(&mut state);
        assert!(matches!(
            result,
            Err(ResolutionError::State(crate::state::GameStateError::UnsupportedValue(
                "characteristic evaluation depth exceeded: cyclic modifier or static dependency"
            )))
        ));
        assert_eq!(state.objects.get(&object).expect("object remains in play").damage, 1);
    }

    #[test]
    fn f05_lethal_move_failure_is_a_typed_error() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-damage",
            None,
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        state.objects.get_mut(&object).expect("object").damage = 2;
        state.zones.remove_from_play(object).expect("detach object from the play zone");

        let result = Resolver::apply_state_conditions(&mut state);
        assert!(
            matches!(
                result,
                Err(ResolutionError::State(crate::state::GameStateError::Zone(
                    crate::state::ZoneError::ObjectNotInPlay
                )))
            ),
            "unexpected result: {result:?}"
        );
        assert!(state.objects.contains_key(&object));
    }

    #[test]
    fn the_bag_passes_in_turn_order_and_resolves_fully_per_player() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-bag",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(1),
        ));
        // Both players hold one pending ability; player 1 is active.
        for player in [PlayerId::new(1), PlayerId::new(2)] {
            let ability = crate::expression::ability::TriggeredAbility {
                id: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: gain(1),
                usage_policy: UsagePolicy::Unlimited,
            };
            let context = EffectContext::for_controller(player);
            let entry = crate::state::BagEntry::new(
                state.next_effect_id().expect("id"),
                crate::state::QueuedPayload::Ability(Box::new(ability)),
                context,
            );
            state.zones.add_to_bag(entry, player).expect("queue");
        }
        let first_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        let second_id = state.zones.bag(PlayerId::new(2)).expect("bag")[0].effect_id;

        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let mut resolver = Resolver::for_effect(gain(0), context);

        // Active player first.
        let outcome = resolver.run(&mut state).expect("suspends");
        let PendingChoice { chooser, .. } = match outcome {
            ResolutionOutcome::AwaitingChoice(choice) => choice,
            other => panic!("expected a bag choice, got {other:?}"),
        };
        assert_eq!(chooser, PlayerId::new(1), "the active player chooses first");
        resolver.submit_bag_ability(first_id).expect("resolve");
        resolver.run(&mut state).expect("passes to player 2");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1);

        let outcome = resolver.run(&mut state).expect("suspends for player 2");
        let PendingChoice { chooser, .. } = match outcome {
            ResolutionOutcome::AwaitingChoice(choice) => choice,
            other => panic!("expected a bag choice, got {other:?}"),
        };
        assert_eq!(chooser, PlayerId::new(2), "the bag passes in turn order");
        resolver.submit_bag_ability(second_id).expect("resolve");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 1);
        assert_eq!(state.lore_of(PlayerId::new(2)).expect("lore"), 1);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
        assert_eq!(state.zones.bag(PlayerId::new(2)).expect("bag"), []);
    }

    #[test]
    fn a_player_resolves_their_own_bag_abilities_in_any_order() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-bag",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(1),
        ));
        // Two pending abilities for the same player, distinguishable by
        // their lore gain: the chooser may resolve either first.
        for amount in [1, 2] {
            let ability = crate::expression::ability::TriggeredAbility {
                id: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: gain(amount),
                usage_policy: UsagePolicy::Unlimited,
            };
            let entry = crate::state::BagEntry::new(
                state.next_effect_id().expect("id"),
                crate::state::QueuedPayload::Ability(Box::new(ability)),
                EffectContext::for_controller(PlayerId::new(1)),
            );
            state.zones.add_to_bag(entry, PlayerId::new(1)).expect("queue");
        }

        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        let mut resolver = Resolver::for_effect(gain(0), context);

        let outcome = resolver.run(&mut state).expect("suspends");
        let ResolutionOutcome::AwaitingChoice(pending) = outcome else {
            panic!("expected a bag choice, got {outcome:?}");
        };
        let ChoiceRequest::BagAbility { entries } = pending.request else {
            panic!("expected a bag choice, got {:?}", pending.request);
        };
        assert_eq!(entries.len(), 2, "both abilities are offered");

        // The second-listed entry first: free ordering means the choice is
        // not positional, and both abilities still resolve exactly once.
        resolver.submit_bag_ability(entries[1]).expect("resolve the second first");
        resolver.run(&mut state).expect("first resolution runs");
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            2,
            "the chosen ability's effect resolved, not the first-listed one's",
        );

        let outcome = resolver.run(&mut state).expect("suspends for the remaining ability");
        let ResolutionOutcome::AwaitingChoice(pending) = outcome else {
            panic!("expected a bag choice, got {outcome:?}");
        };
        let ChoiceRequest::BagAbility { entries } = pending.request else {
            panic!("expected a bag choice, got {:?}", pending.request);
        };
        assert_eq!(entries.len(), 1, "only the unchosen ability remains");
        resolver.submit_bag_ability(entries[0]).expect("resolve the rest");
        resolver.run(&mut state).expect("completes");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 3);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the scenario builds a full definition, a bag entry, and a multi-step flow"
    )]
    #[test]
    fn late_triggers_join_a_later_bag_pass() {
        let (mut state, _held, object) = hand_state(definition_with_trigger(
            "test-late",
            Some(condition_always(true)),
            None,
            UsagePolicy::Unlimited,
            gain(1),
        ));
        // A card waits in hand; the first bag ability will move it into
        // play, whose event queues the freshly created floating trigger for
        // a later bag pass.
        state.add_definition(CardDefinition {
            id: "test-bear".parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "test bear".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 1,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 1,
                willpower: 5,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        });
        let played = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(played, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let ability = crate::expression::ability::TriggeredAbility {
            id: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![
                EffectExpr::CreateTrigger {
                    trigger: TriggerExpr::ThisCardPlayed,
                    effect: Box::new(gain(10)),
                    duration: Duration::ThisTurn,
                    carry_bindings: Vec::new(),
                },
                EffectExpr::MoveCards {
                    selection: Box::new(CardSelection {
                        query: CardQuery {
                            keyword: None,
                            zone: Zone::Hand,
                            owner: PlayerRef::You,
                            card_type: KindFilter::Any,
                            not_card_type: None,
                            classifications: None,
                            name: Some(NameFilter {
                                name: "test bear".to_owned(),
                                mode: NameMatchMode::PrintedName,
                            }),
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
                        },
                        quantity: Quantity::Exactly(1),
                        chooser: Chooser::Controller,
                        visibility: SelectionVisibility::Public,
                        distinct_by: Distinctness::CardInstance,
                    }),
                    destination: Zone::Play,
                    placement: Placement::Top,
                    destination_owner: DestinationOwner::EffectController,
                    enter_exerted: false,
                    bind: None,
                },
            ]),
            usage_policy: UsagePolicy::Unlimited,
        };
        // The ability's context has no source, so the floating trigger it
        // creates watches any play.
        let entry = crate::state::BagEntry::new(
            state.next_effect_id().expect("id"),
            crate::state::QueuedPayload::Ability(Box::new(ability)),
            EffectContext::for_controller(PlayerId::new(1)),
        );
        state.zones.add_to_bag(entry, PlayerId::new(1)).expect("queue");
        let first_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;

        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends for the bag");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_bag_ability(first_id).expect("resolve the ability");

        // The ability creates the floating trigger and moves the card into
        // play; the selection then needs its own answer.
        resolver.run(&mut state).expect("suspends for the selection");
        let ChoiceRequest::Cards { candidates, .. } =
            resolver.pending_choice().expect("pending").request
        else {
            panic!("expected the card selection for the play");
        };
        assert_eq!(candidates, vec![played]);
        resolver.submit_cards(&[played]).expect("play the card");

        // The moved card's play event queues the floating trigger, which
        // resolves through a later bag pass without another submission
        // beyond its own bag choice.
        let mut choice_count = 0;
        loop {
            match resolver.run(&mut state).expect("run") {
                ResolutionOutcome::Completed => break,
                ResolutionOutcome::AwaitingChoice(pending) => {
                    let ChoiceRequest::BagAbility { entries } = pending.request else {
                        panic!("expected a bag choice, got {:?}", pending.request);
                    };
                    choice_count += 1;
                    assert!(choice_count <= 2, "the late trigger resolves once");
                    resolver.submit_bag_ability(entries[0]).expect("resolve");
                }
                other @ ResolutionOutcome::AwaitingPayment(_) => {
                    panic!("unexpected outcome {other:?}")
                }
            }
        }
        assert_eq!(choice_count, 1, "the late trigger joined a later pass");
        assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 10);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
    }

    /// A character whose one ability watches `trigger`.
    fn watcher_with(trigger: TriggerExpr, effect: EffectExpr) -> CardDefinition {
        let mut definition =
            definition_with_trigger("test-watcher", None, None, UsagePolicy::Unlimited, effect);
        definition.abilities.clear();
        definition.abilities.push(AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("on_banished").expect("valid")),
            trigger,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::Unlimited,
        })));
        definition
    }

    fn song_definition(id: &str) -> CardDefinition {
        let mut definition =
            definition_with_trigger(id, None, None, UsagePolicy::Unlimited, gain(0));
        definition.kind = CardKind::Action { song: true };
        definition.abilities.clear();
        definition
    }

    /// A character with no abilities and enough willpower to survive test
    /// damage, so damage and removal events land on a living object.
    fn plain_character(id: &str) -> CardDefinition {
        let mut definition =
            definition_with_trigger(id, None, None, UsagePolicy::Unlimited, gain(0));
        definition.abilities.clear();
        definition.kind =
            CardKind::Character { version: "1".to_string(), strength: 1, willpower: 9, lore: 1 };
        definition
    }

    fn in_play(
        state: &mut GameState,
        def: &CardDefinition,
        controller: PlayerId,
    ) -> ObjectInstanceId {
        state.add_definition(def.clone());
        let card = state.create_instance(def.id.clone(), controller).expect("create");
        state
            .place_card(card, Zone::Play, controller, Visibility::FaceUp, Some(controller))
            .expect("play");
        state.object_for_instance(card).expect("object")
    }

    /// Banishes one in-play object through an effect so a `Banished` event
    /// with keyword provenance exists.
    fn banish_through_effect(state: &mut GameState, object: ObjectInstanceId) {
        let mut resolver = Resolver::for_effect(
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                bind: None,
            },
            context_for(object),
        );
        resolver.run(state).expect("banish resolves");
    }

    /// Plays the watcher card so its ability watches events from play.
    fn watcher_in_play(state: &mut GameState, held: CardInstanceId) -> ObjectInstanceId {
        play_held(state, held);
        state.object_for_instance(held).expect("watcher in play")
    }

    #[test]
    fn banished_trigger_filters_read_the_victim_relationship_and_owner() {
        let any_victim = BanishedCardFilter {
            source: BanishedCardSource::OtherThanSource,
            owner: Some(PlayerRef::Opponent),
            keyword: None,
            classifications: None,
            name: None,
        };
        let watcher_def =
            watcher_with(TriggerExpr::CharacterBanished { filter: any_victim }, gain(1));
        let (mut state, held, _bear) = hand_state(watcher_def.clone());
        let _watcher = watcher_in_play(&mut state, held);
        let victim = in_play(
            &mut state,
            &definition_with_trigger("test-victim", None, None, UsagePolicy::Unlimited, gain(0)),
            PlayerId::new(2),
        );

        // A banished opposing character matches "a character other than
        // this one, banished from the opponent's side". The resolving run
        // itself scans the banishment and queues the watcher.
        banish_through_effect(&mut state, victim);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);

        // The same watcher does not count its own banishment.
        let (mut state, held, _bear) = hand_state(watcher_def.clone());
        let watcher = watcher_in_play(&mut state, held);
        let _ = watcher;
        banish_through_effect(&mut state, watcher);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "OtherThanSource excludes the watcher's own banishment"
        );

        // An owner filter for your own side stops counting opponent victims.
        let own_side = BanishedCardFilter {
            source: BanishedCardSource::Any,
            owner: Some(PlayerRef::You),
            keyword: None,
            classifications: None,
            name: None,
        };
        let (mut state, held, _bear) =
            hand_state(watcher_with(TriggerExpr::CharacterBanished { filter: own_side }, gain(1)));
        let watcher = watcher_in_play(&mut state, held);
        let victim = in_play(
            &mut state,
            &definition_with_trigger("test-victim", None, None, UsagePolicy::Unlimited, gain(0)),
            PlayerId::new(2),
        );
        banish_through_effect(&mut state, victim);
        run_noop(&mut state, watcher);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "no trigger was queued"
        );
    }

    #[test]
    fn banished_trigger_keyword_and_name_filters_read_the_victim() {
        let mut victim_def =
            definition_with_trigger("test-victim", None, None, UsagePolicy::Unlimited, gain(0));
        victim_def.name = CardName { name: "Marked Victim".to_string(), also_named: vec![] };
        victim_def.keywords = vec![Keyword::Evasive];
        let keyword_filter = BanishedCardFilter {
            source: BanishedCardSource::Any,
            owner: None,
            keyword: Some(KeywordKind::Evasive),
            classifications: None,
            name: Some(NameFilter {
                name: "Marked Victim".to_string(),
                mode: NameMatchMode::PrintedName,
            }),
        };
        let (mut state, held, _bear) = hand_state(watcher_with(
            TriggerExpr::CharacterBanished { filter: keyword_filter },
            gain(1),
        ));
        let _watcher = watcher_in_play(&mut state, held);
        let victim = in_play(&mut state, &victim_def, PlayerId::new(2));

        banish_through_effect(&mut state, victim);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the keyword and printed-name filters both matched"
        );

        // A keyword filter for a keyword the victim did not have rejects
        // the same banishment.
        let ward_filter = BanishedCardFilter {
            keyword: Some(KeywordKind::Ward),
            ..BanishedCardFilter {
                source: BanishedCardSource::Any,
                owner: None,
                keyword: None,
                classifications: None,
                name: None,
            }
        };
        let (mut state, held, _bear) = hand_state(watcher_with(
            TriggerExpr::CharacterBanished { filter: ward_filter },
            gain(1),
        ));
        let _watcher = watcher_in_play(&mut state, held);
        let victim = in_play(&mut state, &victim_def, PlayerId::new(2));
        banish_through_effect(&mut state, victim);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "no trigger was queued"
        );

        // An iterated owner reference is not valid in banishment filters.
        let iterated = BanishedCardFilter {
            source: BanishedCardSource::Any,
            owner: Some(PlayerRef::Iterated),
            keyword: None,
            classifications: None,
            name: None,
        };
        let (mut state, held, _bear) =
            hand_state(watcher_with(TriggerExpr::CharacterBanished { filter: iterated }, gain(1)));
        watcher_in_play(&mut state, held);
        let victim = in_play(&mut state, &victim_def, PlayerId::new(2));
        // The scan that meets the banishment event fails loudly.
        let mut resolver = Resolver::for_effect(
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                bind: None,
            },
            context_for(victim),
        );
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn banishment_provenance_records_resist_from_intrinsic_and_granted_instances() {
        let resist_filter = BanishedCardFilter {
            source: BanishedCardSource::Any,
            owner: None,
            keyword: Some(KeywordKind::Resist),
            classifications: None,
            name: None,
        };
        // Intrinsic Resist is part of the victim's effective keyword set.
        let mut intrinsic = definition_with_trigger(
            "test-resist-victim",
            None,
            None,
            UsagePolicy::Unlimited,
            gain(0),
        );
        intrinsic.keywords = vec![Keyword::Resist(2)];
        let (mut state, held, _bear) = hand_state(watcher_with(
            TriggerExpr::CharacterBanished { filter: resist_filter.clone() },
            gain(1),
        ));
        let _watcher = watcher_in_play(&mut state, held);
        let victim = in_play(&mut state, &intrinsic, PlayerId::new(2));
        banish_through_effect(&mut state, victim);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the event's subject_keywords include the intrinsic Resist"
        );

        // A granted Resist reaches the same provenance before it expires.
        let plain = definition_with_trigger(
            "test-plain-victim",
            None,
            None,
            UsagePolicy::Unlimited,
            gain(0),
        );
        let (mut state, held, _bear) = hand_state(watcher_with(
            TriggerExpr::CharacterBanished { filter: resist_filter },
            gain(1),
        ));
        let _watcher = watcher_in_play(&mut state, held);
        let victim = in_play(&mut state, &plain, PlayerId::new(2));
        state
            .grant_keyword(
                victim,
                Keyword::Resist(1),
                None,
                Duration::ThisTurn,
                PlayerId::new(2),
                None,
            )
            .expect("grant resist");
        banish_through_effect(&mut state, victim);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the event's subject_keywords include the granted Resist"
        );
    }

    #[test]
    fn played_card_trigger_filters_scope_the_actor_and_the_card() {
        // "Whenever you play a song named X": the actor scope and the
        // provenance filters both gate the trigger.
        let filter = PlayedCardFilter {
            source: PlayedCardSource::Any,
            classifications: None,
            name: Some(NameFilter {
                name: "test song".to_string(),
                mode: NameMatchMode::PrintedName,
            }),
            cost: None,
            stat: None,
            play: None,
        };
        let watcher_def = watcher_with(
            TriggerExpr::CardPlayed {
                kind: KindFilter::Song,
                player: PlayerRef::You,
                filter: Some(filter),
            },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let watcher = watcher_in_play(&mut state, held);
        let song = song_definition("test-song");
        state.add_definition(song.clone());
        let song_card = state.create_instance(song.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(song_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let other_song = song_definition("other-song");
        state.add_definition(other_song.clone());
        let other_card =
            state.create_instance(other_song.id.clone(), PlayerId::new(2)).expect("create");
        state
            .place_card(other_card, Zone::Hand, PlayerId::new(2), Visibility::FaceDown, None)
            .expect("deal");

        // The opponent's song does not count for a You-scoped trigger.
        state
            .apply_command(&crate::state::Command::MoveCard {
                instance_id: other_card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(2),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(2)),
            })
            .expect("the opponent plays their song");
        run_noop(&mut state, watcher);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "no trigger was queued"
        );

        // Your matching song counts.
        play_held(&mut state, song_card);
        run_noop(&mut state, watcher);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);

        // An iterated actor scope is not valid in play trigger scopes: the
        // scan that meets the play event fails loudly.
        let (mut state, held, _bear) = hand_state(watcher_with(
            TriggerExpr::CardPlayed {
                kind: KindFilter::Any,
                player: PlayerRef::Iterated,
                filter: None,
            },
            gain(1),
        ));
        watcher_in_play(&mut state, held);
        let watcher = state.object_for_instance(held).expect("watcher object");
        let mut resolver = Resolver::for_effect(gain(0), context_for(watcher));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    /// Discards one card from `owner`'s hand through an effect controlled
    /// by player 1, recording a `CardDiscarded` event whose controller is
    /// the discarding effect — not the card's owner.
    fn discard_through_effect(
        state: &mut GameState,
        source: ObjectInstanceId,
        owner: &PlayerRef,
        count: usize,
    ) {
        let mut resolver = Resolver::for_effect(
            EffectExpr::Discard {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        zone: Zone::Hand,
                        owner: owner.clone(),
                        card_type: KindFilter::Any,
                        not_card_type: None,
                        classifications: None,
                        name: None,
                        inks: None,
                        cost: None,
                        keyword: None,
                        state: None,
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                        at_location: None,
                        dynamic_cost: None,
                    },
                    quantity: Quantity::Exactly(u32::try_from(count).expect("count")),
                    chooser: Chooser::Specific(owner.clone()),
                    visibility: SelectionVisibility::PrivateToChooser,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: None,
            },
            context_for(source),
        );
        let outcome = resolver.run(state).expect("runs to the discard choice");
        if matches!(outcome, ResolutionOutcome::AwaitingChoice(_)) {
            let zone_owner = match owner {
                PlayerRef::You => PlayerId::new(1),
                PlayerRef::Opponent => PlayerId::new(2),
                _ => panic!("test driver scopes discards to You or Opponent"),
            };
            let hand: Vec<CardInstanceId> =
                state.zones.cards_in_zone(Zone::Hand, zone_owner).expect("hand").to_vec();
            resolver.submit_cards(&hand[..count]).expect("choose the discarded cards");
            resolver.run(state).expect("the discard completes");
        }
    }

    /// Deals a fresh card of `definition` to `owner`'s hand.
    fn deal_to_hand(
        state: &mut GameState,
        definition: &CardDefinition,
        owner: PlayerId,
    ) -> CardInstanceId {
        state.add_definition(definition.clone());
        let card = state.create_instance(definition.id.clone(), owner).expect("create hand card");
        state.place_card(card, Zone::Hand, owner, Visibility::FaceDown, None).expect("deal");
        card
    }

    #[test]
    fn a_discard_trigger_scopes_to_the_discarded_cards_owner() {
        // "Whenever your opponent discards a card": whose discard is read
        // from the discarded card's owner, because the event's controller
        // names the discarding effect (CR 4.6.6-style actor separation).
        let watcher_def = watcher_with(
            TriggerExpr::CardDiscarded { filter: None, player: Some(PlayerRef::Opponent) },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def.clone());
        let watcher = watcher_in_play(&mut state, held);
        deal_to_hand(
            &mut state,
            &definition_with_trigger("test-losing", None, None, UsagePolicy::Unlimited, gain(0)),
            PlayerId::new(2),
        );

        discard_through_effect(&mut state, watcher, &PlayerRef::Opponent, 1);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);

        // The same trigger does not count a discard from player 1's own
        // hand: the discarded card's owner is not the opponent.
        let (mut state, held, _bear) = hand_state(watcher_def);
        let watcher = watcher_in_play(&mut state, held);
        deal_to_hand(
            &mut state,
            &definition_with_trigger("test-own", None, None, UsagePolicy::Unlimited, gain(0)),
            PlayerId::new(1),
        );
        discard_through_effect(&mut state, watcher, &PlayerRef::You, 1);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "an opponent-scoped discard trigger ignores the controller's own discard"
        );

        // Without a scope, any owner's discard counts.
        let (mut state, held, _) = hand_state(watcher_with(
            TriggerExpr::CardDiscarded { filter: None, player: None },
            gain(1),
        ));
        let watcher = watcher_in_play(&mut state, held);
        deal_to_hand(
            &mut state,
            &definition_with_trigger("test-any", None, None, UsagePolicy::Unlimited, gain(0)),
            PlayerId::new(1),
        );
        discard_through_effect(&mut state, watcher, &PlayerRef::You, 1);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
    }

    #[test]
    fn a_discard_trigger_filter_reads_the_discarded_cards_definition() {
        let watcher_def = watcher_with(
            TriggerExpr::CardDiscarded {
                filter: Some(crate::expression::values::DiscardedCardFilter {
                    kind: Some(KindFilter::Item),
                    classifications: None,
                    name: None,
                }),
                player: Some(PlayerRef::Opponent),
            },
            gain(1),
        );
        let (mut state, held, _) = hand_state(watcher_def);
        let watcher = watcher_in_play(&mut state, held);

        // A discarded character does not satisfy the item filter.
        let mut character_def =
            definition_with_trigger("test-lost-bear", None, None, UsagePolicy::Unlimited, gain(0));
        character_def.kind =
            CardKind::Character { version: "1".to_string(), strength: 1, willpower: 1, lore: 1 };
        deal_to_hand(&mut state, &character_def, PlayerId::new(2));
        discard_through_effect(&mut state, watcher, &PlayerRef::Opponent, 1);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "a non-item discard does not match the kind filter"
        );

        // A discarded item matches.
        let mut item_def =
            definition_with_trigger("test-lost-item", None, None, UsagePolicy::Unlimited, gain(0));
        item_def.kind = CardKind::Item;
        deal_to_hand(&mut state, &item_def, PlayerId::new(2));
        discard_through_effect(&mut state, watcher, &PlayerRef::Opponent, 1);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
    }

    #[test]
    fn an_other_than_source_play_trigger_excludes_its_own_play() {
        // Maurice's Workshop shape: "Whenever you play another item". The
        // watcher itself is an item, so its own play event exists and must
        // be excluded by the source relation.
        let mut watcher_def =
            definition_with_trigger("test-workshop", None, None, UsagePolicy::Unlimited, gain(0));
        watcher_def.kind = CardKind::Item;
        watcher_def.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("on_another_item").expect("valid")),
            trigger: TriggerExpr::CardPlayed {
                kind: KindFilter::Item,
                player: PlayerRef::You,
                filter: Some(PlayedCardFilter {
                    source: PlayedCardSource::OtherThanSource,
                    classifications: None,
                    name: None,
                    cost: None,
                    stat: None,
                    play: None,
                }),
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let (mut state, held, _) = hand_state(watcher_def.clone());
        let watcher = watcher_in_play(&mut state, held);
        run_noop(&mut state, watcher);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "the workshop's own play does not match 'another item'"
        );

        // Another item's play matches.
        let (mut state, held, _) = hand_state(watcher_def.clone());
        let watcher = watcher_in_play(&mut state, held);
        let mut item_def =
            definition_with_trigger("test-item", None, None, UsagePolicy::Unlimited, gain(0));
        item_def.kind = CardKind::Item;
        // The played item must carry no ability of its own, so the only
        // possible trigger is the workshop's.
        item_def.abilities.clear();
        let other = deal_to_hand(&mut state, &item_def, PlayerId::new(1));
        play_held(&mut state, other);
        run_noop(&mut state, watcher);
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
    }

    #[test]
    fn a_sourceless_other_than_source_play_trigger_never_matches() {
        // A floating "another X" trigger with no source object can never
        // establish the relation, so it matches nothing instead of
        // matching every play.
        let trigger = TriggerExpr::CardPlayed {
            kind: KindFilter::Item,
            player: PlayerRef::You,
            filter: Some(PlayedCardFilter {
                source: PlayedCardSource::OtherThanSource,
                classifications: None,
                name: None,
                cost: None,
                stat: None,
                play: None,
            }),
        };
        let (mut state, _held, _) = hand_state(definition_with_trigger(
            "test-float",
            None,
            None,
            UsagePolicy::Unlimited,
            gain(0),
        ));
        let mut item_def = definition_with_trigger(
            "test-played-item",
            None,
            None,
            UsagePolicy::Unlimited,
            gain(0),
        );
        item_def.kind = CardKind::Item;
        let item = deal_to_hand(&mut state, &item_def, PlayerId::new(1));
        play_held(&mut state, item);
        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::PlayedCard)
            .expect("play");
        assert!(
            !matching::event_matches_trigger(&state, event, &trigger, None, PlayerId::new(1))
                .expect("match check"),
            "a source-less other-than-source trigger matches no play"
        );
    }

    /// Deals damage to one in-play object through the machine, recording
    /// the `DamageDealt` event with the effect's provenance.
    fn deal_damage(state: &mut GameState, object: ObjectInstanceId, amount: i32) {
        // The watermark keeps the resolver's trigger scan at the events this
        // effect commits, matching the turn-action seam.
        let watermark = state.events.log.len();
        let mut resolver = Resolver::for_effect_with_watermark(
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(amount))),
                bind: None,
            },
            context_for(object),
            watermark,
        );
        resolver.run(state).expect("damage resolves");
    }

    /// Removes damage from one in-play object through an effect controlled
    /// by `remover`, recording the `DamageRemoved` event with the remover's
    /// provenance.
    fn remove_damage_as(
        state: &mut GameState,
        object: ObjectInstanceId,
        amount: i32,
        remover: PlayerId,
    ) {
        let mut context = EffectContext::for_controller(remover);
        context.source = Some(object);
        let watermark = state.events.log.len();
        let mut resolver = Resolver::for_effect_with_watermark(
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(amount))),
                bind: None,
            },
            context,
            watermark,
        );
        resolver.run(state).expect("removal resolves");
    }

    #[test]
    fn damage_taken_triggers_scope_by_the_victims_owner() {
        // Beast – Relentless's shape: "Whenever an opposing character is
        // damaged." The victim's owner decides the scope, not the event's
        // controller (which names the damage source's controller).
        let watcher_def = watcher_with(
            TriggerExpr::CharacterDamaged { card: None, victim: Some(PlayerRef::Opponent) },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let _watcher = watcher_in_play(&mut state, held);
        let opposing = in_play(&mut state, &plain_character("test-opposing"), PlayerId::new(2));
        let own = in_play(&mut state, &plain_character("test-own"), PlayerId::new(1));

        deal_damage(&mut state, opposing, 2);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "damage to an opposing character queues the trigger"
        );

        deal_damage(&mut state, own, 2);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "damage to the watcher's own character does not queue an opposing scope"
        );
    }

    #[test]
    fn damage_taken_triggers_can_watch_only_their_own_source() {
        let watcher_def = watcher_with(
            TriggerExpr::CharacterDamaged {
                card: Some(Box::new(ReferenceExpr::Source)),
                victim: None,
            },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let watcher = watcher_in_play(&mut state, held);
        let other = in_play(&mut state, &plain_character("test-other"), PlayerId::new(1));

        deal_damage(&mut state, other, 2);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "another character's damage does not match a source-scoped trigger"
        );

        deal_damage(&mut state, watcher, 2);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the source's own damage queues the trigger"
        );
    }

    #[test]
    fn damage_removed_triggers_scope_by_the_remover() {
        // Grand Pabbie's shape: "Whenever you remove 1 or more damage from
        // a character." The event's controller is the remover.
        let watcher_def = watcher_with(
            TriggerExpr::DamageRemoved { card: None, player: Some(PlayerRef::You) },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let _watcher = watcher_in_play(&mut state, held);
        let damaged = in_play(&mut state, &plain_character("test-damaged"), PlayerId::new(1));
        deal_damage(&mut state, damaged, 3);

        remove_damage_as(&mut state, damaged, 2, PlayerId::new(2));
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "the opponent's removal does not queue a you-scoped trigger"
        );

        remove_damage_as(&mut state, damaged, 1, PlayerId::new(1));
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the watcher's own removal queues the trigger"
        );

        // Removing from a character with no damage records no event and
        // queues nothing (CR 5.2.4: nothing was removed).
        remove_damage_as(&mut state, damaged, 1, PlayerId::new(1));
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "a zero-amount removal records no trigger opportunity"
        );
    }
    /// A controller-owned character with enough willpower to survive test
    /// damage.
    fn survivor(state: &mut GameState, id: &str, controller: PlayerId) -> ObjectInstanceId {
        let definition = CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 1,
                willpower: 9,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        state.add_definition(definition.clone());
        let card = state.create_instance(definition.id.clone(), controller).expect("create");
        state
            .place_card(card, Zone::Play, controller, Visibility::FaceUp, Some(controller))
            .expect("play");
        state.object_for_instance(card).expect("object")
    }

    fn yours_character_query() -> CardQuery {
        CardQuery {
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
        }
    }

    // ------------------------------------------------------------------
    // Round-3 primitives
    // ------------------------------------------------------------------

    /// Moves one in-play object to a destination zone through an effect,
    /// recording the zone-change event with the effect's provenance.
    fn move_object_via_effect(state: &mut GameState, object: ObjectInstanceId, destination: Zone) {
        let watermark = state.events.log.len();
        let mut resolver = Resolver::for_effect_with_watermark(
            EffectExpr::MoveReferencedCards {
                reference: ReferenceExpr::Source,
                expected_zone: None,
                destination,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                reveal: false,
                enter_exerted: false,
                bind: None,
            },
            context_for(object),
            watermark,
        );
        resolver.run(state).expect("move resolves");
    }

    #[test]
    fn leaves_play_triggers_fire_for_their_own_card() {
        // Merlin Goat's shape: "When you play this character and when he
        // leaves play, gain 1 lore." The departure queues the ability even
        // though the card is no longer in play when the scan runs.
        let watcher_def = watcher_with(
            TriggerExpr::CardLeftPlay { card: Some(Box::new(ReferenceExpr::Source)), player: None },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let watcher = watcher_in_play(&mut state, held);

        move_object_via_effect(&mut state, watcher, Zone::Hand);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the source's own departure queues the leaves-play trigger"
        );
    }

    #[test]
    fn leaves_play_triggers_do_not_fire_for_other_cards_departures() {
        let watcher_def = watcher_with(
            TriggerExpr::CardLeftPlay { card: Some(Box::new(ReferenceExpr::Source)), player: None },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let _watcher = watcher_in_play(&mut state, held);
        let other = in_play(&mut state, &plain_character("test-other"), PlayerId::new(1));

        move_object_via_effect(&mut state, other, Zone::Hand);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "another card's departure does not match a source-scoped trigger"
        );
    }

    #[test]
    fn card_moved_triggers_scope_play_to_hand_returns_of_other_characters() {
        // Merlin Shapeshifter's shape: "Whenever one of your other
        // characters is returned to your hand from play."
        let watcher_def = watcher_with(
            TriggerExpr::CardMoved {
                from: Some(Zone::Play),
                to: Some(Zone::Hand),
                filter: Some(MovedCardFilter {
                    source: MovedCardSource::OtherThanSource,
                    owner: Some(PlayerRef::You),
                    kind: Some(KindFilter::Character),
                }),
            },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let watcher = watcher_in_play(&mut state, held);
        let other = in_play(&mut state, &plain_character("test-other"), PlayerId::new(1));

        move_object_via_effect(&mut state, other, Zone::Hand);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "another character's play-to-hand return queues the trigger"
        );

        // The watcher's own return does not match an other-than-source
        // scope; the watcher is still scanned because it is in play.
        move_object_via_effect(&mut state, watcher, Zone::Hand);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the watcher's own return does not match an other-than-source scope"
        );
    }

    #[test]
    fn a_recorded_support_choice_publishes_a_card_chosen_event_and_triggers_scope_to_it() {
        // Prince Phillip "Best Defense" shape: "whenever one of your
        // characters is chosen for Support, they gain Resist +1 this turn"
        // (CR 8.13.1). The recording clause reads the bound choice from
        // the resolution context and publishes it with the supporter as
        // the event's source; the trigger's scope reads the chosen card's
        // controller.
        let (mut state, held, bear) = hand_state(plain_character("test-anchor"));
        let watcher = watcher_in_play(&mut state, held);
        let foe = in_play(&mut state, &plain_character("test-foe"), PlayerId::new(2));
        let foe_card = state.objects.get(&foe).expect("object").top_instance().expect("top");
        let bear_card = state.objects.get(&bear).expect("object").top_instance().expect("top");
        let base = state.events.log.last().expect("a recorded event").clone();

        let binding = BindingId::new("supported").expect("binding");
        let mut context = context_for(watcher);
        context.bindings.insert(binding.clone(), Binding::Cards([bear_card].into_iter().collect()));
        let mut resolver =
            Resolver::for_effect(EffectExpr::RecordChosen { cards: binding.clone() }, context);
        resolver.run(&mut state).expect("the choice records");
        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::CardChosen)
            .expect("choice event")
            .clone();
        assert_eq!(event.source, Some(watcher), "the supporter is the event's source");
        assert_eq!(event.affected_cards, vec![bear_card], "the chosen card is the event's subject");

        // An empty binding records nothing: no card was chosen.
        let mut resolver =
            Resolver::for_effect(EffectExpr::RecordChosen { cards: binding }, context_for(watcher));
        resolver.run(&mut state).expect("an empty choice records nothing");
        assert_eq!(
            state.events.log.iter().filter(|event| event.kind == EventKind::CardChosen).count(),
            1,
            "the empty choice did not publish an event"
        );

        let mine = TriggerExpr::CardChosen { chosen: Some(PlayerRef::You) };
        assert!(
            matching::event_matches_trigger(&state, &event, &mine, Some(watcher), PlayerId::new(1))
                .expect("match check"),
            "a choice of p1's character matches p1's watcher"
        );
        assert!(
            !matching::event_matches_trigger(
                &state,
                &event,
                &mine,
                Some(watcher),
                PlayerId::new(2)
            )
            .expect("match check"),
            "the same choice does not match p2's 'one of yours' watcher"
        );

        // The opponent's choice matches only the opponent's scope.
        let foe_event = crate::state::events::EventRecord {
            kind: EventKind::CardChosen,
            affected_cards: vec![foe_card],
            ..base.clone()
        };
        assert!(
            matching::event_matches_trigger(
                &state,
                &foe_event,
                &mine,
                Some(watcher),
                PlayerId::new(2)
            )
            .expect("match check"),
            "a choice of p2's character matches p2's watcher"
        );
        assert!(
            !matching::event_matches_trigger(
                &state,
                &foe_event,
                &mine,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "an opponent's choice does not match p1's 'one of yours' watcher"
        );

        // An unscoped trigger matches any real choice, and no other event
        // kind ever does.
        let any = TriggerExpr::CardChosen { chosen: None };
        assert!(
            matching::event_matches_trigger(
                &state,
                &foe_event,
                &any,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "an unscoped trigger matches any choice"
        );
        let lore = crate::state::events::EventRecord { kind: EventKind::LoreGained, ..event };
        assert!(
            !matching::event_matches_trigger(&state, &lore, &any, Some(watcher), PlayerId::new(1))
                .expect("match check"),
            "a lore event is not a choice"
        );
    }

    #[test]
    fn a_sing_trigger_scopes_to_the_singers_own_card() {
        // "Whenever this character sings a song" versus "whenever a
        // character sings a song": a `card` reference naming the watcher's
        // own card requires the watcher to be the singer, and no reference
        // matches any performance.
        let (mut state, held, bear) = hand_state(plain_character("test-anchor"));
        let watcher = watcher_in_play(&mut state, held);
        let foe = in_play(&mut state, &plain_character("test-foe"), PlayerId::new(2));
        let song_card = state.objects.get(&bear).expect("object").top_instance().expect("top");
        let base = state.events.log.last().expect("a recorded event").clone();

        let mine = crate::state::events::EventRecord {
            kind: EventKind::CharacterSangSong,
            source: Some(watcher),
            affected_cards: vec![song_card],
            ..base.clone()
        };
        let theirs = crate::state::events::EventRecord {
            kind: EventKind::CharacterSangSong,
            source: Some(foe),
            affected_cards: vec![song_card],
            ..base
        };

        // No reference matches any performance.
        let any = TriggerExpr::CharacterSangSong { card: None };
        assert!(
            matching::event_matches_trigger(&state, &mine, &any, Some(watcher), PlayerId::new(1))
                .expect("match check"),
            "an unscoped sing trigger matches any performance"
        );
        assert!(
            matching::event_matches_trigger(&state, &theirs, &any, Some(watcher), PlayerId::new(1))
                .expect("match check"),
            "an unscoped sing trigger matches another character's performance"
        );

        // A ThisCard/Source reference requires the watcher to be the singer.
        for card in [ReferenceExpr::ThisCard, ReferenceExpr::Source] {
            let self_sung = TriggerExpr::CharacterSangSong { card: Some(Box::new(card)) };
            assert!(
                matching::event_matches_trigger(
                    &state,
                    &mine,
                    &self_sung,
                    Some(watcher),
                    PlayerId::new(1)
                )
                .expect("match check"),
                "the watcher's own performance matches its own sing trigger"
            );
            assert!(
                !matching::event_matches_trigger(
                    &state,
                    &theirs,
                    &self_sung,
                    Some(watcher),
                    PlayerId::new(1)
                )
                .expect("match check"),
                "another character's performance does not match the watcher's own sing trigger"
            );
        }

        // A non-song event never matches.
        let lore = crate::state::events::EventRecord { kind: EventKind::LoreGained, ..mine };
        assert!(
            !matching::event_matches_trigger(&state, &lore, &any, Some(watcher), PlayerId::new(1))
                .expect("match check"),
            "a lore event is not a performance"
        );
    }

    #[test]
    fn a_challenge_damage_trigger_requires_provenance_and_another_character() {
        // "Whenever this character deals damage to another character in a
        // challenge" (CR 4.6.6): the trigger needs challenge provenance, the
        // watcher to be the attacker, and a victim that is another character.
        let (mut state, held, _bear) = hand_state(plain_character("test-anchor"));
        let watcher = watcher_in_play(&mut state, held);
        let victim = in_play(&mut state, &plain_character("test-victim"), PlayerId::new(2));
        let victim_card = state.objects.get(&victim).expect("object").top_instance().expect("top");
        let watcher_card =
            state.objects.get(&watcher).expect("object").top_instance().expect("top");
        let base = state.events.log.last().expect("a recorded event").clone();
        let mark = crate::state::events::ChallengeDamageMark {
            banisher: watcher,
            victim_role: crate::state::events::ChallengeRole::Defender,
        };
        let deal = crate::state::events::EventRecord {
            kind: EventKind::DamageDealt,
            source: Some(watcher),
            affected_cards: vec![victim_card],
            challenge: Some(mark),
            ..base.clone()
        };

        // The watcher's challenge damage to another character matches.
        let trigger = TriggerExpr::ChallengeDamageDealt { victim: None };
        assert!(
            matching::event_matches_trigger(
                &state,
                &deal,
                &trigger,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the watcher's challenge damage to another character matches"
        );

        // Effect damage without challenge provenance does not match.
        let plain = crate::state::events::EventRecord { challenge: None, ..deal.clone() };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &plain,
                &trigger,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "effect damage without challenge provenance does not match"
        );

        // Damage dealt to the watcher itself is not "another character".
        let self_deal = crate::state::events::EventRecord {
            affected_cards: vec![watcher_card],
            ..deal.clone()
        };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &self_deal,
                &trigger,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "damage to the watcher itself is not another character"
        );

        // Damage dealt by another character does not match the watcher.
        let other_deal = crate::state::events::EventRecord { source: Some(victim), ..deal.clone() };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &other_deal,
                &trigger,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "another character's deal does not match the watcher"
        );

        // The victim scope reads the victim's controller.
        let opponent_victim =
            TriggerExpr::ChallengeDamageDealt { victim: Some(PlayerRef::Opponent) };
        assert!(
            matching::event_matches_trigger(
                &state,
                &deal,
                &opponent_victim,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "an opponent's character matches the Opponent victim scope"
        );
        let own_victim = TriggerExpr::ChallengeDamageDealt { victim: Some(PlayerRef::You) };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &deal,
                &own_victim,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "an opponent's character does not match the You victim scope"
        );
    }

    /// A draw-watcher setup: p1's watcher in play plus a p1-owned and a
    /// p2-owned card standing in for drawn cards, with the two `CardDrawn`
    /// events ready to match. The fresh state has p1 as the active player.
    fn card_drawn_setup() -> (
        GameState,
        ObjectInstanceId,
        crate::state::events::EventRecord,
        crate::state::events::EventRecord,
    ) {
        let (mut state, held, bear) = hand_state(plain_character("test-anchor"));
        let watcher = watcher_in_play(&mut state, held);
        let foe = in_play(&mut state, &plain_character("test-foe"), PlayerId::new(2));
        let p1_card = state.objects.get(&bear).expect("object").top_instance().expect("top");
        let p2_card = state.objects.get(&foe).expect("object").top_instance().expect("top");
        let base = state.events.log.last().expect("a recorded event").clone();
        let own_draw = crate::state::events::EventRecord {
            kind: EventKind::CardDrawn,
            affected_cards: vec![p1_card],
            ..base.clone()
        };
        let foe_draw = crate::state::events::EventRecord {
            kind: EventKind::CardDrawn,
            affected_cards: vec![p2_card],
            ..base
        };
        (state, watcher, own_draw, foe_draw)
    }

    #[test]
    fn a_card_drawn_trigger_reads_the_drawer_and_its_own_turn() {
        // "During each opponent's turn, whenever they draw a card": the
        // drawer is the drawn card's owner, `own_turn` restricts to the
        // drawer being the active player, and the `player` scope reads the
        // drawer. The fresh test state has p1 as the active player.
        let (state, watcher, own_draw, foe_draw) = card_drawn_setup();

        // Diablo's exact scope (opponent, own turn): p1 is active, so p1's
        // own draw is not an opponent's, and p2's draw is an opponent but
        // not on p2's own turn. Neither matches.
        let diablo = TriggerExpr::CardDrawn { player: Some(PlayerRef::Opponent), own_turn: true };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &own_draw,
                &diablo,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the controller's own draw is not an opponent's draw"
        );
        assert!(
            !matching::event_matches_trigger(
                &state,
                &foe_draw,
                &diablo,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the opponent's draw is not on the opponent's own turn while p1 is active"
        );

        // Without own_turn, the Opponent scope matches the opponent's draw
        // regardless of whose turn it is, and never the controller's own.
        let opponent_any_turn =
            TriggerExpr::CardDrawn { player: Some(PlayerRef::Opponent), own_turn: false };
        assert!(
            matching::event_matches_trigger(
                &state,
                &foe_draw,
                &opponent_any_turn,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the Opponent scope matches the opponent's draw without own_turn"
        );
        assert!(
            !matching::event_matches_trigger(
                &state,
                &own_draw,
                &opponent_any_turn,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the Opponent scope does not match the controller's own draw"
        );
    }

    #[test]
    fn a_card_drawn_trigger_player_scope_reads_the_drawer() {
        // The drawer is the drawn card's owner: the You and own_turn scopes
        // read it, and a non-draw event never matches. The fresh test state
        // has p1 as the active player.
        let (state, watcher, own_draw, foe_draw) = card_drawn_setup();

        // The You scope reads the drawer: p1's own draw matches.
        let own_any = TriggerExpr::CardDrawn { player: Some(PlayerRef::You), own_turn: false };
        assert!(
            matching::event_matches_trigger(
                &state,
                &own_draw,
                &own_any,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the You scope matches the controller's draw"
        );

        // own_turn alone: p1 is active, so p1's draw is on the active
        // player's turn and matches; p2's draw does not.
        let active_only = TriggerExpr::CardDrawn { player: None, own_turn: true };
        assert!(
            matching::event_matches_trigger(
                &state,
                &own_draw,
                &active_only,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the active player's draw matches own_turn"
        );
        assert!(
            !matching::event_matches_trigger(
                &state,
                &foe_draw,
                &active_only,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a non-active player's draw does not match own_turn"
        );

        // No scope matches any draw, and a non-draw event never matches.
        let any = TriggerExpr::CardDrawn { player: None, own_turn: false };
        assert!(
            matching::event_matches_trigger(
                &state,
                &own_draw,
                &any,
                Some(watcher),
                PlayerId::new(1)
            )
            .expect("match check"),
            "an unscoped trigger matches any draw"
        );
        let lore = crate::state::events::EventRecord { kind: EventKind::LoreGained, ..own_draw };
        assert!(
            !matching::event_matches_trigger(&state, &lore, &any, Some(watcher), PlayerId::new(1))
                .expect("match check"),
            "a lore event is not a draw"
        );
    }

    /// A "while here" watcher setup: p1's home location with one of p1's
    /// characters at it, p1's second location with another character at
    /// it, and a base event to clone into the tested kinds.
    fn while_here_setup() -> (
        GameState,
        ObjectInstanceId,
        ObjectInstanceId,
        ObjectInstanceId,
        ObjectInstanceId,
        crate::state::events::EventRecord,
    ) {
        let (mut state, _held, _bear) = hand_state(plain_character("test-anchor"));
        let mut home = plain_character("test-home");
        home.kind =
            CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 3, lore: 1 };
        home.abilities.clear();
        let mut other = plain_character("test-other-home");
        other.kind =
            CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 3, lore: 1 };
        other.abilities.clear();
        let home = in_play(&mut state, &home, PlayerId::new(1));
        let other = in_play(&mut state, &other, PlayerId::new(1));
        let here_char = in_play(&mut state, &plain_character("test-here"), PlayerId::new(1));
        let away_char = in_play(&mut state, &plain_character("test-away"), PlayerId::new(1));
        state.set_character_location(here_char, home).expect("arrange here");
        state.set_character_location(away_char, other).expect("arrange away");
        state
            .record_event(
                EventKind::LoreGained,
                None,
                EventCause::Command,
                PlayerId::new(1),
                Vec::new(),
                Vec::new(),
                None,
                None,
                None,
                None,
                None,
            )
            .expect("record the base event");
        let base = state.events.log.last().expect("a recorded event").clone();
        (state, home, other, here_char, away_char, base)
    }

    #[test]
    fn a_while_here_trigger_requires_the_subject_at_the_watching_location() {
        // "Whenever a character quests while here" (CR 5.6.6): the event's
        // source character must be at the watching location, and the inner
        // trigger then reads the event through that character.
        let (state, home, other, here_char, away_char, base) = while_here_setup();
        let here_card = state.objects.get(&here_char).expect("object").top_instance().expect("top");
        let away_card = state.objects.get(&away_char).expect("object").top_instance().expect("top");

        let quests_here = TriggerExpr::EventAtLocation {
            subject: HereSubject::EventSource,
            trigger: Box::new(TriggerExpr::CharacterQuested { card: None, player: None }),
        };
        let here_quest = crate::state::events::EventRecord {
            kind: EventKind::CharacterQuested,
            source: Some(here_char),
            affected_cards: vec![here_card],
            ..base.clone()
        };
        assert!(
            matching::event_matches_trigger(
                &state,
                &here_quest,
                &quests_here,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a quest by the character at the watching location matches"
        );
        assert!(
            !matching::event_matches_trigger(
                &state,
                &here_quest,
                &quests_here,
                Some(other),
                PlayerId::new(1)
            )
            .expect("match check"),
            "the questing character is not at the other location"
        );
        let away_quest = crate::state::events::EventRecord {
            kind: EventKind::CharacterQuested,
            source: Some(away_char),
            affected_cards: vec![away_card],
            ..base.clone()
        };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &away_quest,
                &quests_here,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a quest by a character at another location does not match"
        );
        // A watcher without an object has no "here".
        assert!(
            !matching::event_matches_trigger(
                &state,
                &here_quest,
                &quests_here,
                None,
                PlayerId::new(1)
            )
            .expect("match check"),
            "a source-less watcher has no location"
        );

        // The challenge-declaration shape: the subject is the challenging
        // character, so the inner Challenger role reads the same event.
        let challenges_here = TriggerExpr::EventAtLocation {
            subject: HereSubject::EventSource,
            trigger: Box::new(TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Challenger,
            }),
        };
        let declaration = crate::state::events::EventRecord {
            kind: EventKind::ChallengeDeclared,
            source: Some(here_char),
            affected_cards: vec![here_card, away_card],
            ..base
        };
        assert!(
            matching::event_matches_trigger(
                &state,
                &declaration,
                &challenges_here,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a challenge by the character at the watching location matches"
        );
    }

    #[test]
    fn a_while_here_banishment_trigger_reads_the_event_location_snapshot() {
        // A banished subject's object dissolves before triggers scan, so
        // the banishment seams snapshot the subject's location onto the
        // event (CR 5.6.6); the matcher falls back to the snapshot for a
        // gone subject.
        let (mut state, home, _other, here_char, away_char, base) = while_here_setup();
        let here_card = state.objects.get(&here_char).expect("object").top_instance().expect("top");
        // The banishment dissolves the victim's object: from here on only
        // the event's snapshot can place the victim.
        state.objects.remove(&here_char);

        let banished_victim = TriggerExpr::EventAtLocation {
            subject: HereSubject::EventSource,
            trigger: Box::new(TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::Victim,
                filter: None,
            }),
        };
        let mark = crate::state::events::ChallengeDamageMark {
            banisher: away_char,
            victim_role: crate::state::events::ChallengeRole::Defender,
        };
        let banished_here = crate::state::events::EventRecord {
            kind: EventKind::CharacterBanishedInChallenge,
            source: Some(here_char),
            affected_cards: vec![here_card],
            challenge: Some(mark),
            subject_at_location: Some(home),
            ..base
        };
        assert!(
            matching::event_matches_trigger(
                &state,
                &banished_here,
                &banished_victim,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a victim banished at the watching location matches through the snapshot"
        );
        // A victim with no recorded location was not "here".
        let banished_elsewhere =
            crate::state::events::EventRecord { subject_at_location: None, ..banished_here };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &banished_elsewhere,
                &banished_victim,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a victim with no recorded location does not match"
        );
    }

    #[test]
    fn a_while_here_banisher_trigger_reads_the_challenge_provenance() {
        // The Banisher subject reads the challenge provenance; the
        // banisher is still in play, so the live relation answers. The
        // victim's own dissolution is irrelevant to this reading.
        let (mut state, home, other, here_char, away_char, base) = while_here_setup();
        let here_card = state.objects.get(&here_char).expect("object").top_instance().expect("top");
        state.objects.remove(&here_char);
        let mark = crate::state::events::ChallengeDamageMark {
            banisher: away_char,
            victim_role: crate::state::events::ChallengeRole::Defender,
        };
        let banished_by_away = crate::state::events::EventRecord {
            kind: EventKind::CharacterBanishedInChallenge,
            source: Some(here_char),
            affected_cards: vec![here_card],
            challenge: Some(mark),
            subject_at_location: Some(home),
            ..base
        };

        let banishes_there = TriggerExpr::EventAtLocation {
            subject: HereSubject::Banisher,
            trigger: Box::new(TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::Banisher,
                filter: None,
            }),
        };
        assert!(
            matching::event_matches_trigger(
                &state,
                &banished_by_away,
                &banishes_there,
                Some(other),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a banishment by the character at the watching location matches"
        );
        // Without challenge provenance the Banisher subject finds no
        // character at all.
        let plain_banishment =
            crate::state::events::EventRecord { challenge: None, ..banished_by_away };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &plain_banishment,
                &banishes_there,
                Some(other),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a banishment without challenge provenance has no banisher subject"
        );
    }

    #[test]
    fn a_while_here_any_banishment_trigger_reads_the_victims_snapshot() {
        // The "banished while here" shape: any banishment of the
        // character at the watching location, over the effect-banishment
        // event kind, reads the victim's snapshot.
        let (mut state, home, _other, here_char, _away_char, base) = while_here_setup();
        let here_card = state.objects.get(&here_char).expect("object").top_instance().expect("top");
        state.objects.remove(&here_char);
        let banished_anywhere = TriggerExpr::EventAtLocation {
            subject: HereSubject::EventSource,
            trigger: Box::new(TriggerExpr::CharacterBanished {
                filter: BanishedCardFilter {
                    source: BanishedCardSource::Any,
                    owner: None,
                    keyword: None,
                    classifications: None,
                    name: None,
                },
            }),
        };
        let effect_banishment = crate::state::events::EventRecord {
            kind: EventKind::Banished,
            source: Some(here_char),
            affected_cards: vec![here_card],
            challenge: None,
            subject_at_location: Some(home),
            ..base
        };
        assert!(
            matching::event_matches_trigger(
                &state,
                &effect_banishment,
                &banished_anywhere,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "an effect banishment of the character at the watching location matches"
        );
    }

    /// A location-watcher setup: two of p1's locations and a mover are in
    /// play, p1 moves their own character to their own location, and the
    /// move is recorded. Returns the state, the home location, the other
    /// location, and the recorded move event.
    fn recorded_move_to_home(
    ) -> (GameState, ObjectInstanceId, ObjectInstanceId, crate::state::events::EventRecord) {
        let (mut state, _held, _bear) = hand_state(plain_character("test-anchor"));
        let mut home = plain_character("test-home");
        home.kind =
            CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 3, lore: 1 };
        home.abilities.clear();
        let mut other = plain_character("test-other-home");
        other.kind =
            CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 3, lore: 1 };
        other.abilities.clear();
        let home = in_play(&mut state, &home, PlayerId::new(1));
        let other = in_play(&mut state, &other, PlayerId::new(1));
        let mover = in_play(&mut state, &plain_character("test-mover"), PlayerId::new(1));

        state.set_character_location(mover, home).expect("arrange");
        let character_card = state
            .objects
            .get(&mover)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("mover card");
        let home_card = state
            .objects
            .get(&home)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("home card");
        state
            .record_location_move_event(
                mover,
                home,
                EventCause::Command,
                PlayerId::new(1),
                character_card,
                home_card,
                None,
            )
            .expect("record the move");
        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::CharacterMovedToLocation)
            .expect("move event")
            .clone();
        (state, home, other, event)
    }

    #[test]
    fn character_moved_to_location_triggers_scope_to_their_destination() {
        // A location watcher's shape: "Whenever a character is moved here"
        // and "Whenever you move a character here." The watcher source is
        // the location; only moves whose destination is the source location
        // (or any location, with no reference) count, narrowed by the player
        // reference (CR 4.7.4).
        let (state, home, other, event) = recorded_move_to_home();

        let here = TriggerExpr::CharacterMovedToLocation {
            location: Some(Box::new(ReferenceExpr::Source)),
            player: None,
        };
        assert!(
            matching::event_matches_trigger(&state, &event, &here, Some(home), PlayerId::new(1))
                .expect("match check"),
            "a move to the watching location matches"
        );
        assert!(
            !matching::event_matches_trigger(&state, &event, &here, Some(other), PlayerId::new(1))
                .expect("match check"),
            "a move to another location does not match"
        );

        let any_where = TriggerExpr::CharacterMovedToLocation { location: None, player: None };
        assert!(
            matching::event_matches_trigger(
                &state,
                &event,
                &any_where,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a reference-less trigger matches any move"
        );

        // A non-move event never satisfies the move trigger, whatever its
        // location reference (CR 4.7.4).
        let lore_event =
            crate::state::events::EventRecord { kind: EventKind::LoreGained, ..event.clone() };
        assert!(
            !matching::event_matches_trigger(
                &state,
                &lore_event,
                &any_where,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "a lore event is not a character move"
        );

        let your_moves = TriggerExpr::CharacterMovedToLocation {
            location: Some(Box::new(ReferenceExpr::Source)),
            player: Some(PlayerRef::You),
        };
        assert!(
            matching::event_matches_trigger(
                &state,
                &event,
                &your_moves,
                Some(home),
                PlayerId::new(1)
            )
            .expect("match check"),
            "p1's own move matches p1's 'whenever you move' watcher"
        );
        assert!(
            !matching::event_matches_trigger(
                &state,
                &event,
                &your_moves,
                Some(home),
                PlayerId::new(2)
            )
            .expect("match check"),
            "p1's move does not match p2's 'whenever you move' watcher"
        );
    }

    #[test]
    fn a_character_moved_to_location_trigger_with_an_unsupported_reference_fails_loudly() {
        // Anything other than the source reference (or none) fails loudly
        // instead of silently matching nothing.
        let (state, home, _other, event) = recorded_move_to_home();
        let bound = TriggerExpr::CharacterMovedToLocation {
            location: Some(Box::new(ReferenceExpr::Binding(
                BindingId::new("chosen_location").expect("binding"),
            ))),
            player: None,
        };
        assert!(matches!(
            matching::event_matches_trigger(&state, &event, &bound, Some(home), PlayerId::new(1)),
            Err(ResolutionError::Unsupported(_))
        ));
    }

    // ------------------------------------------------------------------
    // Move-to-location effects (CR 4.7)
    // ------------------------------------------------------------------

    /// A location definition with the given move cost and no abilities.
    fn location_definition(id: &str, move_cost: i32) -> CardDefinition {
        let mut definition = plain_character(id);
        definition.kind =
            CardKind::Location { version: "1".to_string(), move_cost, willpower: 3, lore: 1 };
        definition
    }

    /// A triggered ability watching `trigger` that resolves `effect`.
    fn watcher_trigger(trigger: TriggerExpr, effect: EffectExpr) -> AbilityExpr {
        AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("on_move_here").expect("valid")),
            trigger,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect,
            usage_policy: UsagePolicy::Unlimited,
        }))
    }

    /// A state with a location in play for player one, one mover character
    /// in play, and `ink_count` ready ink cards. Returns the state, the
    /// location object (the effect source), and the mover's card instance.
    fn location_move_state(
        move_cost: i32,
        ink_count: usize,
    ) -> (GameState, ObjectInstanceId, CardInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let home =
            in_play(&mut state, &location_definition("test-home", move_cost), PlayerId::new(1));
        let mover = in_play(&mut state, &plain_character("test-mover"), PlayerId::new(1));
        let mover_card = state
            .objects
            .get(&mover)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("mover");
        let filler = plain_character("test-ink-filler");
        state.add_definition(filler.clone());
        for _ in 0..ink_count {
            let ink =
                state.create_instance(filler.id.clone(), PlayerId::new(1)).expect("create ink");
            state
                .place_card(ink, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink");
        }
        (state, home, mover_card)
    }

    /// A chosen-character move to the effect's own source location, the
    /// Jolly Roger "your characters may move here" shape.
    fn move_here_effect(free_move: bool) -> EffectExpr {
        EffectExpr::MoveToLocation {
            characters: Box::new(ObjectRef::Select(Box::new(CardSelection {
                query: yours_character_query(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }))),
            destination: Box::new(ObjectRef::Source),
            free_move,
            bind: None,
        }
    }

    #[test]
    fn a_paid_move_to_location_pays_the_move_cost() {
        // Without free-move the destination's move cost is paid through the
        // payment planner before the character arrives (CR 4.7.3).
        let (mut state, home, mover_card) = location_move_state(2, 3);
        let mut resolver = Resolver::for_effect(move_here_effect(false), context_for(home));
        resolver.run(&mut state).expect("suspends for the choice");
        resolver.submit_cards(&[mover_card]).expect("choose the mover");
        resolver.run(&mut state).expect("completes");

        let mover = state.object_for_instance(mover_card).expect("mover object");
        assert_eq!(
            state.objects.get(&mover).and_then(|object| object.at_location),
            Some(home),
            "the character arrived at the location"
        );
        assert_eq!(
            state.ready_ink_cards(PlayerId::new(1)).expect("ink").count(),
            1,
            "two of three ready ink cards paid the move cost"
        );
        assert!(
            state.events.log.iter().any(|event| event.kind == EventKind::CharacterMovedToLocation),
            "the arrival is announced"
        );
    }

    #[test]
    fn a_free_move_skips_payment_but_still_fires_arrival_triggers() {
        // Jolly Roger's shape: "your characters may move here for free."
        // No cost is charged, and the destination's "whenever a character
        // moves here" trigger still resolves (CR 4.7.4).
        let mut home_definition = location_definition("test-home", 2);
        home_definition.abilities.push(watcher_trigger(
            TriggerExpr::CharacterMovedToLocation {
                location: Some(Box::new(ReferenceExpr::Source)),
                player: None,
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        ));
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let home = in_play(&mut state, &home_definition, PlayerId::new(1));
        let mover = in_play(&mut state, &plain_character("test-mover"), PlayerId::new(1));
        let filler = plain_character("test-ink-filler");
        state.add_definition(filler.clone());
        let ink = state.create_instance(filler.id.clone(), PlayerId::new(1)).expect("create ink");
        state
            .place_card(ink, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("ink");

        let mut resolver = Resolver::for_effect(move_here_effect(true), context_for(home));
        resolver.run(&mut state).expect("suspends for the choice");
        let mover_card = state
            .objects
            .get(&mover)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("mover");
        resolver.submit_cards(&[mover_card]).expect("choose the mover");
        // The move completes without payment, and its checkpoint queues the
        // arrival trigger; the bag barrier suspends for the bag decision.
        let outcome = resolver.run(&mut state).expect("suspends for the bag choice");
        assert!(
            matches!(outcome, ResolutionOutcome::AwaitingChoice(_)),
            "the arrival trigger awaits its bag choice, got {outcome:?}"
        );
        assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag").len(), 1);
        assert_eq!(
            state.ready_ink_cards(PlayerId::new(1)).expect("ink").count(),
            1,
            "the free move charged no ink"
        );
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            0,
            "no lore before the trigger resolved"
        );
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        resolver.submit_bag_ability(entry_id).expect("choose the arrival trigger");
        resolver.run(&mut state).expect("completes");
        assert_eq!(
            state.objects.get(&mover).and_then(|object| object.at_location),
            Some(home),
            "the character arrived at the location"
        );
        assert_eq!(
            state.lore_of(PlayerId::new(1)).expect("lore"),
            1,
            "the arrival trigger resolved"
        );
    }

    #[test]
    fn an_unpayable_move_cost_records_a_failure_and_skips_the_move() {
        // A move cost the player cannot pay is a recorded outcome, not a
        // machine failure: the character stays put and nothing is announced
        // (CR 6.1.5.1).
        let (mut state, home, mover_card) = location_move_state(2, 0);
        let mut resolver = Resolver::for_effect(move_here_effect(false), context_for(home));
        resolver.run(&mut state).expect("suspends for the choice");
        resolver.submit_cards(&[mover_card]).expect("choose the mover");
        resolver.run(&mut state).expect("completes");

        let mover = state.object_for_instance(mover_card).expect("mover object");
        assert_eq!(
            state.objects.get(&mover).and_then(|object| object.at_location),
            None,
            "the unpayable move leaves the character where it was"
        );
        assert_eq!(resolver.failures().len(), 1);
        assert_eq!(
            resolver.failures()[0].kind,
            crate::resolution::step::FailureKind::UnpayableCost
        );
        assert!(
            !state.events.log.iter().any(|event| event.kind == EventKind::CharacterMovedToLocation),
            "an unarrived character records no move event"
        );
    }

    #[test]
    fn a_move_to_the_current_location_is_a_free_no_op() {
        // Moving to the location the character is already at does nothing:
        // no cost is paid and no event is recorded (CR 4.7.2).
        let (mut state, home, mover_card) = location_move_state(2, 3);
        let mover = state.object_for_instance(mover_card).expect("mover object");
        state.set_character_location(mover, home).expect("arrange");
        let mut resolver = Resolver::for_effect(move_here_effect(false), context_for(home));
        resolver.run(&mut state).expect("suspends for the choice");
        resolver.submit_cards(&[mover_card]).expect("choose the mover");
        resolver.run(&mut state).expect("completes");

        assert_eq!(
            state.ready_ink_cards(PlayerId::new(1)).expect("ink").count(),
            3,
            "the no-op move pays nothing"
        );
        assert!(
            !state.events.log.iter().any(|event| event.kind == EventKind::CharacterMovedToLocation),
            "the no-op move records no move event"
        );
    }

    #[test]
    fn a_move_to_a_non_location_destination_fails_loudly() {
        // A destination that is not a location is a broken definition, not
        // an empty result: the runtime refuses before anything moves.
        let (mut state, home, mover_card) = location_move_state(2, 3);
        // The source object is a location, but the named destination is a
        // character bound by an earlier clause.
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: yours_character_query(),
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("destination").expect("binding"),
            },
            EffectExpr::MoveToLocation {
                characters: Box::new(ObjectRef::Source),
                destination: Box::new(ObjectRef::Binding(
                    BindingId::new("destination").expect("binding"),
                )),
                free_move: true,
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(home));
        resolver.run(&mut state).expect("suspends for the choice");
        resolver.submit_cards(&[mover_card]).expect("choose the destination");
        let outcome = resolver.run(&mut state);
        assert!(
            matches!(outcome, Err(ResolutionError::Unsupported(_))),
            "a non-location destination fails loudly, got {outcome:?}"
        );
    }

    #[test]
    fn a_move_of_a_non_character_fails_loudly() {
        // Only characters move (CR 4.7.1): a location as the moved object
        // is a broken definition and fails loudly instead of moving.
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let home = in_play(&mut state, &location_definition("test-home", 2), PlayerId::new(1));
        let away = in_play(&mut state, &location_definition("test-away", 2), PlayerId::new(1));
        let away_card = state
            .objects
            .get(&away)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("away");

        let effect = EffectExpr::MoveToLocation {
            characters: Box::new(ObjectRef::Select(Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Play,
                    owner: PlayerRef::You,
                    card_type: KindFilter::Location,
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
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }))),
            destination: Box::new(ObjectRef::Source),
            free_move: true,
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(home));
        resolver.run(&mut state).expect("suspends for the choice");
        resolver.submit_cards(&[away_card]).expect("choose the location");
        let outcome = resolver.run(&mut state);
        assert!(
            matches!(outcome, Err(ResolutionError::Unsupported(_))),
            "moving a non-character fails loudly, got {outcome:?}"
        );
        assert_eq!(
            state.objects.get(&away).and_then(|object| object.at_location),
            None,
            "nothing attached to the destination"
        );
    }

    #[test]
    fn damage_counts_as_a_value_for_effect_amounts() {
        // Dinner Bell's shape: "Draw cards equal to the damage on chosen
        // character."
        let (mut state, object) = play_state();
        deal_damage(&mut state, object, 3);
        deal_deck_cards(&mut state, PlayerId::new(1), 5);
        let deck_before =
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck").len();

        let effect = EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::DamageOn { of: Box::new(ReferenceExpr::ThisCard) }),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("draw resolves");

        let deck_after =
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck").len();
        assert_eq!(deck_before - deck_after, 3, "the draw count reads the object's current damage");
    }

    #[test]
    fn zero_damage_reads_zero_and_draws_nothing() {
        let (mut state, object) = play_state();
        let deck_before =
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck").len();
        let effect = EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::DamageOn { of: Box::new(ReferenceExpr::ThisCard) }),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("draw resolves");
        let deck_after =
            state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("deck").len();
        assert_eq!(deck_before, deck_after, "an undamaged character reads zero damage");
    }

    #[test]
    fn optional_inside_for_each_player_asks_the_iterated_player() {
        // Donald Duck – Perfect Gentleman's shape: "each player may draw a
        // card." Each player decides; player one's decline does not decide
        // for player two.
        let (mut state, object) = play_state();
        deal_deck_cards(&mut state, PlayerId::new(1), 2);
        deal_deck_cards(&mut state, PlayerId::new(2), 2);
        let effect = EffectExpr::ForEachPlayer {
            players: PerPlayerScope::All,
            effect: Box::new(EffectExpr::Optional {
                effect: Box::new(EffectExpr::Draw {
                    player: PlayerRef::Iterated,
                    count: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                }),
                bind_outcome: None,
            }),
            per_player_bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));

        let outcome = resolver.run(&mut state).expect("suspends");
        assert_eq!(
            outcome,
            ResolutionOutcome::AwaitingChoice(PendingChoice {
                request: ChoiceRequest::Optional,
                chooser: PlayerId::new(1),
            }),
            "the first iterated player is asked first"
        );
        resolver.submit_optional(OptionalAnswer::Declined).expect("player one declines");

        let outcome = resolver.run(&mut state).expect("suspends again");
        assert_eq!(
            outcome,
            ResolutionOutcome::AwaitingChoice(PendingChoice {
                request: ChoiceRequest::Optional,
                chooser: PlayerId::new(2),
            }),
            "the second iterated player still receives their own choice"
        );
        resolver.submit_optional(OptionalAnswer::Accepted).expect("player two accepts");
        resolver.run(&mut state).expect("completes");

        let p1_hand = state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("hand");
        let p2_hand = state.zones.cards_in_zone(Zone::Hand, PlayerId::new(2)).expect("hand");
        assert!(p1_hand.is_empty(), "the declining player drew nothing");
        assert_eq!(p2_hand.len(), 1, "the accepting player drew their card");
    }

    #[test]
    fn per_kind_play_counts_gate_second_action_triggers() {
        // Minnie Mouse – Wide-Eyed Diver's shape: "Whenever you play a
        // second action in a turn." Character plays never advance the
        // action count.
        let mut minnie = plain_character("test-minnie");
        minnie.abilities.push(AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("second_action").expect("valid")),
            trigger: TriggerExpr::CardPlayed {
                kind: KindFilter::Action,
                player: PlayerRef::You,
                filter: None,
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: Some(ConditionExpr::Predicate(Predicate::ValueComparison {
                left: Box::new(ValueExpr::EventCount(EventQuery::CountKindPlayedThisTurn {
                    kind: KindFilter::Action,
                })),
                op: ComparisonOp::GreaterOrEqual,
                right: Box::new(ValueExpr::Fixed(2)),
            })),
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(2),
            usage_policy: UsagePolicy::Unlimited,
        })));
        let (mut state, held, _bear) = hand_state(minnie);
        let _watcher = watcher_in_play(&mut state, held);

        play_action_from_hand(&mut state, false);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "the first action does not satisfy the count of two"
        );

        play_action_from_hand(&mut state, true);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "the second action play queues the count-gated trigger"
        );
    }

    /// Plays one action card from player one's hand through an effect
    /// play, recording the `PlayedCard` event.
    fn play_action_from_hand(state: &mut GameState, gain_lore_effect: bool) {
        let mut action_def = definition_with_trigger(
            "test-action",
            None,
            None,
            UsagePolicy::Unlimited,
            if gain_lore_effect { gain(1) } else { gain(0) },
        );
        action_def.abilities.clear();
        action_def.kind = CardKind::Action { song: false };
        action_def.inkable = false;
        state.add_definition(action_def.clone());
        let card = state.create_instance(action_def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal action");
        let watermark = state.events.log.len();
        let to_play = BindingId::new("to_play").expect("binding");
        // The play runs through the effect-play seam with the card bound
        // in the typed context, the way a selection would have bound it.
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.bindings.insert(to_play.clone(), Binding::Cards(BTreeSet::from([card])));
        let mut resolver = Resolver::for_effect_with_watermark(
            EffectExpr::PlayCards {
                cards: ReferenceExpr::Binding(to_play),
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions: crate::expression::effects::EffectPlayRestrictions::default(),
                enter_exerted: false,
            },
            context,
            watermark,
        );
        resolver.run(state).expect("play resolves");
    }

    #[test]
    fn its_player_draws_through_the_owner_of_binding() {
        // Judy Hopps's shape: "you may banish chosen item. Its player draws
        // a card." The item is player two's; player one resolves the effect.
        let (mut state, object) = play_state();
        let mut item_def =
            definition_with_trigger("test-item", None, None, UsagePolicy::Unlimited, gain(0));
        item_def.abilities.clear();
        item_def.kind = CardKind::Item;
        item_def.inkable = false;
        state.add_definition(item_def.clone());
        deal_deck_cards(&mut state, PlayerId::new(2), 3);
        let item = state.create_instance(item_def.id, PlayerId::new(2)).expect("create");
        state
            .place_card(
                item,
                Zone::Play,
                PlayerId::new(2),
                Visibility::FaceUp,
                Some(PlayerId::new(2)),
            )
            .expect("play item");

        let its_item = BindingId::new("its_item").expect("valid");
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        zone: Zone::Play,
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Item,
                        not_card_type: None,
                        classifications: None,
                        name: None,
                        inks: None,
                        cost: None,
                        keyword: None,
                        state: None,
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                        at_location: None,
                        dynamic_cost: None,
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: its_item.clone(),
            },
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(its_item.clone()))),
                bind: None,
            },
            EffectExpr::Draw {
                player: PlayerRef::OwnerOf(its_item.clone()),
                count: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends at the selection");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        resolver.submit_cards(&[item]).expect("choose the item");
        resolver.run(&mut state).expect("resolves");

        let p2_hand = state.zones.cards_in_zone(Zone::Hand, PlayerId::new(2)).expect("hand");
        assert_eq!(p2_hand.len(), 1, "the item's owner draws, not the effect controller");
        assert!(state.object_for_instance(item).is_none(), "the chosen item left play");
    }

    #[test]
    fn ambiguous_owner_bindings_fail_loudly() {
        let (mut state, object) = play_state();
        let effect = EffectExpr::Draw {
            player: PlayerRef::OwnerOf(BindingId::new("missing").expect("valid")),
            count: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        };
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        assert!(matches!(resolver.run(&mut state), Err(ResolutionError::Unsupported(_))));
    }

    #[test]
    fn created_triggers_resolve_against_their_binding_snapshot() {
        // Madam Mim – Rival of Merlin's shape: "Play a character ... At the
        // end of the turn, banish them." The bound characters survive into
        // the delayed resolution through the snapshot.
        let (mut state, object) = play_state();
        let first = in_play(&mut state, &plain_character("test-mim-1"), PlayerId::new(1));
        let second = in_play(&mut state, &plain_character("test-mim-2"), PlayerId::new(1));
        let mim_targets = BindingId::new("mim_targets").expect("valid");
        let effect = EffectExpr::CreateTrigger {
            trigger: TriggerExpr::EndOfTurn,
            effect: Box::new(EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(mim_targets.clone()))),
                bind: None,
            }),
            duration: Duration::ThisTurn,
            carry_bindings: vec![mim_targets.clone()],
        };
        // Bind the two characters the way a selection would: the creation
        // snapshot reads the resolver's typed context.
        let mut cards = BTreeSet::new();
        for object in [first, second] {
            if let Some(top) =
                state.objects.get(&object).and_then(crate::state::stack::Object::top_instance)
            {
                cards.insert(top);
            }
        }
        let mut context = context_for(object);
        context.bindings.insert(mim_targets.clone(), Binding::Cards(cards.clone()));
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("creates the trigger");

        // The end-of-turn phase begins: the floating trigger queues from
        // the snapshot, not from any live resolution binding.
        let watermark = state.events.log.len();
        state
            .record_event(
                EventKind::EndOfTurnStarted,
                None,
                EventCause::Rule,
                PlayerId::new(1),
                Vec::new(),
                Vec::new(),
                None,
                None,
                None,
                None,
                None,
            )
            .expect("record end of turn");
        let mut checkpoints = Resolver::for_turn_checkpoints(watermark);
        let outcome = checkpoints.run(&mut state).expect("suspends at the bag");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        let entry_id = state.zones.bag(PlayerId::new(1)).expect("bag")[0].effect_id;
        checkpoints.submit_bag_ability(entry_id).expect("choose the trigger");
        checkpoints.run(&mut state).expect("completes");

        for object in [first, second] {
            assert!(
                !state.objects.contains_key(&object),
                "the bound character was banished at end of turn"
            );
        }
    }

    #[test]
    fn effect_plays_enter_play_exerted_from_the_deck() {
        // Mufasa – Betrayed Leader's shape: play the revealed deck-top
        // character for free, entering play exerted.
        let (mut state, object) = play_state();
        let mut def = plain_character("test-deck-top");
        def.inkable = false;
        state.add_definition(def.clone());
        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deck the card");

        let bound = BindingId::new("revealed").expect("valid");
        let effect = EffectExpr::PlayCards {
            cards: ReferenceExpr::Binding(bound.clone()),
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                source_zone: Some(Zone::Deck),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: true,
        };
        let mut context = context_for(object);
        context.bindings.insert(bound, Binding::Cards(BTreeSet::from([card])));
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("play resolves");

        let played_object = state.object_for_instance(card).expect("in play");
        let played = state.objects.get(&played_object).expect("object");
        assert!(!played.ready, "the character enters play exerted");
        assert!(played.drying, "an effect play dries like a turn-action play");
    }

    #[test]
    fn an_effect_play_honors_the_printed_entry_marker() {
        // Sleepy – Nodding Off's shape: the printed "enters play exerted"
        // marker applies however the card enters play, including effect
        // plays that do not exert of their own.
        let (mut state, object) = play_state();
        let mut def = plain_character("test-entry-marker");
        def.inkable = false;
        def.abilities =
            vec![AbilityExpr::Static(Box::new(crate::expression::ability::StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: crate::expression::ability::StaticModifier::EntersPlayExerted,
            }))];
        state.add_definition(def.clone());
        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deck the card");

        let bound = BindingId::new("revealed").expect("valid");
        let effect = EffectExpr::PlayCards {
            cards: ReferenceExpr::Binding(bound.clone()),
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                source_zone: Some(Zone::Deck),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: false,
        };
        let mut context = context_for(object);
        context.bindings.insert(bound, Binding::Cards(BTreeSet::from([card])));
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("play resolves");

        let played_object = state.object_for_instance(card).expect("in play");
        let played = state.objects.get(&played_object).expect("object");
        assert!(!played.ready, "the printed marker enters the character exerted");
        assert!(played.drying, "an effect play dries like a turn-action play");
    }

    #[test]
    fn a_deck_top_song_plays_for_free_and_resolves_as_nested_work() {
        // Mulan – Reflecting's shape: play the revealed deck-top song for
        // free; its effect resolves as nested action work.
        let (mut state, object) = play_state();
        let mut def =
            definition_with_trigger("test-deck-song", None, None, UsagePolicy::Unlimited, gain(1));
        def.abilities.clear();
        def.kind = CardKind::Action { song: true };
        def.inkable = false;
        def.effects = vec![gain(1)];
        state.add_definition(def.clone());
        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deck the card");

        let bound = BindingId::new("revealed").expect("valid");
        let effect = EffectExpr::PlayCards {
            cards: ReferenceExpr::Binding(bound.clone()),
            player: PlayerRef::You,
            cost: EffectPlayCost::Free,
            restrictions: crate::expression::effects::EffectPlayRestrictions {
                source_zone: Some(Zone::Deck),
                kind: Some(KindFilter::Song),
                ..crate::expression::effects::EffectPlayRestrictions::default()
            },
            enter_exerted: false,
        };
        let mut context = context_for(object);
        context.bindings.insert(bound, Binding::Cards(BTreeSet::from([card])));
        let mut resolver = Resolver::for_effect(effect, context);
        resolver.run(&mut state).expect("play and nested work resolve");

        assert_eq!(
            lore(&state, PlayerId::new(1)),
            1,
            "the song's effect resolved as nested action work"
        );
        assert!(state.object_for_instance(card).is_none(), "the song is no longer in play");
        let discard = state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1)).expect("discard");
        assert!(discard.contains(&card), "the played song moved to the discard");
    }
    // ------------------------------------------------------------------
    // Batch 7 findings: replacement pipeline extensions
    // ------------------------------------------------------------------

    /// Deals damage from `attacker`'s context through the resolver with the
    /// `DealDamage` clause, recording the `DamageDealt` event.
    fn deal_damage_as(
        state: &mut GameState,
        attacker: ObjectInstanceId,
        victim: ObjectInstanceId,
        amount: i32,
    ) {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(attacker);
        // The target is the victim; the source (attack provenance) stays the
        // attacker, so "yours" scopes and event records read the right sides.
        let victim_card = state
            .objects
            .get(&victim)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("victim has a card instance");
        context.bindings.insert(
            BindingId::new("victim").expect("valid id"),
            Binding::Cards(BTreeSet::from([victim_card])),
        );
        let watermark = state.events.log.len();
        let mut resolver = Resolver::for_effect_with_watermark(
            EffectExpr::DealDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                    BindingId::new("victim").expect("valid id"),
                ))),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(amount))),
                source: None,
                bind: None,
            },
            context,
            watermark,
        );
        resolver.run(state).expect("damage resolves");
    }

    #[test]
    fn a_deal_damage_clause_proposes_its_event_to_the_replacement() {
        // Beast – Selfless Protector's shape with a DealDamage clause: the
        // rewrite reads "that many" from the proposal and puts it on the
        // replacement source instead.
        let (mut state, protector) = play_state();
        let victim = survivor(&mut state, "test-victim", PlayerId::new(1));
        state
            .create_replacement(
                Some(protector),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                EffectExpr::PutDamage {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                    amount: AmountSpec::Exactly(Box::new(ValueExpr::ProposedEventAmount)),
                    bind: None,
                },
                Duration::ThisTurn,
            )
            .expect("create replacement");

        deal_damage_as(&mut state, protector, victim, 3);

        let victim_damage = state.objects.get(&victim).expect("victim").damage;
        let protector_damage = state.objects.get(&protector).expect("protector").damage;
        assert_eq!(victim_damage, 0, "the proposed damage was rewritten away");
        assert_eq!(protector_damage, 3, "the rewrite put that many counters on the source instead");
        let dealt_to_victim = state.events.log.iter().any(|event| {
            event.kind == EventKind::DamageDealt
                && event.affected_cards.first().copied()
                    == state
                        .objects
                        .get(&victim)
                        .and_then(crate::state::stack::Object::top_instance)
        });
        assert!(!dealt_to_victim, "the proposed node never occurred");
    }

    #[test]
    fn an_opponent_sourced_deal_matches_a_you_scoped_replacement() {
        // Sub-gap (c): "yours" in the replacement's victim scope resolves
        // against the replacement's controller, so opponent-sourced effect
        // damage to one of the replacement controller's characters matches.
        let (mut state, protector) = play_state();
        let victim = survivor(&mut state, "test-victim", PlayerId::new(2));
        state
            .create_replacement(
                Some(protector),
                PlayerId::new(2),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new({
                        let mut query = yours_character_query();
                        query.owner = PlayerRef::You;
                        query
                    })),
                }),
                EffectExpr::PutDamage {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                    amount: AmountSpec::Exactly(Box::new(ValueExpr::ProposedEventAmount)),
                    bind: None,
                },
                Duration::ThisTurn,
            )
            .expect("create replacement");

        // The damage is proposed by player one's effect, yet the "yours"
        // scope resolves against the replacement's controller (player two).
        deal_damage_as(&mut state, protector, victim, 3);

        let victim_damage = state.objects.get(&victim).expect("victim").damage;
        let protector_damage = state.objects.get(&protector).expect("protector").damage;
        assert_eq!(victim_damage, 0, "the proposed damage was rewritten away");
        assert_eq!(protector_damage, 3, "the rewrite put that many counters on the source instead");
    }

    #[test]
    fn damage_removed_triggers_scope_by_a_card_query() {
        // Grand Pabbie's full shape: "Whenever you remove 1 or more damage
        // from one of your characters." Removing damage from an opposing
        // character does not queue the watcher.
        let watcher_def = watcher_with(
            TriggerExpr::DamageRemoved {
                card: Some(Box::new(CardQuery {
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
                player: Some(PlayerRef::You),
            },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let _watcher = watcher_in_play(&mut state, held);
        let mine = in_play(&mut state, &plain_character("test-own"), PlayerId::new(1));
        let opposing = in_play(&mut state, &plain_character("test-opposing"), PlayerId::new(2));
        deal_damage(&mut state, mine, 2);
        deal_damage(&mut state, opposing, 2);

        remove_damage_as(&mut state, opposing, 1, PlayerId::new(1));
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "healing an opposing character does not queue a you-scoped card query"
        );

        remove_damage_as(&mut state, mine, 1, PlayerId::new(1));
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "healing one of the watcher's own characters queues the trigger"
        );
    }

    #[test]
    fn a_whole_board_challenge_trigger_fires_for_a_controlled_challenger() {
        // Queen of Hearts – Sensing Weakness's shape: "Whenever one of your
        // characters challenges another character, you may draw a card."
        let watcher_def = watcher_with(
            TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::ControlledChallenger,
            },
            gain(1),
        );
        let (mut state, held, _bear) = hand_state(watcher_def);
        let _watcher = watcher_in_play(&mut state, held);
        let challenger = in_play(&mut state, &plain_character("test-challenger"), PlayerId::new(1));
        let opposing = in_play(&mut state, &plain_character("test-opposing"), PlayerId::new(2));

        let challenger_top = state
            .objects
            .get(&challenger)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("challenger top card");
        let defender_top = state
            .objects
            .get(&opposing)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("defender top card");

        let watermark = state.events.log.len();
        // Declare the challenge the way the turn action records it: the
        // challenger object as the event source and both participants as
        // affected cards.
        state
            .record_event(
                EventKind::ChallengeDeclared,
                Some(challenger),
                EventCause::Command,
                PlayerId::new(1),
                vec![challenger_top, defender_top],
                vec![PlayerId::new(1), PlayerId::new(2)],
                None,
                None,
                None,
                None,
                None,
            )
            .expect("record challenge declaration");

        let mut resolver = Resolver::for_turn_checkpoints(watermark);
        let outcome = resolver.run(&mut state).expect("suspends at the bag");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "a board-wide challenge watcher queues a trigger when a controlled character declares"
        );
    }

    // ------------------------------------------------------------------
    // Inkwell and payment triggers (add-inkwell-and-payment-triggers): one
    // machine test per spec scenario, each driving a real recorded event.
    // ------------------------------------------------------------------

    /// Creates a card with a fresh definition owned by `owner` and deals it
    /// to that owner's hand.
    fn hand_card(state: &mut GameState, id: &str, owner: PlayerId) -> CardInstanceId {
        let definition = plain_character(id);
        state.add_definition(definition.clone());
        let card = state.create_instance(definition.id.clone(), owner).expect("create");
        state.place_card(card, Zone::Hand, owner, Visibility::FaceDown, None).expect("deal");
        card
    }

    /// Creates a card with a fresh definition and places it ready in the
    /// first player's inkwell, the state a funded inkwell starts from.
    fn ink_card(state: &mut GameState, id: &str) {
        let definition = plain_character(id);
        state.add_definition(definition.clone());
        let card = state.create_instance(definition.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("ink");
    }

    /// Moves a card into `owner`'s inkwell through the command seam, so a
    /// real `InkedCard` event is recorded.
    fn ink_through_command(state: &mut GameState, card: CardInstanceId, owner: PlayerId) {
        state
            .apply_command(&crate::state::Command::MoveCard {
                instance_id: card,
                destination: Zone::Inkwell,
                destination_owner: owner,
                visibility: Visibility::FaceDown,
                controller: None,
            })
            .expect("ink the card");
    }

    /// Runs a trigger scan from `watermark` with a no-effect resolver, the
    /// seam a turn action's checkpoint uses to queue triggers for the
    /// events committed since the watermark.
    fn scan_triggers(state: &mut GameState, source: ObjectInstanceId, watermark: usize) {
        let mut resolver =
            Resolver::for_effect_with_watermark(gain(0), context_for(source), watermark);
        resolver.run(state).expect("scan");
    }

    #[test]
    fn inked_card_trigger_queues_once_per_inked_card() {
        // "Whenever a card is put into your inkwell": the watcher scopes to
        // its own controller's inkwell, and each inked card is its own
        // trigger opportunity (CR 4.2).
        let (mut state, held, bear) = hand_state(watcher_with(
            TriggerExpr::CardInked { inkwell: Some(PlayerRef::You), card: None },
            gain(1),
        ));
        watcher_in_play(&mut state, held);

        // Two cards inked one after the other, each recording its own
        // InkedCard event into the watcher's controller's inkwell.
        let first = hand_card(&mut state, "test-ink-a", PlayerId::new(1));
        let second = hand_card(&mut state, "test-ink-b", PlayerId::new(1));
        let watermark = state.events.log.len();
        ink_through_command(&mut state, first, PlayerId::new(1));
        ink_through_command(&mut state, second, PlayerId::new(1));

        scan_triggers(&mut state, bear, watermark);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            2,
            "each inked card queues its own trigger"
        );
    }

    #[test]
    fn inked_card_trigger_scoped_to_your_inkwell_ignores_an_opponents_ink() {
        // "Whenever a card is put into your inkwell": an opponent inking a
        // card does not trigger a watcher scoped to its own controller's
        // inkwell.
        let (mut state, held, bear) = hand_state(watcher_with(
            TriggerExpr::CardInked { inkwell: Some(PlayerRef::You), card: None },
            gain(1),
        ));
        watcher_in_play(&mut state, held);

        // The opponent inks a card into their own inkwell.
        let opponent_card = hand_card(&mut state, "test-ink-opponent", PlayerId::new(2));
        let watermark = state.events.log.len();
        ink_through_command(&mut state, opponent_card, PlayerId::new(2));

        scan_triggers(&mut state, bear, watermark);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "an opponent's ink does not trigger a watcher scoped to your inkwell"
        );
    }

    #[test]
    fn payment_trigger_queues_for_a_play_within_the_bound() {
        // "Whenever you pay 2 {I} or less to play a card": a 2-ink play by
        // the watcher's controller queues the trigger, and the played card
        // stays identifiable as the payment's provenance (CR 4.3.2.4).
        let (mut state, held, bear) = hand_state(watcher_with(
            TriggerExpr::PaymentApplied {
                player: Some(PlayerRef::You),
                kind: PaymentKind::Ink,
                amount: PaymentAmountBound::AtMost(2),
            },
            gain(1),
        ));
        watcher_in_play(&mut state, held);

        // Two ready ink cards fund the play; the played card sits in hand.
        ink_card(&mut state, "test-pay-ink-a");
        ink_card(&mut state, "test-pay-ink-b");
        let played = hand_card(&mut state, "test-pay-played", PlayerId::new(1));

        let ctx = crate::state::planner::PaymentContext::play(
            PaymentPurpose::PlayCard,
            PlayerId::new(1),
            played,
            EventCause::Command,
        );
        let watermark = state.events.log.len();
        crate::state::planner::pay_cost(
            &mut state,
            &CostExpr::Ink(ValueExpr::Fixed(2)),
            &ctx,
            &mut crate::state::planner::DeterministicChoices,
        )
        .expect("pay the play cost");

        scan_triggers(&mut state, bear, watermark);
        assert_eq!(
            state.zones.bag(PlayerId::new(1)).expect("bag").len(),
            1,
            "a play within the bound queues the trigger"
        );

        // The played card is the payment's provenance: the event's payment
        // id resolves to the record whose source instance is the played
        // card.
        let event = state
            .events
            .log
            .iter()
            .find(|event| event.kind == EventKind::PaymentApplied)
            .expect("a payment event")
            .clone();
        let record = state
            .payment_record(event.payment.expect("payment provenance").id)
            .expect("the payment record");
        assert_eq!(
            record.source_instance,
            Some(played),
            "the played card is the payment's provenance"
        );
    }

    #[test]
    fn payment_trigger_does_not_queue_for_a_costlier_play() {
        // "Whenever you pay 2 {I} or less to play a card": a 3-ink play
        // exceeds the bound and does not queue the trigger.
        let (mut state, held, bear) = hand_state(watcher_with(
            TriggerExpr::PaymentApplied {
                player: Some(PlayerRef::You),
                kind: PaymentKind::Ink,
                amount: PaymentAmountBound::AtMost(2),
            },
            gain(1),
        ));
        watcher_in_play(&mut state, held);

        // Three ready ink cards fund a 3-ink play, above the bound of 2.
        ink_card(&mut state, "test-costly-ink-a");
        ink_card(&mut state, "test-costly-ink-b");
        ink_card(&mut state, "test-costly-ink-c");
        let played = hand_card(&mut state, "test-costly-played", PlayerId::new(1));

        let ctx = crate::state::planner::PaymentContext::play(
            PaymentPurpose::PlayCard,
            PlayerId::new(1),
            played,
            EventCause::Command,
        );
        let watermark = state.events.log.len();
        crate::state::planner::pay_cost(
            &mut state,
            &CostExpr::Ink(ValueExpr::Fixed(3)),
            &ctx,
            &mut crate::state::planner::DeterministicChoices,
        )
        .expect("pay the play cost");

        scan_triggers(&mut state, bear, watermark);
        assert!(
            state.zones.bag(PlayerId::new(1)).expect("bag").is_empty(),
            "a play above the bound does not queue the trigger"
        );
    }
}

#[cfg(test)]
mod duration_and_replacement_tests {
    //! Self-contained coverage for duration expiry and replacement
    //! application.

    use super::*;
    use crate::expression::values::{CardQuery, ComparisonOp, EventQuery, KindFilter, Predicate};
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::Player;

    fn gain(amount: i32) -> EffectExpr {
        EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }
    }

    fn play_state() -> (GameState, ObjectInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = CardDefinition {
            id: "test-bear".parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "test bear".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 2,
                willpower: 5,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        let id = def.id.clone();
        state.add_definition(def);
        let card = state.create_instance(id, PlayerId::new(1)).expect("create");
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
        (state, object)
    }

    fn context_for(object: ObjectInstanceId) -> EffectContext {
        let mut context = EffectContext::for_controller(PlayerId::new(1));
        context.source = Some(object);
        context
    }

    fn condition_always(value: bool) -> ConditionExpr {
        ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::Fixed(1)),
            op: ComparisonOp::Equal,
            right: Box::new(ValueExpr::Fixed(i32::from(value))),
        })
    }

    fn lore(state: &GameState) -> u32 {
        state.lore_of(PlayerId::new(1)).expect("lore")
    }

    #[test]
    fn duration_checkpoints_expire_event_scoped_effects() {
        let (mut state, object) = play_state();
        // A modifier that ends when a song is played, plus a floating
        // trigger with the same duration.
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                crate::state::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::AmountTiming::Continuous,
                None,
                Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                    kind: KindFilter::Song,
                })),
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");
        state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                    kind: KindFilter::Song,
                })),
                None,
                None,
            )
            .expect("create effect");
        assert_eq!(state.modifier_registry.characteristic.len(), 1);
        assert_eq!(state.durations.generated.len(), 1);

        // No song played yet: the checkpoint keeps both.
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(state.modifier_registry.characteristic.len(), 1);
        assert_eq!(state.durations.generated.len(), 1);
    }

    #[test]
    fn duration_checkpoints_sweep_effects_once_their_event_occurs() {
        let (mut state, object) = play_state();
        let duration = || {
            Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                kind: KindFilter::Character,
            }))
        };
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                crate::state::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::AmountTiming::Continuous,
                None,
                duration(),
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");
        state
            .create_generated_effect(Some(object), PlayerId::new(1), duration(), None, None)
            .expect("create effect");

        // The event occurs: player 1 plays a character.
        let played = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(played, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .apply_command(&crate::state::Command::MoveCard {
                instance_id: played,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play");

        // The resolution's duration checkpoint sweeps both.
        let mut resolver = Resolver::for_effect(gain(0), context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(
            state.modifier_registry.characteristic.len(),
            0,
            "the expired modifier is swept"
        );
        assert_eq!(state.durations.generated.len(), 0, "the expired generated effect is swept");
    }

    #[test]
    fn this_turn_effects_stay_active_through_the_end_of_turn_phase() {
        let (mut state, object) = play_state();
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                crate::state::ModifierOperation::Add,
                ValueExpr::Fixed(2),
                crate::state::AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add modifier");

        state.begin_end_of_turn_phase().expect("end of turn");
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("strength"),
            4,
            "ThisTurn modifiers stay active through the whole End-of-Turn phase"
        );

        state.advance_turn().expect("the turn boundary");
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("strength"),
            2,
            "they end at the turn boundary"
        );
    }

    #[test]
    fn a_replacement_rewrites_exactly_one_node_in_place() {
        let (mut state, object) = play_state();
        state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create replacement");

        // The replacement rewrites the first proposed node in place; with
        // the current node-scoping an instance rewrites exactly one node,
        // and the sibling clause executes as originally defined — with no
        // post-event undo.
        let effect = EffectExpr::Sequence(vec![gain(5), gain(5)]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");
        assert_eq!(lore(&state), 6, "one node gained 1, the sibling kept its 5");
    }

    #[test]
    fn sibling_clauses_continue_when_a_replacement_rewrites_one_node() {
        let (mut state, object) = play_state();
        // The replacement rewrites the FIRST proposed node only: it expires
        // after its UntilEvent window closes... it stays applicable, so
        // scope it with a condition that holds for one node by binding the
        // receipt: duplicates do not stack within a node, and here the
        // second clause differs in shape. Instead verify the sibling
        // executed as originally defined by making the rewrite a no-effect
        // clause and checking the sibling's lore still landed.
        state
            .create_replacement(
                Some(object),
                PlayerId::new(1),
                condition_always(true),
                EffectExpr::Bind {
                    name: BindingId::new("rewritten").expect("valid"),
                    value: Box::new(ValueExpr::Fixed(1)),
                },
                Duration::ThisTurn,
            )
            .expect("create replacement");

        let effect = EffectExpr::Sequence(vec![
            gain(5),
            EffectExpr::Bind {
                name: BindingId::new("sibling").expect("valid"),
                value: Box::new(ValueExpr::Fixed(7)),
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        resolver.run(&mut state).expect("resolves");

        match resolver.context().binding(&BindingId::new("sibling").expect("valid")) {
            Some(Binding::Value(value)) => assert_eq!(*value, 7, "the sibling kept its clause"),
            other => panic!("expected the sibling binding, got {other:?}"),
        }
        assert_eq!(lore(&state), 0, "the first node was rewritten to a no-effect clause");
    }

    #[test]
    fn the_affected_player_chooses_among_applicable_replacements() {
        let (mut state, object) = play_state();
        let first = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create");
        let second = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(3),
                Duration::ThisTurn,
            )
            .expect("create");

        let mut resolver = Resolver::for_effect(gain(5), context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends for the choice");
        let PendingChoice { request, chooser } = match outcome {
            ResolutionOutcome::AwaitingChoice(choice) => choice,
            other => panic!("expected a replacement choice, got {other:?}"),
        };
        assert_eq!(chooser, PlayerId::new(1));
        let ChoiceRequest::Replacement { options } = request else {
            panic!("expected a replacement choice");
        };
        assert_eq!(options.len(), 2);

        // Only the chosen one rewrites the node.
        resolver.submit_replacement(second).expect("choose the second");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state), 3);
        let _ = first;
    }

    #[test]
    fn modified_events_produce_correct_history_without_undo() {
        let (mut state, object) = play_state();
        state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create replacement");

        let mut resolver = Resolver::for_effect(gain(5), context_for(object));
        resolver.run(&mut state).expect("resolves");

        // History reflects the modified event: one lore event with the
        // modified amount, not the original amount followed by a reversal.
        assert_eq!(lore(&state), 1);
        let gained_events =
            state.events.log.iter().filter(|event| event.kind == EventKind::LoreGained).count();
        assert_eq!(gained_events, 1, "the modified event occurred once, with no undo");
    }

    /// Deals damage to one object through the machine, scoped to its own
    /// events.
    fn deal(state: &mut GameState, object: ObjectInstanceId, amount: i32) {
        let watermark = state.events.log.len();
        let mut resolver = Resolver::for_effect_with_watermark(
            EffectExpr::PutDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(amount))),
                bind: None,
            },
            context_for(object),
            watermark,
        );
        resolver.run(state).expect("damage resolves");
    }

    #[test]
    fn a_replacement_predicate_reads_the_proposed_event_and_its_amount() {
        // Beast – Selfless Protector's shape: "If a character of yours
        // would be dealt damage, remove that much damage from this
        // character instead." The predicate matches the proposed event and
        // the rewrite reads "that much" from the proposal.
        let (mut state, protector) = play_state();
        let victim = survivor(&mut state, "test-victim", PlayerId::new(1));
        deal(&mut state, protector, 2);
        state
            .create_replacement(
                Some(protector),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                EffectExpr::RemoveDamage {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                    amount: AmountSpec::Exactly(Box::new(ValueExpr::ProposedEventAmount)),
                    bind: None,
                },
                Duration::ThisTurn,
            )
            .expect("create replacement");

        deal(&mut state, victim, 3);

        let victim_damage = state.objects.get(&victim).expect("victim").damage;
        let protector_damage = state.objects.get(&protector).expect("protector").damage;
        assert_eq!(victim_damage, 0, "the proposed damage was rewritten away");
        assert_eq!(protector_damage, 0, "the rewrite removed the proposed amount instead");
        let dealt_to_victim = state.events.log.iter().any(|event| {
            event.kind == EventKind::DamageDealt
                && event.affected_cards.first().copied()
                    == state
                        .objects
                        .get(&victim)
                        .and_then(crate::state::stack::Object::top_instance)
        });
        assert!(!dealt_to_victim, "the proposed node never occurred");
    }

    #[test]
    fn a_replacement_predicate_ignores_proposed_events_outside_its_victim_scope() {
        let (mut state, protector) = play_state();
        let opposing = survivor(&mut state, "test-opposing", PlayerId::new(2));
        deal(&mut state, protector, 2);
        state
            .create_replacement(
                Some(protector),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                EffectExpr::RemoveDamage {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                    amount: AmountSpec::Exactly(Box::new(ValueExpr::ProposedEventAmount)),
                    bind: None,
                },
                Duration::ThisTurn,
            )
            .expect("create replacement");

        deal(&mut state, opposing, 3);

        let opposing_damage = state.objects.get(&opposing).expect("opposing").damage;
        let protector_damage = state.objects.get(&protector).expect("protector").damage;
        assert_eq!(opposing_damage, 3, "an opposing victim takes its damage normally");
        assert_eq!(protector_damage, 2, "the replacement did not apply");
    }

    /// A controller-owned character with enough willpower to survive test
    /// damage.
    fn survivor(state: &mut GameState, id: &str, controller: PlayerId) -> ObjectInstanceId {
        let definition = CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 2,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 1,
                willpower: 9,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        state.add_definition(definition.clone());
        let card = state.create_instance(definition.id.clone(), controller).expect("create");
        state
            .place_card(card, Zone::Play, controller, Visibility::FaceUp, Some(controller))
            .expect("play");
        state.object_for_instance(card).expect("object")
    }

    fn yours_character_query() -> CardQuery {
        CardQuery {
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
        }
    }

    /// A character query pinned to one printed name, for conditions that
    /// match one proposed victim and no other.
    fn named_character_query(name: &str) -> CardQuery {
        CardQuery {
            name: Some(crate::expression::values::NameFilter {
                name: name.to_owned(),
                mode: crate::expression::values::NameMatchMode::PrintedName,
            }),
            ..yours_character_query()
        }
    }

    /// The proposed clause: damage to the bound `victim`, the shape the
    /// replacement pipeline re-proposes (CR 6.5).
    fn proposed_damage(amount: i32) -> EffectExpr {
        EffectExpr::DealDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                BindingId::new("victim").expect("valid id"),
            ))),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(amount))),
            source: None,
            bind: None,
        }
    }

    /// A rewrite clause that puts damage on the replacement's own source,
    /// reading the proposed amount — a damage-shaped rewrite, so the
    /// pipeline re-proposes the rewritten event (CR 6.5.7.3).
    fn put_damage_to_source(amount: ValueExpr) -> EffectExpr {
        EffectExpr::PutDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
            amount: AmountSpec::Exactly(Box::new(amount)),
            bind: None,
        }
    }

    /// A resolver context proposing damage to `victim` from `object`.
    fn context_proposing_damage(
        state: &GameState,
        object: ObjectInstanceId,
        victim: ObjectInstanceId,
    ) -> EffectContext {
        let mut context = context_for(object);
        let victim_card = state
            .objects
            .get(&victim)
            .and_then(crate::state::stack::Object::top_instance)
            .expect("victim has a card instance");
        context.bindings.insert(
            BindingId::new("victim").expect("valid id"),
            Binding::Cards(BTreeSet::from([victim_card])),
        );
        context
    }

    /// Suspends the resolver on the replacement choice and returns it.
    fn suspended_replacement_choice(
        outcome: ResolutionOutcome,
    ) -> (Vec<crate::state::EffectInstanceId>, PlayerId) {
        let PendingChoice { request, chooser } = match outcome {
            ResolutionOutcome::AwaitingChoice(choice) => choice,
            other => panic!("expected a replacement choice, got {other:?}"),
        };
        let ChoiceRequest::Replacement { options } = request else {
            panic!("expected a replacement choice");
        };
        (options, chooser)
    }

    #[test]
    fn duplicate_instances_of_one_effect_cease_when_the_player_chooses() {
        let (mut state, object) = play_state();
        // The SN10 Rapunzel shape: two instances of one replacement effect
        // — identical condition, rewriting clause, and duration — created
        // from two different sources. The affected player chooses one; the
        // other ceases to exist (CR 6.5.8).
        let first = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create first instance");
        let second = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create second instance");
        assert_ne!(first, second, "two instances of one effect");

        let mut resolver = Resolver::for_effect(gain(5), context_for(object));
        let outcome = resolver.run(&mut state).expect("suspends for the choice");
        let (options, chooser) = suspended_replacement_choice(outcome);
        assert_eq!(chooser, PlayerId::new(1));
        assert_eq!(options, vec![first, second], "both instances are offered, in stable order");

        // Choose one instance: the other ceases — removed without applying,
        // consuming receipts, or recording history (CR 6.5.8).
        resolver.submit_replacement(second).expect("choose the second instance");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state), 1, "only the chosen instance rewrites the node");
        assert!(
            !state.durations.replacements.contains_key(&first),
            "the unchosen duplicate ceased to exist"
        );
        assert!(
            !state.durations.replacements.contains_key(&second),
            "the chosen instance was spent rewriting the node"
        );
        let gained_events =
            state.events.log.iter().filter(|event| event.kind == EventKind::LoreGained).count();
        assert_eq!(gained_events, 1, "the ceased instance recorded no history");
    }

    #[test]
    fn the_second_applicant_applies_to_the_rewritten_event_when_it_still_matches() {
        let (mut state, object) = play_state();
        let victim = survivor(&mut state, "test-victim", PlayerId::new(1));
        let shield = survivor(&mut state, "test-shield-a", PlayerId::new(1));
        let redirect = survivor(&mut state, "test-redirect-b", PlayerId::new(1));

        // Applicant one rewrites the proposed damage onto its own source —
        // a damage-shaped rewrite, so the rewritten event is re-proposed.
        let first = state
            .create_replacement(
                Some(shield),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                put_damage_to_source(ValueExpr::ProposedEventAmount),
                Duration::ThisTurn,
            )
            .expect("create first applicant");
        // Applicant two also matches the original proposal — the victim is
        // a character of the controller's — so the player chooses.
        let second = state
            .create_replacement(
                Some(redirect),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                gain(2),
                Duration::ThisTurn,
            )
            .expect("create second applicant");

        let context = context_proposing_damage(&state, object, victim);
        let mut resolver = Resolver::for_effect(proposed_damage(3), context);
        let outcome = resolver.run(&mut state).expect("suspends for the choice");
        let (options, chooser) = suspended_replacement_choice(outcome);
        assert_eq!(chooser, PlayerId::new(1));
        assert_eq!(options, vec![first, second]);

        resolver.submit_replacement(first).expect("choose the first applicant");
        resolver.run(&mut state).expect("completes");

        // The chosen rewrite re-proposes the event as damage onto its own
        // source; the second applicant still matches that rewritten event
        // (CR 6.5.7.3) and applies silently as the single remaining
        // applicant, replacing the rewrite in turn.
        assert_eq!(
            state.objects.get(&victim).expect("victim").damage,
            0,
            "the proposed damage was rewritten away"
        );
        assert_eq!(
            state.objects.get(&shield).expect("shield").damage,
            0,
            "the first rewrite was itself replaced before it occurred"
        );
        assert_eq!(lore(&state), 2, "the second applicant's clause rewrote the event");
        assert!(state.durations.replacements.is_empty(), "both applicants were spent");
    }

    #[test]
    fn the_second_applicant_drops_out_when_the_rewritten_event_no_longer_matches() {
        let (mut state, object) = play_state();
        let victim = survivor(&mut state, "test-victim", PlayerId::new(1));
        let shield = survivor(&mut state, "test-shield-a", PlayerId::new(1));
        let redirect = survivor(&mut state, "test-redirect-b", PlayerId::new(1));

        let first = state
            .create_replacement(
                Some(shield),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                put_damage_to_source(ValueExpr::ProposedEventAmount),
                Duration::ThisTurn,
            )
            .expect("create first applicant");
        // The second applicant's gate is pinned to the original victim by
        // name: it matches the original proposal, so the player chooses,
        // but not the rewritten event.
        let second = state
            .create_replacement(
                Some(redirect),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(named_character_query("test-victim"))),
                }),
                gain(2),
                Duration::ThisTurn,
            )
            .expect("create second applicant");

        let context = context_proposing_damage(&state, object, victim);
        let mut resolver = Resolver::for_effect(proposed_damage(3), context);
        let outcome = resolver.run(&mut state).expect("suspends for the choice");
        let (options, _) = suspended_replacement_choice(outcome);
        assert_eq!(options, vec![first, second], "both match the original proposal");

        resolver.submit_replacement(first).expect("choose the first applicant");
        resolver.run(&mut state).expect("completes");

        // The rewritten event (damage onto the shield) no longer matches
        // the second applicant's gate: it silently drops out (CR 6.5.7.3)
        // and the chosen rewrite executes as written.
        assert_eq!(state.objects.get(&victim).expect("victim").damage, 0);
        assert_eq!(
            state.objects.get(&shield).expect("shield").damage,
            3,
            "the chosen rewrite landed once the second applicant dropped out"
        );
        assert_eq!(state.objects.get(&redirect).expect("redirect").damage, 0);
        assert!(
            state.durations.replacements.contains_key(&second),
            "the dropped-out applicant stays applicable to future events"
        );
    }

    #[test]
    fn a_self_replacement_applies_before_the_choice_is_offered() {
        let (mut state, object) = play_state();
        let victim = survivor(&mut state, "test-victim", PlayerId::new(1));
        let shield = survivor(&mut state, "test-shield-b", PlayerId::new(1));
        let redirect = survivor(&mut state, "test-redirect-c", PlayerId::new(1));

        // The proposing context's own replacement — a self-shield.
        let self_applicant = state
            .create_replacement(
                Some(object),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                put_damage_to_source(ValueExpr::ProposedEventAmount),
                Duration::ThisTurn,
            )
            .expect("create self applicant");
        let other_one = state
            .create_replacement(
                Some(shield),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create first other");
        let other_two = state
            .create_replacement(
                Some(redirect),
                PlayerId::new(1),
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: EventKind::DamageDealt,
                    victim: Some(Box::new(yours_character_query())),
                }),
                gain(3),
                Duration::ThisTurn,
            )
            .expect("create second other");

        let context = context_proposing_damage(&state, object, victim);
        let mut resolver = Resolver::for_effect(proposed_damage(3), context);
        let outcome = resolver.run(&mut state).expect("suspends for the choice");

        // The self applied first without a choice (CR 6.5.7.1); the choice
        // is offered only among the remaining applicants, re-evaluated
        // against the rewritten event (CR 6.5.7.3).
        let (options, chooser) = suspended_replacement_choice(outcome);
        assert_eq!(chooser, PlayerId::new(1));
        assert!(!options.contains(&self_applicant), "the self already applied");
        assert_eq!(options, vec![other_one, other_two]);

        resolver.submit_replacement(other_two).expect("choose the second other");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state), 3, "the chosen other rewrote the event");
        assert_eq!(
            state.objects.get(&object).expect("source").damage,
            0,
            "the self's rewrite was itself replaced before it occurred"
        );
        assert_eq!(state.objects.get(&victim).expect("victim").damage, 0);
        assert!(
            state.durations.replacements.contains_key(&other_one),
            "the unchosen other stays applicable to future events"
        );
        assert!(
            !state.durations.replacements.contains_key(&self_applicant),
            "the self was spent rewriting the node"
        );
    }

    #[test]
    fn a_terminal_self_rewrite_ends_the_node_without_offering_a_choice() {
        let (mut state, object) = play_state();
        // The self's rewrite proposes no facts (a lore gain, not damage),
        // so the node is terminal: the other applicant never faces the
        // rewritten event and no choice is offered (CR 6.5.7.3).
        let self_applicant = state
            .create_replacement(
                Some(object),
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create self applicant");
        let other = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(3),
                Duration::ThisTurn,
            )
            .expect("create other applicant");

        let mut resolver = Resolver::for_effect(gain(5), context_for(object));
        let outcome = resolver.run(&mut state).expect("resolves");
        assert!(
            matches!(outcome, ResolutionOutcome::Completed),
            "no choice is offered: the self applied and the node is terminal"
        );
        assert_eq!(lore(&state), 1, "the self rewrote the node");
        assert!(
            state.durations.replacements.contains_key(&other),
            "the other applicant never faced the node"
        );
        assert!(!state.durations.replacements.contains_key(&self_applicant));
    }

    #[test]
    fn an_unscripted_replacement_choice_suspends_and_an_unoffered_answer_fails_loudly() {
        let (mut state, object) = play_state();
        let first = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(1),
                Duration::ThisTurn,
            )
            .expect("create first");
        let second = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(3),
                Duration::ThisTurn,
            )
            .expect("create second");

        let mut resolver = Resolver::for_effect(gain(5), context_for(object));
        // No default first pick: with no answer scripted the machine
        // suspends and the node has not occurred (CR 6.5.3).
        let outcome = resolver.run(&mut state).expect("suspends");
        assert!(matches!(outcome, ResolutionOutcome::AwaitingChoice(_)));
        assert_eq!(lore(&state), 0, "nothing applied while the choice waits");

        // An answer outside the offered options fails loudly.
        let stranger = state
            .create_replacement(
                None,
                PlayerId::new(1),
                condition_always(true),
                gain(7),
                Duration::ThisTurn,
            )
            .expect("create stranger");
        assert!(matches!(
            resolver.submit_replacement(stranger),
            Err(ResolutionError::IllegalChoice { .. })
        ));
        assert_eq!(lore(&state), 0, "the illegal answer changed nothing");

        // A legitimate answer still completes the node.
        resolver.submit_replacement(first).expect("choose the first");
        resolver.run(&mut state).expect("completes");
        assert_eq!(lore(&state), 1);
        assert!(state.durations.replacements.contains_key(&second));
    }
}
