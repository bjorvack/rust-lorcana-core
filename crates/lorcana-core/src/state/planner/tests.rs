use crate::expression::cost::{CostExpr, Placement, PlayOptionKind};
use crate::expression::values::{
    CardQuery, CardSelection, Chooser, EventKind, KindFilter, PaymentKind, PaymentPurpose,
    PlayerRef, Quantity, ValueExpr, Zone,
};
use crate::schema::CardDefinition;
use crate::state::events::EventCause;
use crate::state::game::{GameState, GameStateError};
use crate::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};
use crate::state::payment::QuotedCost;
use crate::state::zone::Visibility;

use super::*;

#[cfg(test)]
#[expect(
    clippy::module_inception,
    reason = "the test module moves verbatim from state/planner.rs into the mandated tests.rs; renaming or re-splitting it would not be a pure move"
)]
mod tests {
    use super::*;
    use crate::expression::ability::{AbilityExpr, StaticAbility, StaticModifier, StaticTarget};
    use crate::expression::cost::{CounterId, CounterSelection, ShiftTargetRequirement};
    use crate::expression::keyword::Keyword;
    use crate::expression::values::{
        ConditionExpr, Distinctness, Duration, Predicate, SelectionVisibility, StateFilter,
    };
    use crate::schema::{CardDefinitionId, CardKind, CardName, Classification, Ink, InkSet};
    use crate::state::payment::PaymentModifierScope;
    use crate::state::player::Player;

