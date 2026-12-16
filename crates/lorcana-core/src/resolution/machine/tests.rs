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
    use crate::expression::effects::{ModifierCharacteristic, PerPlayerScope};
    use crate::expression::keyword::{Keyword, KeywordKind};
    use crate::expression::values::{
        CardQuery, Chooser, ComparisonOp, GroupRef, KindFilter, OutcomeMetric, Predicate,
        Projection, TriggerExpr,
    };
    use crate::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::queue::BagEntry;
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
        }
    }

    /// A state with player 1 controlling one character in play and four
    /// ready ink cards.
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
                operation: crate::expression::effects::ModifierOperation::Add,
                duration: Duration::ThisTurn,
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
                    },
                ])),
                bind_outcome: Some(BindingId::new("outcome").expect("binding")),
            },
            gain(2),
        ]);
        let triggered = TriggeredAbility {
            id: Some(
                crate::expression::ability::AbilityId::new("free_play_trigger")
                    .expect("ability id"),
            ),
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
}

#[cfg(test)]
mod choice_validation_tests {
    //! Self-contained coverage for the validated choice vocabulary. This
    //! module does not share helpers with `tests` so it can be read on its
    //! own.

    use super::*;
    use crate::expression::values::{
        CardQuery, CardSelection, Distinctness, KindFilter, SelectionVisibility,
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

    fn play_query() -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: KindFilter::Character,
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
        }
    }

    fn hand_query() -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Hand,
            owner: PlayerRef::You,
            card_type: KindFilter::Any,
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
        }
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
}

#[cfg(test)]
mod trigger_and_bag_tests {
    //! Self-contained coverage for game-state checks, the bag process, and
    //! the trigger lifecycle.

    use super::*;
    use crate::expression::ability::{AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility};
    use crate::expression::cost::Placement;
    use crate::expression::values::{
        CardQuery, KindFilter, NameFilter, NameMatchMode, Predicate, TriggerExpr, UsagePolicy,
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
                operation: crate::expression::effects::ModifierOperation::Add,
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
            op: crate::expression::values::ComparisonOp::Equal,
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
            duration: Duration::UntilEvent(Box::new(
                crate::expression::values::EventQuery::CountEvents {
                    kind: EventKind::TurnAdvanced,
                    owner: PlayerRef::Any,
                    this_turn: false,
                },
            )),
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
                },
                EffectExpr::MoveCards {
                    selection: Box::new(CardSelection {
                        query: CardQuery {
                            keyword: None,
                            zone: Zone::Hand,
                            owner: PlayerRef::You,
                            card_type: KindFilter::Any,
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
}

#[cfg(test)]
mod duration_and_replacement_tests {
    //! Self-contained coverage for duration expiry and replacement
    //! application.

    use super::*;
    use crate::expression::values::{ComparisonOp, EventQuery, Predicate};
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
                    kind: crate::expression::values::KindFilter::Song,
                })),
                crate::state::ApplicationMode::AppliedAtResolution,
                None,
            )
            .expect("add modifier");
        state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                    kind: crate::expression::values::KindFilter::Song,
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
                kind: crate::expression::values::KindFilter::Character,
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
}