    type TestResult = Result<(), GameStateError>;
    type FilterCase<'a> = (&'a str, Box<dyn Fn(&mut CardSelection)>);

    fn character(id: &str, cost: u8) -> CardDefinition {
        character_with(id, cost, Vec::new())
    }

    fn character_with(id: &str, cost: u8, keywords: Vec<Keyword>) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "Test Bear".to_string(), also_named: vec![] },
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
            keywords,
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn named_character(id: &str, name: &str, cost: u8) -> CardDefinition {
        let mut definition = character(id, cost);
        definition.name = CardName { name: name.to_string(), also_named: vec![] };
        definition
    }

    fn song(id: &str, cost: u8) -> CardDefinition {
        let mut definition = character(id, cost);
        definition.kind = CardKind::Action { song: true };
        definition
    }

    #[allow(dead_code)]
    fn action_card(id: &str, cost: u8) -> CardDefinition {
        let mut definition = character(id, cost);
        definition.kind = CardKind::Action { song: false };
        definition
    }

    fn two_players() -> GameState {
        GameState::new(7, &[Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))])
            .expect("valid state")
    }

    fn load(state: &mut GameState, definition: CardDefinition) {
        state.add_definition(definition);
    }

    fn inkwell_card(state: &mut GameState, definition_id: CardDefinitionId) -> CardInstanceId {
        let card = state.create_instance(definition_id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("ink");
        card
    }

    fn hand_card(state: &mut GameState, definition_id: CardDefinitionId) -> CardInstanceId {
        let card = state.create_instance(definition_id, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        card
    }

    fn in_play(
        state: &mut GameState,
        definition_id: CardDefinitionId,
    ) -> (CardInstanceId, ObjectInstanceId) {
        let card = state.create_instance(definition_id, PlayerId::new(1)).expect("create");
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
        (card, object)
    }

    fn ink(amount: u32) -> CostExpr {
        CostExpr::Ink(ValueExpr::Fixed(i32::try_from(amount).expect("fits")))
    }

    fn query(zone: Zone, kind: KindFilter) -> CardQuery {
        CardQuery {
            keyword: None,
            zone,
            owner: PlayerRef::You,
            card_type: kind,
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

    fn selection(zone: Zone, kind: KindFilter, quantity: Quantity) -> CardSelection {
        CardSelection {
            query: query(zone, kind),
            quantity,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }
    }

    fn exert_cost(count: u32) -> CostExpr {
        CostExpr::Exert(Box::new(selection(
            Zone::Play,
            KindFilter::Character,
            Quantity::Exactly(count),
        )))
    }

    fn discard_cost(count: u32) -> CostExpr {
        CostExpr::Discard(Box::new(selection(
            Zone::Hand,
            KindFilter::Any,
            Quantity::Exactly(count),
        )))
    }

    fn banish_cost(count: u32) -> CostExpr {
        CostExpr::Banish(Box::new(selection(
            Zone::Play,
            KindFilter::Character,
            Quantity::Exactly(count),
        )))
    }

    fn play_ctx(purpose: PaymentPurpose, instance: CardInstanceId) -> PaymentContext {
        PaymentContext::play(purpose, PlayerId::new(1), instance, EventCause::Command)
    }

    fn ink_drop_cost(count: u32) -> CostExpr {
        CostExpr::RemoveCounters(CounterSelection {
            counter: CounterId::new("ink_drop").expect("valid"),
            quantity: Quantity::Exactly(count),
        })
    }

    fn lore_cost(amount: u32) -> CostExpr {
        CostExpr::LoseLore {
            player: Chooser::Controller,
            amount: ValueExpr::Fixed(i32::try_from(amount).expect("fits")),
        }
    }

    struct FixedBranch(usize);

    impl PaymentChoices for FixedBranch {
        fn choose_branch(&mut self, _branches: usize) -> Option<usize> {
            Some(self.0)
        }
    }

    struct SplitChoices(u32);

    impl PaymentChoices for SplitChoices {
        #[allow(dead_code)]
        fn choose_ink_payment(
            &mut self,
            _ready_cards: &[CardInstanceId],
            _available_counters: u32,
            needed: u32,
        ) -> InkPayment {
            InkPayment { cards: Vec::new(), counters: self.0.min(needed) }
        }
    }

    struct PickedInk(Vec<CardInstanceId>);

    impl PaymentChoices for PickedInk {
        fn choose_ink_payment(
            &mut self,
            _ready_cards: &[CardInstanceId],
            _available_counters: u32,
            _needed: u32,
        ) -> InkPayment {
            InkPayment { cards: std::mem::take(&mut self.0), counters: 0 }
        }
    }

    #[test]
    fn single_ink_cost_plans_from_ready_ink_cards() -> TestResult {
        // Ink is paid by exerting ready ink cards (CR 4.3.2.4).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _third = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink(2), &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards, vec![first, second]);
        assert_eq!(record.declared_ink, 2);
        assert_eq!(record.quoted_ink, 2);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn ink_cost_paid_by_removing_ink_drop_counters() -> TestResult {
        // Ink drop counters are a distinct payment resource (CR 1.13.1.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        state.add_ink_drop_counters(PlayerId::new(1), 3)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink(2), &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.removed_ink_drop_counters, 2);
        assert!(record.used_kind(PaymentKind::InkDrop));
        assert!(!record.used_kind(PaymentKind::Ink));
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn ink_combination_exerts_cards_and_removes_counters() -> TestResult {
        // Ink can be paid by a combination of both resources (CR 4.3.2.4).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_ink_drop_counters(PlayerId::new(1), 3)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink(3), &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards.len(), 1);
        assert_eq!(record.removed_ink_drop_counters, 2);
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1))?, 1);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn exerted_ink_stays_in_the_inkwell_until_readied() -> TestResult {
        // Exerted ink stays in the inkwell until the Ready step (CR 7.5.2,
        // CR 3.2.1.1).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        pay_cost(&mut state, &ink(1), &ctx, &mut DeterministicChoices)?;

        let in_inkwell = state
            .instances
            .get(&card)
            .expect("instance")
            .location
            .is_some_and(|location| location.zone == Zone::Inkwell);
        assert!(in_inkwell);
        assert!(state.resources.exerted_ink.contains(&card));
        assert_eq!(state.available_ink(PlayerId::new(1))?, 0);
        state.ready_ink(card)?;
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn ink_plus_exert_plans_both_obligations() -> TestResult {
        // All obligations are paid in full (CR 4.3.2.4, docs All example).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![ink(1), exert_cost(1)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards.len(), 1);
        assert_eq!(record.exerted_objects, vec![object]);
        assert!(!state.objects.get(&object).expect("object").ready);
        Ok(())
    }

    #[test]
    fn ink_plus_discard_plans_both_obligations() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![ink(1), discard_cost(1)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.selected_cards, vec![card]);
        let discarded = state
            .zones
            .cards_in_zone(Zone::Discard, PlayerId::new(1))
            .expect("discard")
            .contains(&card);
        assert!(discarded);
        Ok(())
    }

    #[test]
    fn ink_plus_banish_and_multiple_banishes_plan_distinct_cards() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (first, _) = in_play(&mut state, "test-bear".parse().expect("id"));
        let (second, _) = in_play(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![ink(1), banish_cost(2)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.selected_cards.len(), 2);
        assert_ne!(record.selected_cards[0], record.selected_cards[1]);
        for banished in [first, second] {
            assert!(state
                .zones
                .cards_in_zone(Zone::Discard, PlayerId::new(1))
                .expect("discard")
                .contains(&banished));
        }
        Ok(())
    }

    #[test]
    fn move_cards_cost_moves_cards_to_the_destination() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::MoveCards {
            cards: Box::new(selection(Zone::Hand, KindFilter::Any, Quantity::Exactly(1))),
            destination: Zone::Deck,
            placement: Placement::Top,
        };
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.selected_cards, vec![card]);
        assert!(state
            .zones
            .cards_in_zone(Zone::Deck, PlayerId::new(1))
            .expect("deck")
            .contains(&card));
        Ok(())
    }

    #[test]
    fn counter_costs_remove_ink_drops_and_fail_loudly_on_other_kinds() -> TestResult {
        // Exactly two counter kinds exist; only ink drops can be removed by
        // a cost (CR 1.13.1, CR 1.13.1.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        state.add_ink_drop_counters(PlayerId::new(1), 2)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &ink_drop_cost(2), &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.removed_ink_drop_counters, 2);

        let damage = CostExpr::RemoveCounters(CounterSelection {
            counter: CounterId::new("damage").expect("valid"),
            quantity: Quantity::Exactly(1),
        });
        assert!(matches!(
            plan_payment(&state, &damage, &ctx, &mut DeterministicChoices),
            Err(GameStateError::UnsupportedValue(_))
        ));
        Ok(())
    }

    #[test]
    fn lore_loss_obligations_lose_lore_with_a_zero_floor() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        state.gain_lore(PlayerId::new(1), 5)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &lore_cost(2), &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.lore_lost, vec![(PlayerId::new(1), 2)]);
        assert_eq!(state.lore_of(PlayerId::new(1))?, 3);

        pay_cost(&mut state, &lore_cost(9), &ctx, &mut DeterministicChoices)?;
        assert_eq!(state.lore_of(PlayerId::new(1))?, 0);
        Ok(())
    }

    #[test]
    fn nested_all_flattens_into_one_plan() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![CostExpr::All(vec![ink(1), ink(1)]), CostExpr::None]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;

        assert_eq!(record.paid_ink_cards.len(), 2);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 0);
        Ok(())
    }

    #[test]
    fn one_of_selects_exactly_one_complete_branch() -> TestResult {
        // A player chooses one option and ignores the others (CR 4.3.2.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let hand = hand_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::OneOf(vec![ink(3), CostExpr::All(vec![ink(1), discard_cost(1)])]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // Branch 0 is unpayable (needs 3 ink), so the planner falls through
        // to branch 1.
        let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.branch, Some(1));
        assert_eq!(record.paid_ink_cards, vec![first]);
        assert!(state
            .zones
            .cards_in_zone(Zone::Discard, PlayerId::new(1))
            .expect("discard")
            .contains(&hand));

        // An explicit branch choice is honored when it can be paid.
        let _third = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _fourth = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _fifth = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let plan = plan_payment(&state, &cost, &ctx, &mut FixedBranch(0))?;
        assert_eq!(plan.branch, Some(0));
        Ok(())
    }

    #[test]
    fn no_payable_branch_fails_without_side_effects() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _only = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::OneOf(vec![ink(5), ink(6)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let before = state.clone();

        assert!(matches!(
            pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove("no payable branch"))
        ));
        assert_eq!(state, before);
    }

    #[test]
    fn commit_rechecks_the_zone_cards_were_planned_from() -> TestResult {
        // A card that moves between planning and committing is not paid from
        // its new location; the whole payment is undone (CR 1.7.6).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &discard_cost(1), &ctx, &mut DeterministicChoices)?;
        // The planned hand card was moved to play before committing.
        state.move_card(
            card,
            Zone::Play,
            PlayerId::new(1),
            Visibility::FaceUp,
            Some(PlayerId::new(1)),
        )?;
        let before = state.clone();

        assert!(matches!(
            commit_payment(&mut state, &plan, &ctx),
            Err(GameStateError::InvalidMove("card is not in its planned zone"))
        ));
        assert_eq!(state, before);
        Ok(())
    }

    #[test]
    fn affected_cards_record_the_whole_stack_moved_by_the_payment() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (bottom, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        // A second card is shifted on top, so the object is a two-card stack.
        let shifter = hand_card(&mut state, "test-bear".parse().expect("id"));
        state.shift_card_onto_object(object, shifter, Visibility::FaceUp, PlayerId::new(1))?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &banish_cost(1), &ctx, &mut DeterministicChoices)?;

        let event = state.events.log.last().expect("event");
        assert!(event.affected_cards.contains(&bottom));
        assert!(event.affected_cards.contains(&shifter));
        assert_eq!(record.selected_cards, vec![shifter]);
        Ok(())
    }

    #[test]
    fn one_payment_cannot_satisfy_two_obligations() {
        // Each payment applies to only one cost (CR 1.5.3).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let _only_ink = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        // Two exert leaves with different queries but one candidate.
        let double_exert = CostExpr::All(vec![exert_cost(1), exert_cost(1)]);
        assert!(plan_payment(&state, &double_exert, &ctx, &mut DeterministicChoices).is_err());

        // Two ink leaves cannot share one ink card.
        let double_ink = CostExpr::All(vec![ink(1), ink(1)]);
        assert!(plan_payment(&state, &double_ink, &ctx, &mut DeterministicChoices).is_err());
    }

    #[test]
    fn payment_order_does_not_change_outcome() -> TestResult {
        // Costs can be paid in any order (CR 4.3.2.4).
        let build = |order: bool| -> Result<GameState, GameStateError> {
            let mut state = two_players();
            load(&mut state, character("test-bear", 3));
            let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
            let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
            let cost = if order {
                CostExpr::All(vec![ink(1), exert_cost(1)])
            } else {
                CostExpr::All(vec![exert_cost(1), ink(1)])
            };
            let ctx = PaymentContext::for_effect(
                PaymentPurpose::EffectCost,
                PlayerId::new(1),
                Some(object),
                EventCause::Ability,
            );
            pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;
            Ok(state)
        };

        let ink_first = build(true)?;
        let exert_first = build(false)?;
        assert_eq!(ink_first, exert_first);
        Ok(())
    }

    #[test]
    fn failed_payment_rolls_back_with_no_partial_state_or_events() -> TestResult {
        // An illegal action is undone with all payments undone (CR 1.7.6).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &ink(2), &ctx, &mut DeterministicChoices)?;
        // The state changed between planning and committing: one planned ink
        // card is no longer ready.
        state.exert_ink(second)?;
        let before = state.clone();
        assert!(matches!(
            commit_payment(&mut state, &plan, &ctx),
            Err(GameStateError::InvalidMove("ink card is not ready in the inkwell"))
        ));

        assert_eq!(state, before);
        assert_eq!(state.events.log, []);
        assert_eq!(state.payments.history, []);
        assert!(
            state.resources.exerted_ink.contains(&second)
                && !state.resources.exerted_ink.contains(&first)
        );
        Ok(())
    }

    #[test]
    fn failed_payment_un_exerts_tentatively_spent_ink() -> TestResult {
        // A failed ink payment readies the ink it exerted (CR 1.7.7).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &ink(2), &ctx, &mut DeterministicChoices)?;
        state.exert_ink(second)?;

        assert!(commit_payment(&mut state, &plan, &ctx).is_err());
        assert!(!state.resources.exerted_ink.contains(&first));
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1);
        Ok(())
    }

    #[test]
    fn pay_then_skips_the_dependent_effect_when_the_payment_fails() -> TestResult {
        // If part [A] cannot be performed, the effect cannot continue
        // (CR 6.1.5.1).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _only = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let before = state.clone();

        let ran = pay_then(
            &mut state,
            &ink(3),
            &ctx,
            PayGate::Mandatory,
            &mut DeterministicChoices,
            |state, _record| {
                state.gain_lore(PlayerId::new(1), 1)?;
                Ok(())
            },
        )?;

        assert!(ran.is_none());
        assert_eq!(state, before);
        Ok(())
    }

    #[test]
    fn pay_then_runs_the_dependent_effect_with_the_record_on_success() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let mut bound_ink: Vec<CardInstanceId> = Vec::new();
        let ran = pay_then(
            &mut state,
            &ink(1),
            &ctx,
            PayGate::Mandatory,
            &mut DeterministicChoices,
            |_state, record| {
                bound_ink = record.paid_ink_cards.clone();
                Ok(())
            },
        )?;

        assert!(ran.is_some());
        assert_eq!(bound_ink.len(), 1);
        assert_eq!(state.payments.history.len(), 1);
        Ok(())
    }

    #[test]
    fn optional_pay_then_failure_behaves_like_declining() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let before = state.clone();

        let outcome = resolve_pay_then(
            &mut state,
            &ink(1),
            &ctx,
            PayGate::Optional,
            &mut DeterministicChoices,
        )?;
        assert_eq!(outcome, PayThenOutcome::Declined);
        assert_eq!(state, before);
        Ok(())
    }

    #[test]
    fn requirement_ink_is_paid_before_dependent_selections() -> TestResult {
        // Requirement ink is paid before the dependent selection is checked
        // (CR 6.7.3.1-6.7.3.3).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let cost = CostExpr::All(vec![exert_cost(1), ink(1)]);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        let plan = plan_payment(&state, &cost, &ctx, &mut DeterministicChoices)?;
        assert!(matches!(plan.operations[0], PaymentOperation::ExertInk { .. }));
        assert!(matches!(plan.operations[1], PaymentOperation::ExertObject { .. }));
        Ok(())
    }

    #[test]
    fn reduction_does_not_change_printed_or_declared_cost() -> TestResult {
        // A cost cannot change; payment modifiers adjust the total paid
        // (CR 1.5.4, CR 4.3.2.3).
        let mut state = two_players();
        let definition = character("test-bear", 3);
        let printed = definition.cost;
        load(&mut state, definition);
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let _ink_first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _ink_second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_payment_modifier(
            -1,
            PaymentModifierScope::NextCardPlayed { filter: Some(KindFilter::Character) },
            PlayerId::new(1),
            None,
            Duration::ThisTurn,
            None,
            None,
        )?;
        let ctx = play_ctx(PaymentPurpose::PlayCard, card);

        let plan = plan_card_play(
            &state,
            PlayerId::new(1),
            card,
            &ResolvedPlayOption {
                index: 0,
                kind: PlayOptionKind::Normal,
                declared: ink(3),
                quoted: QuotedCost::Ink(2),
            },
            &mut DeterministicChoices,
        )?;
        assert_eq!(plan.declared_ink, 3);
        assert_eq!(plan.quoted_ink, 2);
        assert_eq!(plan.modifier_adjustment, -1);
        assert_eq!(plan.consumed_modifiers.len(), 1);

        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.declared_ink, 3);
        assert_eq!(record.quoted_ink, 2);
        assert_eq!(record.modifier_adjustment, -1);
        assert_eq!(
            state.definition(&"test-bear".parse().expect("id")).expect("definition").cost,
            printed
        );
        assert!(state.payments.modifiers.is_empty());
        assert_eq!(record.paid_ink_cards.len(), 2);
        Ok(())
    }

    #[test]
    fn quote_keeps_declaration_and_quote_distinct() -> TestResult {
        let mut state = two_players();
        let definition = character("test-bear", 3);
        load(&mut state, definition);
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        state.add_payment_modifier(
            -1,
            PaymentModifierScope::NextCardPlayed { filter: None },
            PlayerId::new(1),
            None,
            Duration::UntilConsumed,
            None,
            None,
        )?;

        let quoted = state.quote_cost(
            &ink(3),
            PlayerId::new(1),
            None,
            Some(card),
            state.definition(&"test-bear".parse().expect("id")),
        )?;
        let declared = state.quote_declared_cost(&ink(3), PlayerId::new(1), None)?;
        assert_eq!(quoted, QuotedCost::Ink(2));
        assert_eq!(declared, QuotedCost::Ink(3));
        Ok(())
    }

    #[test]
    fn modifier_is_consumed_even_by_a_free_play() -> TestResult {
        // Modifiers apply to alternate-cost plays including free play and
        // are consumed by it (CR 4.3.6).
        let mut state = two_players();
        let mut definition = character("test-bear", 5);
        definition.play_options = vec![crate::expression::cost::PlayOption {
            kind: PlayOptionKind::Free,
            cost: CostExpr::None,
        }];
        load(&mut state, definition);
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));
        state.add_payment_modifier(
            -2,
            PaymentModifierScope::NextCardPlayed { filter: None },
            PlayerId::new(1),
            None,
            Duration::UntilConsumed,
            None,
            None,
        )?;

        let option =
            choose_play_option(&state, PlayerId::new(1), card, Some(1), &mut DeterministicChoices)?;
        assert_eq!(option.kind, PlayOptionKind::Free);
        let plan =
            plan_card_play(&state, PlayerId::new(1), card, &option, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, []);
        assert_eq!(plan.consumed_modifiers.len(), 1);

        let ctx = play_ctx(PaymentPurpose::AlternateCost, card);
        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.modifier_adjustment, -2);
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        assert!(state.payments.modifiers.is_empty());
        assert_eq!(state.payments.history.len(), 1);
        Ok(())
    }

    #[test]
    fn only_one_play_option_is_selected_and_applied() -> TestResult {
        let mut state = two_players();
        let mut definition = character("test-bear", 5);
        definition.play_options = vec![crate::expression::cost::PlayOption {
            kind: PlayOptionKind::Free,
            cost: CostExpr::None,
        }];
        load(&mut state, definition);
        for _ in 0..5 {
            let _ = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        }
        let card = hand_card(&mut state, "test-bear".parse().expect("id"));

        // Free play: no ink is exerted even though the player has it.
        let free =
            choose_play_option(&state, PlayerId::new(1), card, Some(1), &mut DeterministicChoices)?;
        let plan =
            plan_card_play(&state, PlayerId::new(1), card, &free, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, []);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 5);

        // Normal play: exactly the declared cost is planned.
        let normal =
            choose_play_option(&state, PlayerId::new(1), card, Some(0), &mut DeterministicChoices)?;
        let plan =
            plan_card_play(&state, PlayerId::new(1), card, &normal, &mut DeterministicChoices)?;
        assert_eq!(plan.quoted_ink, 5);
        assert!(plan
            .operations
            .iter()
            .all(|operation| matches!(operation, PaymentOperation::ExertInk { .. })));
        Ok(())
    }

    #[test]
    fn shift_accepts_non_ink_costs_and_target_requirements() -> TestResult {
        // Shift is a complete option with its own cost and target
        // requirement, not a numeric discount (CR 8.10.2, CR 8.10.3).
        let mut state = two_players();
        let shifter = character_with(
            "mirror-mage",
            4,
            vec![Keyword::Shift {
                cost: Box::new(discard_cost(1)),
                target_requirement: ShiftTargetRequirement::SameName,
            }],
        );
        load(&mut state, shifter);
        let target_definition = named_character("mirror-mage-elder", "Elder Bear", 2);
        load(&mut state, target_definition);
        let shifting = hand_card(&mut state, "mirror-mage".parse().expect("id"));
        let (_, target) = in_play(&mut state, "mirror-mage".parse().expect("id"));
        let (_, other) = in_play(&mut state, "mirror-mage-elder".parse().expect("id"));

        // Same-name target is legal and the discard cost is planned.
        let record =
            pay_shift(&mut state, PlayerId::new(1), shifting, target, &mut DeterministicChoices)?;
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        assert_eq!(record.selected_cards.len(), 1);

        // A different-name target does not satisfy the requirement.
        let second_copy = hand_card(&mut state, "mirror-mage".parse().expect("id"));
        assert!(matches!(
            plan_shift(&state, PlayerId::new(1), second_copy, other, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove(
                "shift target does not satisfy the keyword's requirement"
            ))
        ));

        // An ink Shift cost is planned through the same algebra.
        let ink_shifter = character_with(
            "mirror-mage-two",
            4,
            vec![Keyword::Shift {
                cost: Box::new(ink(2)),
                target_requirement: ShiftTargetRequirement::SameName,
            }],
        );
        load(&mut state, ink_shifter);
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let _another = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let shifting_ink = hand_card(&mut state, "mirror-mage-two".parse().expect("id"));
        let plan =
            plan_shift(&state, PlayerId::new(1), shifting_ink, target, &mut DeterministicChoices)?;
        assert_eq!(plan.quoted_ink, 2);
        Ok(())
    }

    #[test]
    fn shift_matches_a_classification_target_requirement() -> TestResult {
        // CR 8.10.3: a classification requirement is satisfied by a target
        // carrying that classification, not by an empty match.
        let mut state = two_players();
        let mut shifter = character_with("fairy-champion", 4, vec![]);
        shifter.keywords = vec![Keyword::Shift {
            cost: Box::new(ink(2)),
            target_requirement: ShiftTargetRequirement::Classification(
                Classification::from_unchecked("Fairy".to_owned()),
            ),
        }];
        load(&mut state, shifter);
        let mut target = named_character("fairy-elder", "Elder Fairy", 2);
        target.classifications = vec![Classification::from_unchecked("Fairy".to_owned())];
        load(&mut state, target);
        let other = named_character("plain-elder", "Elder Bear", 2);
        load(&mut state, other);

        let shifting = hand_card(&mut state, "fairy-champion".parse().expect("id"));
        let (_, target_object) = in_play(&mut state, "fairy-elder".parse().expect("id"));
        let (_, other_object) = in_play(&mut state, "plain-elder".parse().expect("id"));
        let _ink1 = inkwell_card(&mut state, "fairy-champion".parse().expect("id"));
        let _ink2 = inkwell_card(&mut state, "fairy-champion".parse().expect("id"));

        let record = pay_shift(
            &mut state,
            PlayerId::new(1),
            shifting,
            target_object,
            &mut DeterministicChoices,
        )?;
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);

        let second = hand_card(&mut state, "fairy-champion".parse().expect("id"));
        assert!(matches!(
            plan_shift(&state, PlayerId::new(1), second, other_object, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove(
                "shift target does not satisfy the keyword's requirement"
            ))
        ));
        Ok(())
    }

    #[test]
    fn shift_named_requirement_accepts_either_name_and_dual_named_targets() -> TestResult {
        // "named Flotsam or Jetsam" (CR 8.10.1) accepts a character with
        // either name, including through a dual-named target's also_named.
        let mut state = two_players();
        load(
            &mut state,
            character_with(
                "entangling-eels",
                6,
                vec![Keyword::Shift {
                    cost: Box::new(discard_cost(2)),
                    target_requirement: ShiftTargetRequirement::Named(vec![
                        "Flotsam".to_owned(),
                        "Jetsam".to_owned(),
                    ]),
                }],
            ),
        );
        load(&mut state, named_character("flotsam-spy", "Flotsam", 5));
        load(&mut state, named_character("jetsam-spy", "Jetsam", 5));
        load(&mut state, named_character("ursula-bride", "Ursula", 4));
        let mut dual = named_character("flotsam-and-jetsam", "Flotsam & Jetsam", 6);
        dual.name.also_named = vec!["Flotsam".to_owned(), "Jetsam".to_owned()];
        load(&mut state, dual);

        let shifting = hand_card(&mut state, "entangling-eels".parse().expect("id"));
        let (_, flotsam) = in_play(&mut state, "flotsam-spy".parse().expect("id"));
        let (_, jetsam) = in_play(&mut state, "jetsam-spy".parse().expect("id"));
        let (_, ursula) = in_play(&mut state, "ursula-bride".parse().expect("id"));
        let (_, both) = in_play(&mut state, "flotsam-and-jetsam".parse().expect("id"));

        let targets = shift_targets(&state, PlayerId::new(1), shifting)?;
        assert_eq!(targets.len(), 3);
        assert!(targets.contains(&flotsam));
        assert!(targets.contains(&jetsam));
        assert!(targets.contains(&both));
        assert!(!targets.contains(&ursula));

        let _first = hand_card(&mut state, "ursula-bride".parse().expect("id"));
        let _second = hand_card(&mut state, "ursula-bride".parse().expect("id"));
        let record =
            pay_shift(&mut state, PlayerId::new(1), shifting, flotsam, &mut DeterministicChoices)?;
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        assert_eq!(record.selected_cards.len(), 2);
        assert_eq!(record.quoted_ink, 0);
        assert_eq!(record.paid_ink_cards, []);

        // The same target requirement refuses an unrelated name.
        let second_copy = hand_card(&mut state, "entangling-eels".parse().expect("id"));
        assert!(matches!(
            plan_shift(&state, PlayerId::new(1), second_copy, ursula, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove(
                "shift target does not satisfy the keyword's requirement"
            ))
        ));
        Ok(())
    }

    #[test]
    fn shift_discard_cost_respects_its_kind_filter_and_requires_full_payment() -> TestResult {
        // "Shift: Discard a song card" cannot be paid with a non-song action.
        let mut state = two_players();
        let cost = CostExpr::Discard(Box::new(selection(
            Zone::Hand,
            KindFilter::Song,
            Quantity::Exactly(1),
        )));
        let mut bride = character_with(
            "erics-bride",
            4,
            vec![Keyword::Shift {
                cost: Box::new(cost),
                target_requirement: ShiftTargetRequirement::SameName,
            }],
        );
        bride.name.name = "Ursula".to_owned();
        load(&mut state, bride);
        load(&mut state, named_character("ursula-deceiver", "Ursula", 2));
        load(&mut state, song("a-song", 2));
        load(&mut state, action_card("a-non-song", 2));

        let shifting = hand_card(&mut state, "erics-bride".parse().expect("id"));
        let (_, target) = in_play(&mut state, "ursula-deceiver".parse().expect("id"));
        let _action = hand_card(&mut state, "a-non-song".parse().expect("id"));

        assert!(matches!(
            plan_shift(&state, PlayerId::new(1), shifting, target, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove("selection does not satisfy its quantity"))
        ));

        let the_song = hand_card(&mut state, "a-song".parse().expect("id"));
        let record =
            pay_shift(&mut state, PlayerId::new(1), shifting, target, &mut DeterministicChoices)?;
        assert_eq!(record.selected_cards, vec![the_song]);
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        Ok(())
    }

    #[test]
    fn shift_remove_ink_drops_cost_does_not_pay_ink() -> TestResult {
        // "Shift Remove 2 ink drops" consumes counters, not ink cards.
        let mut state = two_players();
        let mut amped = character_with(
            "amped-up",
            5,
            vec![Keyword::Shift {
                cost: Box::new(ink_drop_cost(2)),
                target_requirement: ShiftTargetRequirement::SameName,
            }],
        );
        amped.name.name = "Baymax".to_owned();
        load(&mut state, amped);
        load(&mut state, named_character("baymax-giant-robot", "Baymax", 3));
        let shifting = hand_card(&mut state, "amped-up".parse().expect("id"));
        let (_, target) = in_play(&mut state, "baymax-giant-robot".parse().expect("id"));

        state.add_ink_drop_counters(PlayerId::new(1), 1)?;
        assert!(matches!(
            plan_shift(&state, PlayerId::new(1), shifting, target, &mut DeterministicChoices),
            Err(GameStateError::InsufficientInkDropCounters { available: 1, requested: 2 })
        ));

        state.add_ink_drop_counters(PlayerId::new(1), 1)?;
        let record =
            pay_shift(&mut state, PlayerId::new(1), shifting, target, &mut DeterministicChoices)?;
        assert_eq!(record.removed_ink_drop_counters, 2);
        assert!(record.used_kind(PaymentKind::InkDrop));
        assert!(!record.used_kind(PaymentKind::Ink));
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1))?, 0);
        Ok(())
    }

    #[test]
    fn singing_exerts_one_eligible_character() -> TestResult {
        // A song is sung by exerting a ready, dry character with enough cost
        // (CR 5.4.4.2, CR 3.2.2.1).
        let mut state = two_players();
        load(&mut state, song("test-song", 3));
        load(&mut state, character("test-bear", 4));
        let song_card = hand_card(&mut state, "test-song".parse().expect("id"));
        let (_, singer) = in_play(&mut state, "test-bear".parse().expect("id"));

        let record = sing_song(&mut state, PlayerId::new(1), song_card, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![singer]);
        assert_eq!(record.purpose, PaymentPurpose::AlternateCost);
        assert!(!state.objects.get(&singer).expect("object").ready);

        // Ineligible singers cannot be planned: exerted, drying, or too cheap.
        let (_, exerted) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.exert_object(exerted)?;
        let second_song = hand_card(&mut state, "test-song".parse().expect("id"));
        assert!(sing_song(&mut state, PlayerId::new(1), second_song, &mut DeterministicChoices)
            .is_err());

        let (_, drying) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.objects.get_mut(&drying).expect("object").drying = true;
        let third_song = hand_card(&mut state, "test-song".parse().expect("id"));
        assert!(
            sing_song(&mut state, PlayerId::new(1), third_song, &mut DeterministicChoices).is_err()
        );

        load(&mut state, character("cheap-bear", 2));
        let _ = in_play(&mut state, "cheap-bear".parse().expect("id"));
        let fourth_song = hand_card(&mut state, "test-song".parse().expect("id"));
        assert!(sing_song(&mut state, PlayerId::new(1), fourth_song, &mut DeterministicChoices)
            .is_err());
        Ok(())
    }

    #[test]
    fn singer_keyword_counts_as_its_value_while_singing() -> TestResult {
        // Singer N means the character counts as cost N only while singing
        // (CR 8.11.1).
        let mut state = two_players();
        load(&mut state, song("test-song", 4));
        load(&mut state, character_with("test-bear", 2, vec![Keyword::Singer(5)]));
        let definition = state
            .definition(&"test-bear".parse::<CardDefinitionId>().expect("id"))
            .expect("definition")
            .clone();
        assert_eq!(effective_singing_cost(&definition), 5);

        let song_card = hand_card(&mut state, "test-song".parse().expect("id"));
        let (_, singer) = in_play(&mut state, "test-bear".parse().expect("id"));
        let record = sing_song(&mut state, PlayerId::new(1), song_card, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![singer]);
        Ok(())
    }

    #[test]
    fn a_granted_singer_sings_while_the_grant_lasts() -> TestResult {
        // A granted Singer N counts as cost N only while the grant is active
        // (CR 8.11.1); without it the character sings as its printed ink
        // cost, too low for this song.
        let mut state = two_players();
        load(&mut state, song("test-song", 4));
        load(&mut state, character("test-bear", 2));
        let (_, singer) = in_play(&mut state, "test-bear".parse().expect("id"));
        assert_eq!(
            singing_candidates(&state, PlayerId::new(1), 4)?,
            Vec::<ObjectInstanceId>::new()
        );

        state.grant_keyword(
            singer,
            Keyword::Singer(5),
            None,
            Duration::ThisTurn,
            PlayerId::new(1),
            None,
        )?;
        assert_eq!(effective_singing_cost_of(&state, singer)?, 5);
        assert_eq!(singing_candidates(&state, PlayerId::new(1), 4)?, vec![singer]);

        state.advance_turn()?;
        assert_eq!(
            singing_candidates(&state, PlayerId::new(1), 4)?,
            Vec::<ObjectInstanceId>::new(),
            "the expired grant no longer lets the character sing"
        );
        Ok(())
    }

    /// A character carrying a continuous `SingingCost` static of `amount`
    /// applied to every character in play — the atlantica-concert-hall
    /// "characters count as having +N cost to sing songs while here" shape.
    fn singing_cost_watcher(
        id: &str,
        amount: i32,
        condition: Option<ConditionExpr>,
    ) -> CardDefinition {
        let mut definition = character(id, 0);
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("TEST SINGING COST".to_string()),
            text: None,
            condition,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::SingingCost {
                target: StaticTarget::Query(Box::new(query(Zone::Play, KindFilter::Character))),
                amount: Box::new(ValueExpr::Fixed(amount)),
            },
        }))];
        definition
    }

    #[test]
    fn a_singing_cost_static_raises_the_cost_characters_count_as() -> TestResult {
        // CR 5.4.4.2: the continuous modification sums into the effective
        // singing cost on top of the printed ink cost or Singer value.
        let mut state = two_players();
        load(&mut state, song("test-song", 4));
        load(&mut state, character("test-singer", 2));
        load(&mut state, character_with("test-bear", 2, vec![Keyword::Singer(5)]));
        load(&mut state, singing_cost_watcher("test-watcher", 2, None));
        let (_, singer) = in_play(&mut state, "test-singer".parse().expect("id"));
        let (_, bear) = in_play(&mut state, "test-bear".parse().expect("id"));
        let (_, watcher) = in_play(&mut state, "test-watcher".parse().expect("id"));

        // The printed-2 singer counts as 4 and can now sing the cost-4
        // song; the Singer-5 bear counts as 7 and joins it.
        assert_eq!(effective_singing_cost_of(&state, singer)?, 4);
        assert_eq!(effective_singing_cost_of(&state, bear)?, 7);
        assert_eq!(singing_candidates(&state, PlayerId::new(1), 4)?, vec![singer, bear]);

        // The watcher carries the static itself: its printed 0 raises to 2,
        // still below the song's cost.
        assert_eq!(effective_singing_cost_of(&state, watcher)?, 2);
        Ok(())
    }

    #[test]
    fn a_gated_singing_cost_static_contributes_only_while_its_condition_holds() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-singer", 2));
        // A condition that never holds in a state-only scope: no character
        // sits in any inkwell.
        let never = Some(ConditionExpr::Predicate(Predicate::CardExists(Box::new(query(
            Zone::Inkwell,
            KindFilter::Character,
        )))));
        load(&mut state, singing_cost_watcher("test-watcher", 2, never));
        let (_, singer) = in_play(&mut state, "test-singer".parse().expect("id"));
        let (_, watcher) = in_play(&mut state, "test-watcher".parse().expect("id"));

        assert_eq!(
            effective_singing_cost_of(&state, singer)?,
            2,
            "the gated static contributes nothing"
        );
        assert_eq!(effective_singing_cost_of(&state, watcher)?, 0);
        Ok(())
    }

    #[test]
    fn a_negative_singing_cost_static_floors_at_zero() -> TestResult {
        // A reduction can never make a singing cost negative.
        let mut state = two_players();
        load(&mut state, character("test-singer", 2));
        load(&mut state, singing_cost_watcher("test-watcher", -5, None));
        let (_, singer) = in_play(&mut state, "test-singer".parse().expect("id"));
        let (_, watcher) = in_play(&mut state, "test-watcher".parse().expect("id"));

        assert_eq!(effective_singing_cost_of(&state, singer)?, 0);
        assert_eq!(effective_singing_cost_of(&state, watcher)?, 0);
        Ok(())
    }

    #[test]
    fn exert_eligibility_follows_the_paying_context() -> TestResult {
        // Activated abilities and singing require a dry character; effect
        // exerts do not (CR 1.7.5, CR 3.2.2.1, CR 4.4.2.1).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.objects.get_mut(&object).expect("object").drying = true;

        let ability_ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        )
        .with_eligibility(ExertEligibility::ReadyAndDry);
        assert!(
            plan_payment(&state, &exert_cost(1), &ability_ctx, &mut DeterministicChoices).is_err()
        );

        let effect_ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );
        let plan = plan_payment(&state, &exert_cost(1), &effect_ctx, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, vec![PaymentOperation::ExertObject { object }]);
        Ok(())
    }

    #[test]
    fn source_exert_cost_uses_only_the_source_object() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        load(&mut state, character("test-cub", 3));
        let (_, source) = in_play(&mut state, "test-bear".parse().expect("id"));
        let (_, other) = in_play(&mut state, "test-cub".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(source),
            EventCause::Ability,
        );

        let plan = plan_payment(&state, &CostExpr::ExertSource, &ctx, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, vec![PaymentOperation::ExertObject { object: source }]);
        assert!(!plan.operations.contains(&PaymentOperation::ExertObject { object: other }));
        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.exerted_objects, vec![source]);
        assert!(!state.objects.get(&source).expect("source").ready);
        assert!(state.objects.get(&other).expect("other").ready);
        Ok(())
    }

    #[test]
    fn source_exert_cost_requires_a_ready_source() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, source) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.exert_object(source)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(source),
            EventCause::Ability,
        );
        assert!(
            plan_payment(&state, &CostExpr::ExertSource, &ctx, &mut DeterministicChoices).is_err()
        );

        let without_source = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        assert!(plan_payment(
            &state,
            &CostExpr::ExertSource,
            &without_source,
            &mut DeterministicChoices
        )
        .is_err());
        Ok(())
    }

    #[test]
    fn source_banish_cost_moves_the_source_object_to_discard() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (instance, source) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(source),
            EventCause::Ability,
        );

        let plan = plan_payment(&state, &CostExpr::BanishSource, &ctx, &mut DeterministicChoices)?;
        assert_eq!(
            plan.operations,
            vec![PaymentOperation::BanishCard { instance, from: Zone::Play }]
        );
        commit_payment(&mut state, &plan, &ctx)?;
        assert!(!state.objects.contains_key(&source));
        assert!(state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1))?.contains(&instance));
        Ok(())
    }

    #[test]
    fn free_ability_cost_keeps_source_exert() {
        let cost = CostExpr::All(vec![ink(2), CostExpr::ExertSource]);
        assert_eq!(free_ability_cost(&cost), CostExpr::ExertSource);
    }

    #[test]
    fn free_ability_use_still_pays_exert() -> TestResult {
        // Free ability use ignores all costs except the exert symbol
        // (CR 1.5.5.4, CR 6.1.7.1).
        let cost = CostExpr::All(vec![ink(2), exert_cost(1)]);
        let reduced = free_ability_cost(&cost);
        assert_eq!(reduced, exert_cost(1));

        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );
        // No ink exists at all, yet the exert is still paid.
        let record = pay_cost(&mut state, &reduced, &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![object]);
        assert_eq!(record.paid_ink_cards, []);
        Ok(())
    }

    #[test]
    fn cost_produced_context_resolves_from_the_record() -> TestResult {
        // Singers remain references and selections are queryable through the
        // completed payment context (docs cost-produced context).
        let mut state = two_players();
        load(&mut state, song("test-song", 2));
        load(&mut state, character("test-bear", 4));
        let song_card = hand_card(&mut state, "test-song".parse().expect("id"));
        let (singer_card, singer) = in_play(&mut state, "test-bear".parse().expect("id"));

        let record = sing_song(&mut state, PlayerId::new(1), song_card, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![singer]);
        assert_eq!(record.source_instance, Some(song_card));
        let stored = state.payment_record(record.id).expect("record");
        assert_eq!(stored.exerted_objects, vec![singer]);
        assert!(state
            .objects
            .get(&singer)
            .expect("object")
            .stack
            .entries()
            .iter()
            .any(|entry| entry.instance_id == singer_card));
        Ok(())
    }

    #[test]
    fn payment_purpose_history_distinguishes_ink_from_other_removal() -> TestResult {
        // Card text can tell paying ink from removing ink drops for another
        // purpose (CR 1.13.1.2).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_ink_drop_counters(PlayerId::new(1), 2)?;
        let play_ctx = PaymentContext::for_effect(
            PaymentPurpose::PlayCard,
            PlayerId::new(1),
            None,
            EventCause::Command,
        );
        let effect_ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        pay_cost(&mut state, &ink(1), &play_ctx, &mut DeterministicChoices)?;
        pay_cost(&mut state, &ink_drop_cost(1), &effect_ctx, &mut DeterministicChoices)?;

        let used = |payment: PaymentKind, purpose: PaymentPurpose| -> Result<i64, GameStateError> {
            state.evaluate_value(
                &ValueExpr::EventCount(crate::expression::values::EventQuery::WasPaymentUsed {
                    payment,
                    purpose,
                }),
                None,
                None,
                PlayerId::new(1),
            )
        };
        assert_eq!(used(PaymentKind::Ink, PaymentPurpose::PlayCard)?, 1);
        assert_eq!(used(PaymentKind::InkDrop, PaymentPurpose::PlayCard)?, 0);
        assert_eq!(used(PaymentKind::InkDrop, PaymentPurpose::EffectCost)?, 1);
        assert_eq!(used(PaymentKind::Ink, PaymentPurpose::EffectCost)?, 0);

        let history = &state.payments.history;
        assert!(history[0].used_kind(PaymentKind::Ink));
        assert!(history[1].used_kind(PaymentKind::InkDrop));
        Ok(())
    }

    #[test]
    fn payment_events_are_emitted_only_after_success() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // The failed payment emits nothing (CR 1.7.6.2).
        assert!(pay_cost(&mut state, &ink(5), &ctx, &mut DeterministicChoices).is_err());
        assert_eq!(state.events.log, []);

        let record = pay_cost(&mut state, &ink(1), &ctx, &mut DeterministicChoices)?;
        assert_eq!(state.events.log.len(), 1);
        let event = &state.events.log[0];
        assert_eq!(event.kind, EventKind::PaymentApplied);
        assert_eq!(event.payment.map(|provenance| provenance.id), Some(record.id));
        assert_eq!(
            event.payment.map(|provenance| provenance.purpose),
            Some(PaymentPurpose::EffectCost)
        );
        assert_eq!(event.affected_cards.len(), 1);
        Ok(())
    }

    #[test]
    fn additional_turn_action_costs_plan_through_the_shared_algebra() -> TestResult {
        // Additional costs are collected and validated generically
        // (CR 4.5.1.2, CR 4.6.4.3).
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::TurnAction,
            PlayerId::new(1),
            Some(object),
            EventCause::Command,
        );

        // A synthetic additional cost on questing: exert this character.
        let plan = plan_turn_action_payment(
            &state,
            &ctx,
            None,
            &[CostExpr::Exert(Box::new(selection(
                Zone::Play,
                KindFilter::Character,
                Quantity::Exactly(1),
            )))],
            &mut DeterministicChoices,
        )?;
        let record = commit_payment(&mut state, &plan, &ctx)?;
        assert_eq!(record.purpose, PaymentPurpose::TurnAction);
        assert_eq!(record.exerted_objects, vec![object]);

        // An additional play cost is planned together with the main cost in
        // one plan, so resources cannot be double-spent.
        state.ready_object(object)?;
        let plan = plan_turn_action_payment(
            &state,
            &ctx,
            Some(&ink(1)),
            &[exert_cost(1)],
            &mut DeterministicChoices,
        )?;
        assert_eq!(plan.operations.len(), 2);
        assert_eq!(plan.declared_ink, 1);
        Ok(())
    }

    #[test]
    fn custom_choices_control_branches_selections_and_splits() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let first = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let second = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.add_ink_drop_counters(PlayerId::new(1), 2)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // Counters before cards: the split choice is honored.
        let record = pay_cost(&mut state, &ink(2), &ctx, &mut SplitChoices(2))?;
        assert_eq!(record.paid_ink_cards, []);
        assert_eq!(record.removed_ink_drop_counters, 2);

        // Specific ink cards are chosen over the deterministic default.
        let record = pay_cost(&mut state, &ink(1), &ctx, &mut PickedInk(vec![second]))?;
        assert_eq!(record.paid_ink_cards, vec![second]);
        assert!(!state.resources.exerted_ink.contains(&first));

        // A split that does not cover the obligation exactly fails.
        let plan_error = plan_payment(&state, &ink(1), &ctx, &mut SplitChoices(0));
        assert!(matches!(
            plan_error,
            Err(GameStateError::InvalidMove(
                "ink payment split does not satisfy the obligation exactly"
            ))
        ));
        Ok(())
    }

    #[test]
    fn unsatisfiable_selections_and_unsupported_shapes_fail_loudly() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        // No characters besides the source, so a two-card exert cannot plan.
        assert!(plan_payment(&state, &exert_cost(2), &ctx, &mut DeterministicChoices).is_err());

        // A name filter is not supported by the planner yet.
        let mut filtered = selection(Zone::Play, KindFilter::Character, Quantity::Exactly(1));
        filtered.query.name = Some(crate::expression::values::NameFilter {
            name: "Test Bear".to_string(),
            mode: crate::expression::values::NameMatchMode::PrintedName,
        });
        assert!(matches!(
            plan_payment(
                &state,
                &CostExpr::Exert(Box::new(filtered)),
                &ctx,
                &mut DeterministicChoices
            ),
            Err(GameStateError::UnsupportedValue(
                "card query filter not supported by the payment planner"
            ))
        ));

        // Bottom placement is not supported by the payment mover yet.
        let _hand = hand_card(&mut state, "test-bear".parse().expect("id"));
        let bottom = CostExpr::MoveCards {
            cards: Box::new(selection(Zone::Hand, KindFilter::Any, Quantity::Exactly(1))),
            destination: Zone::Deck,
            placement: Placement::Bottom,
        };
        assert!(matches!(
            plan_payment(&state, &bottom, &ctx, &mut DeterministicChoices),
            Err(GameStateError::UnsupportedValue(
                "bottom placement is not supported by the payment planner"
            ))
        ));
    }

    struct ForeignInk(Vec<CardInstanceId>);

    impl PaymentChoices for ForeignInk {
        fn choose_ink_payment(
            &mut self,
            _ready_cards: &[CardInstanceId],
            _available_counters: u32,
            _needed: u32,
        ) -> InkPayment {
            InkPayment { cards: std::mem::take(&mut self.0), counters: 0 }
        }
    }

    struct CounterHeavy(u32);

    impl PaymentChoices for CounterHeavy {
        fn choose_ink_payment(
            &mut self,
            _ready_cards: &[CardInstanceId],
            _available_counters: u32,
            needed: u32,
        ) -> InkPayment {
            InkPayment { cards: Vec::new(), counters: self.0.min(needed) }
        }
    }

    #[test]
    fn ink_choices_must_name_distinct_ready_ink_cards() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let ready = inkwell_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        let foreign = hand_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // A chosen ink card outside the ready set fails loudly.
        let mut foreign_choice = ForeignInk(vec![foreign]);
        assert!(matches!(
            pay_cost(&mut state, &ink(1), &ctx, &mut foreign_choice),
            Err(GameStateError::InvalidMove("ink payment must exert distinct ready ink cards"))
        ));

        // A duplicate submission fails the same way.
        let _second =
            inkwell_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        let mut duplicate_choice = ForeignInk(vec![ready, ready]);
        assert!(matches!(
            pay_cost(&mut state, &ink(2), &ctx, &mut duplicate_choice),
            Err(GameStateError::InvalidMove("ink payment must exert distinct ready ink cards"))
        ));

        // A counter split beyond the available counters fails loudly.
        let mut over = CounterHeavy(5);
        assert!(matches!(
            pay_cost(&mut state, &ink(1), &ctx, &mut over),
            Err(GameStateError::InvalidMove(
                "ink payment split does not satisfy the obligation exactly"
            ))
        ));
    }

    #[test]
    fn facedown_objects_are_not_payment_candidates() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let facedown = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                facedown,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("place facedown");
        let wrong_kind = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(wrong_kind, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // A facedown in-play object is not in play (CR 5.1.1.4), and a
        // hand card is not a Play-zone candidate.
        assert!(matches!(
            plan_payment(
                &state,
                &CostExpr::Banish(Box::new(selection(
                    Zone::Play,
                    KindFilter::Character,
                    Quantity::Exactly(1)
                ))),
                &ctx,
                &mut DeterministicChoices
            ),
            Err(GameStateError::InvalidMove("selection does not satisfy its quantity"))
        ));
    }

    #[test]
    fn unsupported_query_filters_fail_loudly_before_candidates_resolve() {
        let state = two_players();
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let base = selection(Zone::Play, KindFilter::Character, Quantity::Exactly(1));
        let cases: Vec<FilterCase> = vec![
            (
                "classifications",
                Box::new(|s: &mut CardSelection| {
                    s.query.classifications =
                        Some(vec![Classification::from_unchecked("Dreamborn".to_owned())]);
                }),
            ),
            (
                "name",
                Box::new(|s: &mut CardSelection| {
                    s.query.name = Some(crate::expression::values::NameFilter {
                        name: "Test Bear".to_string(),
                        mode: crate::expression::values::NameMatchMode::PrintedName,
                    });
                }),
            ),
            (
                "inks",
                Box::new(|s: &mut CardSelection| {
                    s.query.inks = Some(InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"));
                }),
            ),
            (
                "stat",
                Box::new(|s: &mut CardSelection| {
                    s.query.stat = Some(crate::expression::values::StatFilter {
                        characteristic: Characteristic::Strength,
                        op: crate::expression::values::ComparisonOp::Greater,
                        value: Box::new(ValueExpr::Fixed(1)),
                    });
                }),
            ),
            (
                "group",
                Box::new(|s: &mut CardSelection| {
                    s.query.group = Some(crate::expression::values::GroupFilter {
                        group: BindingId::new("g").expect("valid"),
                        require_member: true,
                    });
                }),
            ),
            (
                "filter_group",
                Box::new(|s: &mut CardSelection| {
                    s.query.filter_group = Some(BindingId::new("g").expect("valid"));
                }),
            ),
            (
                "exclude",
                Box::new(|s: &mut CardSelection| {
                    s.query.exclude =
                        Some(Box::new(crate::expression::values::ReferenceExpr::Source));
                }),
            ),
            (
                "stack_position",
                Box::new(|s: &mut CardSelection| {
                    s.query.stack_position = Some(crate::expression::values::StackPosition::Top);
                }),
            ),
        ];
        for (name, apply) in cases {
            let mut candidate = base.clone();
            apply(&mut candidate);
            let planned = plan_payment(
                &state,
                &CostExpr::Banish(Box::new(candidate)),
                &ctx,
                &mut DeterministicChoices,
            );
            assert!(
                matches!(
                    planned,
                    Err(GameStateError::UnsupportedValue(
                        "card query filter not supported by the payment planner"
                    ))
                ),
                "the {name} filter must fail loudly"
            );
        }
    }

    #[test]
    fn iterated_owner_scopes_fail_in_payment_queries() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _card = hand_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let mut candidate = selection(Zone::Hand, KindFilter::Any, Quantity::Exactly(1));
        candidate.query.owner = PlayerRef::Iterated;
        assert!(matches!(
            plan_payment(
                &state,
                &CostExpr::Discard(Box::new(candidate)),
                &ctx,
                &mut DeterministicChoices
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn ready_ink_state_filters_pick_ready_cards_from_the_inkwell() {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let exerted =
            inkwell_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        state.exert_ink(exerted).expect("exert ink");
        let ready = inkwell_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let mut move_ready = selection(Zone::Inkwell, KindFilter::Any, Quantity::Exactly(1));
        move_ready.query.state = Some(StateFilter::Ready);
        let plan = plan_payment(
            &state,
            &CostExpr::MoveCards {
                cards: Box::new(move_ready),
                destination: Zone::Deck,
                placement: Placement::Top,
            },
            &ctx,
            &mut DeterministicChoices,
        )
        .expect("plan");
        assert_eq!(
            plan.operations,
            vec![PaymentOperation::MoveCard {
                instance: ready,
                from: Zone::Inkwell,
                destination: Zone::Deck,
                zone_owner: PlayerId::new(1),
                visibility: Visibility::FaceDown,
                controller: None,
            }]
        );
    }

    #[test]
    fn reductions_to_zero_ink_reserve_nothing() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _first = inkwell_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        let hand = hand_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        state
            .add_payment_modifier(
                -2,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
                None,
                None,
            )
            .expect("add modifier");
        let ctx = PaymentContext::play(
            PaymentPurpose::PlayCard,
            PlayerId::new(1),
            hand,
            EventCause::Command,
        );

        let record = pay_cost(&mut state, &ink(2), &ctx, &mut DeterministicChoices)?;
        assert!(record.paid_ink_cards.is_empty(), "nothing needed reserving");
        assert_eq!(record.quoted_ink, 0);
        assert_eq!(state.available_ink(PlayerId::new(1))?, 1, "the ready ink stayed ready");
        Ok(())
    }

    #[test]
    fn effect_costs_do_not_consume_play_modifiers() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let hand = hand_card(&mut state, "test-bear".parse::<CardDefinitionId>().expect("id"));
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
                None,
                None,
            )
            .expect("add modifier");
        // An effect cost carrying the same source instance is not a card
        // play, so the modifier neither applies nor is consumed (CR 4.3.6).
        let ctx = PaymentContext {
            purpose: PaymentPurpose::EffectCost,
            controller: PlayerId::new(1),
            source_instance: Some(hand),
            source_object: None,
            exert_eligibility: ExertEligibility::AnyReady,
            cause: EventCause::Ability,
        };
        // The reduction is applied by the quote, but a non-play cost can
        // never consume the modifier: the play-purpose filter is the net
        // that keeps "the next card you play" reductions alive (CR 4.3.6).
        let record = pay_cost(&mut state, &ink(1), &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.quoted_ink, 0);
        assert_eq!(record.consumed_modifiers, [] as [PaymentModifierId; 0]);
        assert_eq!(state.payments.modifiers.len(), 1, "the modifier survives");
        Ok(())
    }

    #[test]
    fn source_exert_plans_the_singer_and_rejects_it_when_not_eligible() -> TestResult {
        // Singing exerts the singer as the alternate cost (CR 5.4.4.2,
        // CR 8.11.1): the source object is an identity-claiming resource.
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_card, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        let record = pay_cost(&mut state, &CostExpr::ExertSource, &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.exerted_objects, vec![object]);
        assert!(!state.objects.get(&object).expect("object").ready);

        // An exerted source cannot exert again for this payment.
        assert!(matches!(
            plan_payment(&state, &CostExpr::ExertSource, &ctx, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove("object is not ready"))
        ));

        // A source that dried this turn cannot exert for a ReadyAndDry
        // context, but an AnyReady context does not care.
        state.objects.get_mut(&object).expect("object").ready = true;
        state.objects.get_mut(&object).expect("object").drying = true;
        let dry_check = plan_payment(
            &state,
            &CostExpr::ExertSource,
            &ctx.with_eligibility(ExertEligibility::ReadyAndDry),
            &mut DeterministicChoices,
        );
        assert!(matches!(
            dry_check,
            Err(GameStateError::InvalidMove(
                "character is drying and cannot exert for this payment"
            ))
        ));
        assert!(
            plan_payment(&state, &CostExpr::ExertSource, &ctx, &mut DeterministicChoices).is_ok()
        );
        Ok(())
    }

    #[test]
    fn source_exert_and_card_selections_cannot_claim_the_same_object() {
        // One payment cannot satisfy two obligations (CR 4.3.2.4): the
        // exert selection claims the object's top card first, so the
        // source-exert obligation finds it reserved.
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (_card, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );
        let cost = CostExpr::All(vec![exert_cost(1), CostExpr::ExertSource]);

        assert!(matches!(
            plan_payment(&state, &cost, &ctx, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove(
                "source object is already reserved by another cost obligation"
            ))
        ));
    }

    #[test]
    fn source_banish_plans_a_banish_of_the_source_object() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let (card, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            Some(object),
            EventCause::Ability,
        );

        let record =
            pay_cost(&mut state, &CostExpr::BanishSource, &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.selected_cards, vec![card]);
        assert!(state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1))?.contains(&card));
        assert!(state.object_for_instance(card).is_none());

        // Without a source object the obligation cannot be planned.
        let sourceless = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        assert!(matches!(
            plan_payment(&state, &CostExpr::BanishSource, &sourceless, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove("source-banish cost has no source object"))
        ));
        assert!(matches!(
            plan_payment(&state, &CostExpr::ExertSource, &sourceless, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove("source-exert cost has no source object"))
        ));
        Ok(())
    }

    #[test]
    fn lore_costs_resolve_their_player_chooser() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        state.gain_lore(PlayerId::new(1), 4)?;
        state.gain_lore(PlayerId::new(2), 4)?;
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // The controller and an explicit You both pay from the controller.
        for chooser in [Chooser::Controller, Chooser::Specific(PlayerRef::You)] {
            let cost = CostExpr::LoseLore { player: chooser, amount: ValueExpr::Fixed(1) };
            let record = pay_cost(&mut state, &cost, &ctx, &mut DeterministicChoices)?;
            assert_eq!(record.lore_lost, vec![(PlayerId::new(1), 1)]);
        }
        assert_eq!(state.lore_of(PlayerId::new(1))?, 2);

        // A specific opponent names the first opponent in turn order.
        let opponent_cost = CostExpr::LoseLore {
            player: Chooser::Specific(PlayerRef::Opponent),
            amount: ValueExpr::Fixed(2),
        };
        let record = pay_cost(&mut state, &opponent_cost, &ctx, &mut DeterministicChoices)?;
        assert_eq!(record.lore_lost, vec![(PlayerId::new(2), 2)]);
        assert_eq!(state.lore_of(PlayerId::new(2))?, 2);

        // Choosers that need a selection request the cost cannot carry fail
        // loudly instead of guessing.
        for chooser in [
            Chooser::Specific(PlayerRef::Any),
            Chooser::Specific(PlayerRef::Iterated),
            Chooser::TriggeringPlayer,
            Chooser::Random,
        ] {
            let cost = CostExpr::LoseLore { player: chooser, amount: ValueExpr::Fixed(1) };
            assert!(matches!(
                plan_payment(&state, &cost, &ctx, &mut DeterministicChoices),
                Err(GameStateError::UnsupportedValue(_))
            ));
        }
        Ok(())
    }

    #[test]
    fn state_filters_narrow_play_candidates() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        // One exerted, damaged bear; one ready, undamaged hawk.
        let (bear, bear_object) = in_play(&mut state, "test-bear".parse().expect("id"));
        state.objects.get_mut(&bear_object).expect("object").ready = false;
        state.objects.get_mut(&bear_object).expect("object").damage = 2;
        let hawk_id = "test-hawk".parse::<CardDefinitionId>().expect("id");
        load(&mut state, character("test-hawk", 3));
        let (hawk, _) = in_play(&mut state, hawk_id);
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        let mut exert_ready = selection(Zone::Play, KindFilter::Character, Quantity::Exactly(1));
        exert_ready.query.state = Some(StateFilter::Ready);
        let plan = plan_payment(
            &state,
            &CostExpr::Exert(Box::new(exert_ready)),
            &ctx,
            &mut DeterministicChoices,
        )?;
        assert_eq!(
            plan.operations,
            vec![PaymentOperation::ExertObject {
                object: state.object_for_instance(hawk).expect("hawk object")
            }]
        );

        let mut banish_damaged = selection(Zone::Play, KindFilter::Character, Quantity::Exactly(1));
        banish_damaged.query.state = Some(StateFilter::Damaged);
        let plan = plan_payment(
            &state,
            &CostExpr::Banish(Box::new(banish_damaged)),
            &ctx,
            &mut DeterministicChoices,
        )?;
        assert_eq!(
            plan.operations,
            vec![PaymentOperation::BanishCard { instance: bear, from: Zone::Play }]
        );

        let mut undamaged = selection(Zone::Play, KindFilter::Character, Quantity::Exactly(1));
        undamaged.query.state = Some(StateFilter::Undamaged);
        let plan = plan_payment(
            &state,
            &CostExpr::Banish(Box::new(undamaged)),
            &ctx,
            &mut DeterministicChoices,
        )?;
        assert_eq!(
            plan.operations,
            vec![PaymentOperation::BanishCard { instance: hawk, from: Zone::Play }]
        );

        // No object is both exerted and exert-eligible: the filters
        // conflict and the payment cannot be planned.
        let mut exert_exerted = selection(Zone::Play, KindFilter::Character, Quantity::Exactly(1));
        exert_exerted.query.state = Some(StateFilter::Exerted);
        assert!(matches!(
            plan_payment(
                &state,
                &CostExpr::Exert(Box::new(exert_exerted)),
                &ctx,
                &mut DeterministicChoices
            ),
            Err(GameStateError::InvalidMove("selection does not satisfy its quantity"))
        ));
        Ok(())
    }

    #[test]
    fn inkwell_and_hand_state_filters_drive_their_own_arms() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // Inkwell candidates read the exerted-ink set instead of object state.
        // Cost shapes cannot draw from the inkwell (CR 4.3: discard draws
        // from hand, exert from play), but MoveCards may act on it.
        let exerted_ink = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        state.exert_ink(exerted_ink)?;
        let mut move_exerted_ink = selection(Zone::Inkwell, KindFilter::Any, Quantity::Exactly(1));
        move_exerted_ink.query.state = Some(StateFilter::Exerted);
        let plan = plan_payment(
            &state,
            &CostExpr::MoveCards {
                cards: Box::new(move_exerted_ink),
                destination: Zone::Deck,
                placement: Placement::Top,
            },
            &ctx,
            &mut DeterministicChoices,
        )?;
        assert_eq!(
            plan.operations,
            vec![PaymentOperation::MoveCard {
                instance: exerted_ink,
                from: Zone::Inkwell,
                destination: Zone::Deck,
                zone_owner: PlayerId::new(1),
                visibility: Visibility::FaceDown,
                controller: None,
            }]
        );

        // Object state does not exist outside play and the inkwell: a hand
        // candidate with a state filter fails loudly.
        let _hand_card = hand_card(&mut state, "test-bear".parse().expect("id"));
        let mut move_ready_hand = selection(Zone::Hand, KindFilter::Any, Quantity::Exactly(1));
        move_ready_hand.query.state = Some(StateFilter::Ready);
        assert!(matches!(
            plan_payment(
                &state,
                &CostExpr::MoveCards {
                    cards: Box::new(move_ready_hand),
                    destination: Zone::Deck,
                    placement: Placement::Top,
                },
                &ctx,
                &mut DeterministicChoices
            ),
            Err(GameStateError::UnsupportedValue(
                "card state filter not supported by the payment planner in this zone"
            ))
        ));
        Ok(())
    }

    #[test]
    fn validate_operation_rejects_stale_or_impossible_operations() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let ink_card = inkwell_card(&mut state, "test-bear".parse().expect("id"));
        let (card, object) = in_play(&mut state, "test-bear".parse().expect("id"));
        let hand = hand_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );
        let validate = |state: &GameState, operation: &PaymentOperation| {
            plan::validate_operation(state, operation, &ctx)
        };

        // Ink must still be ready in the inkwell when it is exerted.
        validate(&state, &PaymentOperation::ExertInk { instance: ink_card })?;
        state.exert_ink(ink_card)?;
        assert!(matches!(
            validate(&state, &PaymentOperation::ExertInk { instance: ink_card }),
            Err(GameStateError::InvalidMove("ink card is not ready in the inkwell"))
        ));
        assert!(matches!(
            validate(&state, &PaymentOperation::ExertInk { instance: hand }),
            Err(GameStateError::InvalidMove("ink card is not ready in the inkwell"))
        ));

        // Counters and lore are re-checked against the candidate state.
        assert!(matches!(
            validate(
                &state,
                &PaymentOperation::RemoveInkDropCounters { player: PlayerId::new(1), count: 1 }
            ),
            Err(GameStateError::InsufficientInkDropCounters { available: 0, requested: 1 })
        ));
        assert!(matches!(
            validate(&state, &PaymentOperation::LoseLore { player: PlayerId::new(9), amount: 1 }),
            Err(GameStateError::UnknownPlayer(_))
        ));

        // Objects must still be ready (and dry for ReadyAndDry contexts).
        validate(&state, &PaymentOperation::ExertObject { object })?;
        state.objects.get_mut(&object).expect("object").ready = false;
        assert!(matches!(
            validate(&state, &PaymentOperation::ExertObject { object }),
            Err(GameStateError::InvalidMove("object is not ready"))
        ));
        state.objects.get_mut(&object).expect("object").ready = true;
        state.objects.get_mut(&object).expect("object").drying = true;
        let dry_ctx = ctx.with_eligibility(ExertEligibility::ReadyAndDry);
        assert!(matches!(
            plan::validate_operation(&state, &PaymentOperation::ExertObject { object }, &dry_ctx),
            Err(GameStateError::InvalidMove(
                "character is drying and cannot exert for this payment"
            ))
        ));

        // A card that moved between planning and commit is not paid from its
        // new location (CR 1.7.6).
        state.move_card(hand, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)?;
        let moved_from_planned_zone =
            PaymentOperation::DiscardCard { instance: hand, from: Zone::Hand };
        assert!(matches!(
            plan::validate_operation(&state, &moved_from_planned_zone, &ctx),
            Err(GameStateError::InvalidMove("card is not in its planned zone"))
        ));
        let _ = card;
        Ok(())
    }

    #[test]
    fn quantity_edges_bound_what_a_payment_claims() -> TestResult {
        let mut state = two_players();
        load(&mut state, character("test-bear", 3));
        let _first = hand_card(&mut state, "test-bear".parse().expect("id"));
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            PlayerId::new(1),
            None,
            EventCause::Ability,
        );

        // Exactly(2) cannot be paid from one candidate.
        assert!(matches!(
            plan_payment(
                &state,
                &CostExpr::Discard(Box::new(selection(
                    Zone::Hand,
                    KindFilter::Any,
                    Quantity::Exactly(2)
                ))),
                &ctx,
                &mut DeterministicChoices
            ),
            Err(GameStateError::InvalidMove("selection does not satisfy its quantity"))
        ));

        // Between demands its minimum, which one candidate cannot satisfy.
        let between = CostExpr::Discard(Box::new(selection(
            Zone::Hand,
            KindFilter::Any,
            Quantity::Between { min: 2, max: 3 },
        )));
        assert!(matches!(
            plan_payment(&state, &between, &ctx, &mut DeterministicChoices),
            Err(GameStateError::InvalidMove("selection does not satisfy its quantity"))
        ));

        let _second = hand_card(&mut state, "test-bear".parse().expect("id"));
        let _third = hand_card(&mut state, "test-bear".parse().expect("id"));

        // UpTo allows paying nothing at all.
        let up_to_one =
            CostExpr::Discard(Box::new(selection(Zone::Hand, KindFilter::Any, Quantity::UpTo(1))));
        let plan = plan_payment(&state, &up_to_one, &ctx, &mut DeterministicChoices)?;
        assert_eq!(plan.operations, [] as [PaymentOperation; 0]);

        // AllMatching claims every candidate; AtLeast plans its minimum
        // from a larger candidate pool.
        let all_matching = CostExpr::Discard(Box::new(selection(
            Zone::Hand,
            KindFilter::Any,
            Quantity::AllMatching,
        )));
        let plan = plan_payment(&state, &all_matching, &ctx, &mut DeterministicChoices)?;
        assert_eq!(plan.operations.len(), 3);

        let at_least = CostExpr::Discard(Box::new(selection(
            Zone::Hand,
            KindFilter::Any,
            Quantity::AtLeast(2),
        )));
        let plan = plan_payment(&state, &at_least, &ctx, &mut DeterministicChoices)?;
        assert_eq!(plan.operations.len(), 2);
        Ok(())
    }
}
