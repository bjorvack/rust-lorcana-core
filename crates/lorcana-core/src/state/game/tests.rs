use crate::expression::ability::AbilityId;
use crate::expression::keyword::Keyword;
use crate::expression::values::{Characteristic, Duration, EventKind, Zone};
use crate::schema::{CardDefinition, CardDefinitionId};

use crate::state::events::{Command, EventCause, EventRecord};
use crate::state::id::{
    CardInstanceId, EffectInstanceId, EventId, ObjectInstanceId, PaymentModifierId, PlayerId,
};
use crate::state::keyword::KeywordGrant;
use crate::state::modifier::{AmountTiming, ApplicationMode, ModifierOperation};
use crate::state::payment::{PaymentModifier, PaymentModifierScope, PaymentProvenance};
use crate::state::player::Player;
use crate::state::zone::Visibility;

use super::{
    GameState, GameStateError, TurnPhase, ZoneLocation, ZoneTransition, ZoneTransitionBatch,
};

#[cfg(test)]
#[expect(
    clippy::module_inception,
    reason = "the test module moves verbatim from state/game.rs into the mandated tests.rs; renaming or re-splitting it would not be a pure move"
)]
mod tests {
    use super::*;
    use crate::expression::ability::{ConditionTiming, TriggeredAbility};
    use crate::expression::effects::EffectExpr;
    use crate::expression::values::{
        CardQuery, ConditionExpr, CountSource, EventQuery, KindFilter, PaymentKind, PaymentPurpose,
        PlayerRef, Predicate, ReferenceExpr, TriggerExpr, UsagePolicy, ValueExpr,
    };
    use crate::schema::CardKind;
    use crate::state::eval::EvalScope;

    #[test]
    fn until_start_of_next_turn_resolves_against_controller_not_active_player() {
        let p1 = Player::new(PlayerId::new(1));
        let p2 = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[p1, p2]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
        let object = state.object_for_instance(card).expect("object");

        // Scenario: It is currently P2's turn.
        // P2 triggers an effect that gives P1's character +1 Strength until the start of P2's next turn.
        state.turn.active_player = PlayerId::new(2);
        state.turn.number = 1;

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::UntilStartOfNextTurn(PlayerRef::You),
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(2), // Controller is P2
            )
            .expect("add");

        // Strength should be 4 (3 + 1)
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff"),
            4
        );

        // Advance to P1's turn (Turn 2).
        state.advance_turn().expect("advance");
        // It is now P1's turn. The effect should still be active because P2's next turn hasn't started.
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff p1 turn"),
            4
        );

        // Advance to P2's turn (Turn 3).
        state.advance_turn().expect("advance");
        // Now it is the start of P2's next turn. The effect should expire.
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff p2 turn"),
            3
        );
    }

    #[test]
    fn until_start_of_next_turn_opponent_ref_resolves_against_controller_opponent() {
        let p1 = Player::new(PlayerId::new(1));
        let p2 = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[p1, p2]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
        let object = state.object_for_instance(card).expect("object");

        // Turn 2 is P2's turn by turn order. The modifier's controller is
        // P2, so "until the start of the opponent's next turn" anchors to
        // P1's next turn (turn 3) — never to whoever is active when the
        // duration is evaluated.
        state.turn.active_player = PlayerId::new(2);
        state.turn.number = 2;

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::UntilStartOfNextTurn(PlayerRef::Opponent),
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(2), // Controller is P2
            )
            .expect("add");

        // Advance to P1's turn (turn 3). At the state layer's phase
        // granularity the effect stays active through the whole
        // Start-of-Turn Phase (CR 3.2.1.3; engine-model duration note).
        state.advance_turn().expect("advance");
        assert_eq!(
            state
                .effective_characteristic(object, Characteristic::Strength)
                .expect("eff p1 start-of-turn"),
            4
        );

        // Past that phase the effect has ended.
        state.turn.phase = TurnPhase::Main;
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff p1 main"),
            3
        );
    }

    #[test]
    fn returning_card_gets_fresh_object_lifetime() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let card = state.create_instance(def, PlayerId::new(1)).expect("create card");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal to hand");

        state
            .move_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let first_object = state.object_for_instance(card).expect("in play");

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");
        assert!(state.object_for_instance(card).is_none());

        state
            .move_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("return");
        let second_object = state.object_for_instance(card).expect("back in play");

        assert_ne!(first_object, second_object);
    }

    #[test]
    fn generated_effect_outlives_its_source() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let card = state.create_instance(def, PlayerId::new(1)).expect("create card");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal to hand");
        state
            .move_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let object = state.object_for_instance(card).expect("in play");

        let ability = state
            .create_ability_instance(
                object,
                AbilityId::new("sing").expect("valid ability id"),
                PlayerId::new(1),
            )
            .expect("ability");
        let effect = state
            .create_generated_effect(Some(object), PlayerId::new(1), Duration::ThisTurn, None, None)
            .expect("effect");

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        assert!(!state.ability_instances.contains_key(&ability));
        assert!(state.durations.generated.contains_key(&effect));
    }

    #[test]
    fn generated_effects_reject_durations_without_an_expiry_driver() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");

        for duration in
            [Duration::UntilConsumed, Duration::While(Box::new(ConditionExpr::All(Vec::new())))]
        {
            assert!(
                matches!(
                    state.create_generated_effect(None, PlayerId::new(1), duration, None, None),
                    Err(GameStateError::UnsupportedValue(_))
                ),
                "a generated effect without an expiry driver must fail loudly"
            );
        }
        assert!(state.durations.generated.is_empty());
    }

    #[test]
    fn expiring_a_generated_effect_sweeps_its_usage_receipt() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");

        let effect = state
            .create_generated_effect(None, PlayerId::new(1), Duration::ThisTurn, None, None)
            .expect("create effect");
        let key = crate::state::context::UsageKey::Effect(effect);
        state.mark_usage_used(key);
        assert_eq!(state.usage_turn(key), Some(1));

        state.advance_turn().expect("turn boundary sweeps the effect");
        assert!(state.durations.generated.is_empty(), "the effect expired");
        assert_eq!(
            state.usage_turn(key),
            None,
            "a dead effect's receipt can never matter again and is swept with it",
        );
    }

    #[test]
    fn floating_trigger_keeps_its_payload_after_source_leaves_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-source", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id, PlayerId::new(1)).expect("create card");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let object = state.object_for_instance(card).expect("in play");

        let trigger = TriggeredAbility {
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
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            usage_policy: UsagePolicy::OncePerTurn,
        };
        let effect = state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                Duration::ThisTurn,
                Some(trigger.clone()),
                None,
            )
            .expect("floating trigger");

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        // The payload travels with the generated effect; resolution must not
        // depend on the source card still being in play.
        let stored = state.durations.generated.get(&effect).expect("effect survives");
        assert_eq!(stored.trigger.as_ref().expect("payload"), &trigger);
    }

    #[test]
    fn inkwell_faces_stay_hidden() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let card = state.create_instance(def, PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .move_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::Revealed, None)
            .expect("ink");

        assert_eq!(
            state.instances.get(&card).expect("card exists").visibility,
            Visibility::FaceDown
        );
    }

    #[test]
    fn zone_transition_batch_applies_multiple_moves_atomically() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let c1 = state.create_instance(def.clone(), PlayerId::new(1)).expect("create c1");
        let c2 = state.create_instance(def, PlayerId::new(1)).expect("create c2");
        state
            .place_card(c1, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("hand c1");
        state
            .place_card(c2, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("hand c2");

        let mut batch = ZoneTransitionBatch::new();
        batch.push(ZoneTransition::MoveCard {
            instance_id: c1,
            destination: Zone::Deck,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });
        batch.push(ZoneTransition::MoveCard {
            instance_id: c2,
            destination: Zone::Deck,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });

        batch.apply(&mut state).expect("batch succeeds");
        let deck = state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("view deck");
        assert_eq!(deck, &[c1, c2]);
        assert_eq!(
            state.zones.cards_in_zone(Zone::Hand, PlayerId::new(1)).expect("view hand"),
            [] as [CardInstanceId; 0]
        );

        let before = state.clone();
        let mut bad = ZoneTransitionBatch::new();
        bad.push(ZoneTransition::MoveCard {
            instance_id: CardInstanceId::new(999),
            destination: Zone::Hand,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });
        bad.push(ZoneTransition::MoveCard {
            instance_id: c1,
            destination: Zone::Hand,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceDown,
            controller: None,
        });

        assert!(bad.apply(&mut state).is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn default_stack_move_is_atomic() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let bottom = state.create_instance(def.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def, PlayerId::new(1)).expect("create top");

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

        let object = state.object_for_instance(bottom).expect("bottom in play");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        assert_eq!(state.zones.play().len(), 1);

        // Moving the top card out of play moves the whole stack.
        state
            .move_card(top, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("discard top");

        let discard = state.zones.cards_in_zone(Zone::Discard, PlayerId::new(1)).expect("view");
        assert_eq!(discard.len(), 2);
        assert_eq!(state.zones.play(), [] as [ObjectInstanceId; 0]);
    }

    /// CR 7.2.3/7.2.3.1: a stack of faceup cards leaving play for a deck
    /// moves as one atomic batch. Every card goes together; the stack's
    /// internal bottom-to-top order is preserved, so the order in which the
    /// faceup cards were added to the deck is known to all players (CR
    /// 7.2.3), and the stack combines with the deck's existing cards as one
    /// contiguous unit (CR 7.2.3.1: no states are applied or removed until
    /// the cards are added to the deck).
    #[test]
    fn stack_to_deck_mixing_moves_atomically_with_faceup_order_known() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        // A card already in the deck before the stack arrives.
        let deck_card =
            state.create_instance(def.clone(), PlayerId::new(1)).expect("create deck card");
        state
            .place_card(deck_card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deck card");

        // A three-card faceup stack in play: bottom, middle, top. The two
        // upper cards start in hand, like any Shift arrival.
        let bottom = state.create_instance(def.clone(), PlayerId::new(1)).expect("create bottom");
        let middle = state.create_instance(def.clone(), PlayerId::new(1)).expect("create middle");
        let top = state.create_instance(def, PlayerId::new(1)).expect("create top");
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
            .place_card(middle, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal middle");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal top");
        let object = state.object_for_instance(bottom).expect("bottom in play");
        state
            .shift_card_onto_object(object, middle, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift middle");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift top");

        // The whole stack leaves play for the deck in one atomic move.
        state
            .move_object(object, Zone::Deck, PlayerId::new(1), Visibility::FaceDown)
            .expect("stack to deck");

        assert_eq!(state.zones.play(), [] as [ObjectInstanceId; 0]);
        assert!(state.object_for_instance(bottom).is_none());

        // CR 7.2.3: the faceup cards' added order is known — the stack lands
        // as one contiguous batch preserving its bottom-to-top internal
        // order on top of the deck's existing cards (the end of the deck
        // list is the top of the deck), so the stack's top card is the new
        // deck top.
        let deck = state.zones.cards_in_zone(Zone::Deck, PlayerId::new(1)).expect("view deck");
        assert_eq!(deck, &[deck_card, bottom, middle, top]);
        assert_eq!(state.deck_top(PlayerId::new(1)).expect("deck top"), Some(top));
    }

    #[test]
    fn extract_top_card_leaves_remaining_object_in_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let bottom = state.create_instance(def.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def.clone(), PlayerId::new(1)).expect("create top");
        let replacer = state.create_instance(def, PlayerId::new(1)).expect("create replacer");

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
        state
            .place_card(replacer, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal replacer");

        let object = state.object_for_instance(bottom).expect("bottom in play");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        let extracted = state
            .extract_top_card(object, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("extract");
        assert_eq!(extracted, top);

        let remaining = state.object_for_instance(bottom).expect("bottom still in play");
        assert_eq!(remaining, object);
        assert_eq!(state.objects.get(&remaining).expect("object").stack.depth(), 1);

        state
            .shift_card_onto_object(remaining, replacer, Visibility::FaceUp, PlayerId::new(1))
            .expect("replace");
        assert_eq!(
            state.objects.get(&remaining).expect("object").stack.top().expect("top").instance_id,
            replacer
        );
    }

    #[test]
    fn shift_onto_exerted_object_inherits_state() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");

        let bottom = state.create_instance(def.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def, PlayerId::new(1)).expect("create top");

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

        let object_id = state.object_for_instance(bottom).expect("object");
        state.objects.get_mut(&object_id).expect("object").ready = false;

        state
            .shift_card_onto_object(object_id, top, Visibility::FaceUp, PlayerId::new(2))
            .expect("shift");

        let object = state.objects.get(&object_id).expect("object");
        assert!(!object.ready);
        assert!(object.is_in_play());
        assert_eq!(object.controller, PlayerId::new(2));
        assert_eq!(object.stack.top().expect("top").instance_id, top);
        assert_eq!(state.instances.get(&top).expect("top instance").controller, PlayerId::new(2));
    }

    use crate::expression::keyword::KeywordKind;
    use crate::schema::{CardName, Ink, InkSet};

    fn character_definition(id: &str, strength: i32, willpower: i32, lore: i32) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 3,
            inkable: true,
            kind: CardKind::Character { version: "1".to_string(), strength, willpower, lore },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn action_definition(id: &str, song: bool) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 1,
            inkable: true,
            kind: CardKind::Action { song },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    #[test]
    fn printed_value_preserved_and_modifier_changes_effective() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
        let object = state.object_for_instance(card).expect("object");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff"),
            3
        );
        assert_eq!(state.raw_characteristic(object, Characteristic::Strength).expect("raw"), 3);

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff"),
            5
        );
        assert_eq!(state.raw_characteristic(object, Characteristic::Strength).expect("raw"), 5);

        if let CardKind::Character { strength, .. } = &state.definition(&def.id).expect("def").kind
        {
            assert_eq!(*strength, 3);
        } else {
            panic!("expected character");
        }
    }

    #[test]
    fn resolved_once_modifier_freezes_amount() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let source_def = character_definition("test-source", 3, 4, 1);
        let target_def = character_definition("test-target", 2, 4, 1);
        state.add_definition(source_def.clone());
        state.add_definition(target_def.clone());

        let source =
            state.create_instance(source_def.id.clone(), PlayerId::new(1)).expect("create source");
        let target =
            state.create_instance(target_def.id.clone(), PlayerId::new(1)).expect("create target");
        state
            .place_card(
                source,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play source");
        state
            .place_card(
                target,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play target");

        let source_object = state.object_for_instance(source).expect("source object");
        let target_object = state.object_for_instance(target).expect("target object");

        let effect = state
            .create_generated_effect(
                Some(source_object),
                PlayerId::new(1),
                Duration::ThisTurn,
                None,
                None,
            )
            .expect("effect");
        let amount = ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(ReferenceExpr::Source),
        };
        state
            .add_modifier(
                target_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                amount,
                AmountTiming::ResolvedOnce,
                Some(effect),
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add resolved");

        assert_eq!(
            state.effective_characteristic(target_object, Characteristic::Strength).expect("eff"),
            5
        );

        state
            .add_modifier(
                source_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(5),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("buff source");

        assert_eq!(
            state
                .effective_characteristic(source_object, Characteristic::Strength)
                .expect("source eff"),
            8
        );
        assert_eq!(
            state
                .effective_characteristic(target_object, Characteristic::Strength)
                .expect("target eff"),
            5
        );
    }

    #[test]
    fn historical_modifier_amount_reads_event_history() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let character_def = character_definition("test-bear", 3, 4, 1);
        let song_def = action_definition("test-song", true);
        state.add_definition(character_def.clone());
        state.add_definition(song_def.clone());

        let character = state
            .create_instance(character_def.id.clone(), PlayerId::new(1))
            .expect("create character");
        state
            .place_card(
                character,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play character");
        let object = state.object_for_instance(character).expect("object");

        let amount = ValueExpr::EventCount(EventQuery::DidControllerPlayKindThisTurn {
            kind: KindFilter::Song,
        });
        state
            .add_modifier(
                object,
                Characteristic::Lore,
                ModifierOperation::Add,
                amount,
                AmountTiming::Historical,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add historical modifier");

        assert_eq!(state.effective_characteristic(object, Characteristic::Lore).expect("lore"), 1);

        let song =
            state.create_instance(song_def.id.clone(), PlayerId::new(1)).expect("create song");
        state
            .place_card(song, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal song");
        state
            .apply_command(&Command::MoveCard {
                instance_id: song,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play song");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Lore).expect("lore after song"),
            2
        );
    }

    #[test]
    fn expired_modifier_stops_contributing() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
        let object = state.object_for_instance(card).expect("object");

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");

        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff before"),
            5
        );

        state.advance_turn().expect("advance");
        assert!(state.modifier_registry.characteristic.is_empty());
        assert_eq!(
            state.effective_characteristic(object, Characteristic::Strength).expect("eff after"),
            3
        );
    }

    #[test]
    fn continuous_modifier_rereads_source_strength() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let source_def = character_definition("test-source", 3, 4, 1);
        let target_def = character_definition("test-target", 2, 4, 1);
        state.add_definition(source_def.clone());
        state.add_definition(target_def.clone());

        let source =
            state.create_instance(source_def.id.clone(), PlayerId::new(1)).expect("create source");
        let target =
            state.create_instance(target_def.id.clone(), PlayerId::new(1)).expect("create target");
        state
            .place_card(
                source,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play source");
        state
            .place_card(
                target,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play target");

        let source_object = state.object_for_instance(source).expect("source object");
        let target_object = state.object_for_instance(target).expect("target object");

        let effect = state
            .create_generated_effect(
                Some(source_object),
                PlayerId::new(1),
                Duration::ThisTurn,
                None,
                None,
            )
            .expect("effect");
        let amount = ValueExpr::Stat {
            characteristic: Characteristic::Strength,
            of: Box::new(ReferenceExpr::Source),
        };
        state
            .add_modifier(
                target_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                amount,
                AmountTiming::Continuous,
                Some(effect),
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");

        assert_eq!(
            state
                .effective_characteristic(target_object, Characteristic::Strength)
                .expect("eff before"),
            5
        );

        state
            .add_modifier(
                source_object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(5),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("buff");

        assert_eq!(
            state
                .effective_characteristic(target_object, Characteristic::Strength)
                .expect("eff after"),
            10
        );
    }

    #[test]
    fn advance_turn_cycles_and_increments() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let c = Player::new(PlayerId::new(3));
        let mut state = GameState::new(0, &[a, b, c]).expect("valid state");

        assert_eq!(state.turn.active_player, PlayerId::new(1));
        assert_eq!(state.turn.number, 1);

        state.advance_turn().expect("advance");
        assert_eq!(state.turn.active_player, PlayerId::new(2));
        assert_eq!(state.turn.number, 2);
        assert_eq!(state.turn.phase, TurnPhase::StartOfTurn);

        state.advance_turn().expect("advance");
        assert_eq!(state.turn.active_player, PlayerId::new(3));
        assert_eq!(state.turn.number, 3);

        state.advance_turn().expect("advance");
        assert_eq!(state.turn.active_player, PlayerId::new(1));
        assert_eq!(state.turn.number, 4);
    }

    #[test]
    fn move_card_event_records_entire_stack() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom =
            state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create top");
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

        state
            .apply_command(&Command::MoveCard {
                instance_id: top,
                destination: Zone::Discard,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: None,
            })
            .expect("move");

        let event = state.events.log.last().expect("event");
        assert_eq!(event.kind, EventKind::CardLeftPlay);
        assert_eq!(event.affected_cards.len(), 2);
        assert!(event.affected_cards.contains(&bottom));
        assert!(event.affected_cards.contains(&top));
    }

    #[test]
    fn illegal_command_leaves_state_and_events_unchanged() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let before = state.clone();

        let result = state.apply_command(&Command::MoveCard {
            instance_id: CardInstanceId::new(999),
            destination: Zone::Discard,
            destination_owner: PlayerId::new(1),
            visibility: Visibility::FaceUp,
            controller: None,
        });

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn replay_reconstructs_state() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let commands = vec![
            Command::CreateInstance { definition_id: def.id.clone(), owner: PlayerId::new(1) },
            Command::PlaceCard {
                instance_id: CardInstanceId::new(1),
                zone: Zone::Hand,
                zone_owner: PlayerId::new(1),
                visibility: Visibility::FaceDown,
                controller: None,
            },
            Command::MoveCard {
                instance_id: CardInstanceId::new(1),
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            },
            Command::AdvanceTurn,
        ];

        for cmd in &commands {
            state.apply_command(cmd).expect("apply");
        }

        let replayed =
            GameState::replay(0, &[a, b], (*state.definitions).clone(), &commands).expect("replay");
        assert_eq!(replayed, state);
    }

    #[test]
    fn private_view_hides_opponent_hand() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let view_p1 = state.view_for(PlayerId::new(1)).expect("view");
        assert_eq!(view_p1.instances[&card].definition_id, Some(def.id.clone()));

        let view_p2 = state.view_for(PlayerId::new(2)).expect("view");
        assert!(view_p2.instances[&card].definition_id.is_none());
    }

    #[test]
    fn view_carries_public_lore_for_every_player() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        state.gain_lore(PlayerId::new(1), 3).expect("lore");
        state.gain_lore(PlayerId::new(2), 7).expect("lore");

        let view_p1 = state.view_for(PlayerId::new(1)).expect("view");
        assert_eq!(view_p1.lore.get(&PlayerId::new(1)), Some(&3));
        assert_eq!(view_p1.lore.get(&PlayerId::new(2)), Some(&7));

        let view_p2 = state.view_for(PlayerId::new(2)).expect("view");
        assert_eq!(view_p2.lore.get(&PlayerId::new(1)), Some(&3));
        assert_eq!(view_p2.lore.get(&PlayerId::new(2)), Some(&7));
    }

    #[test]
    fn public_zone_card_visible_to_both_players() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("discard");

        let view = state.view_for(PlayerId::new(2)).expect("view");
        assert_eq!(view.instances[&card].definition_id, Some(def.id.clone()));
    }

    #[test]
    fn facedown_in_play_is_hidden_from_opponent() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play");

        let view = state.view_for(PlayerId::new(2)).expect("view");
        assert!(view.instances[&card].definition_id.is_none());
    }

    #[test]
    fn card_cannot_occupy_two_zones() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        assert!(state
            .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .is_err());
    }

    #[test]
    fn player_order_resolves_opponents_for_three_players() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let c = Player::new(PlayerId::new(3));
        let state = GameState::new(0, &[a, b, c]).expect("valid state");

        let opponents = state.players.opponents_of(PlayerId::new(1)).expect("opponents");
        assert_eq!(opponents, vec![PlayerId::new(2), PlayerId::new(3)]);
    }

    #[test]
    fn move_event_records_origin_and_destination() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play");

        let event = state.events.log.last().expect("event");
        assert_eq!(event.kind, EventKind::PlayedCard);
        assert_eq!(event.origin, Some(ZoneLocation { zone: Zone::Hand, owner: PlayerId::new(1) }));
        assert_eq!(
            event.destination,
            Some(ZoneLocation { zone: Zone::Play, owner: PlayerId::new(1) })
        );
        assert_eq!(event.affected_cards, vec![card]);
    }

    #[test]
    fn banish_causes_are_distinguishable() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let challenge = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                challenge,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let challenge_object = state.object_for_instance(challenge).expect("object");
        state
            .record_event(
                EventKind::Banished,
                Some(challenge_object),
                EventCause::Command,
                PlayerId::new(1),
                vec![challenge],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Play, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Bag, owner: PlayerId::new(1) }),
                None,
                None,
                None,
            )
            .expect("command banish");

        let ability = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                ability,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let ability_object = state.object_for_instance(ability).expect("object");
        state
            .record_event(
                EventKind::Banished,
                Some(ability_object),
                EventCause::Ability,
                PlayerId::new(1),
                vec![ability],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Play, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Bag, owner: PlayerId::new(1) }),
                None,
                None,
                None,
            )
            .expect("ability banish");

        let by_command = state
            .events
            .log
            .iter()
            .find(|e| e.kind == EventKind::Banished && e.cause == EventCause::Command)
            .expect("command banish");
        let by_ability = state
            .events
            .log
            .iter()
            .find(|e| e.kind == EventKind::Banished && e.cause == EventCause::Ability)
            .expect("ability banish");
        assert_ne!(by_command.id, by_ability.id);
    }

    #[test]
    fn place_card_requires_controller_for_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        assert!(state
            .place_card(card, Zone::Play, PlayerId::new(1), Visibility::FaceUp, None)
            .is_err());
    }

    #[test]
    fn view_shows_resolved_modifier_amount() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
        let object = state.object_for_instance(card).expect("object");

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(3),
                AmountTiming::ResolvedOnce,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");

        let view = state.view_for(PlayerId::new(1)).expect("view");
        assert_eq!(view.modifiers.len(), 1);
        assert_eq!(view.modifiers[0].amount, Some(3));
    }

    fn card_query(zone: Zone, owner: PlayerRef, card_type: KindFilter) -> CardQuery {
        CardQuery {
            keyword: None,
            zone,
            owner,
            card_type,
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

    fn count_for(
        state: &GameState,
        query: CardQuery,
        controller: PlayerId,
        target: ObjectInstanceId,
    ) -> Result<i64, GameStateError> {
        state.evaluate_value(
            &ValueExpr::Count(Box::new(CountSource::Query(Box::new(query)))),
            None,
            Some(target),
            controller,
        )
    }

    /// Sets up a two-player game with one face-up character per player, each
    /// controlling their own object. Returns the state and both objects.
    fn two_player_play_state() -> (GameState, ObjectInstanceId, ObjectInstanceId) {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        for player in [PlayerId::new(1), PlayerId::new(2)] {
            let card = state.create_instance(def.id.clone(), player).expect("create");
            state
                .place_card(card, Zone::Play, player, Visibility::FaceUp, Some(player))
                .expect("play");
        }
        let first = state.objects.keys().next().copied().expect("one object");
        let second = state.objects.keys().nth(1).copied().expect("two objects");
        (state, first, second)
    }

    #[test]
    fn in_play_count_counts_stack_once_and_skips_facedown() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let facedown = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");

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
        state
            .place_card(
                facedown,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceDown,
                Some(PlayerId::new(1)),
            )
            .expect("play facedown");

        let object = state.object_for_instance(bottom).expect("object");
        state
            .shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(1))
            .expect("shift");

        // Two face-up cards in one stack count as a single in-play character;
        // the facedown object is not in play at all.
        let count = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::Any, KindFilter::Character),
            PlayerId::new(1),
            object,
        )
        .expect("count");
        assert_eq!(count, 1);
    }

    #[test]
    fn in_play_count_filters_by_controller() {
        let (state, first, _) = two_player_play_state();

        let yours = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::You, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count you");
        let opponents = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::Opponent, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count opponent");
        let any = count_for(
            &state,
            card_query(Zone::Play, PlayerRef::Any, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count any");

        assert_eq!(yours, 1);
        assert_eq!(opponents, 1);
        assert_eq!(any, 2);
    }

    #[test]
    fn discard_count_filters_by_zone_owner() {
        let (mut state, first, _) = two_player_play_state();
        let def = character_definition("test-extra", 1, 1, 1);
        state.add_definition(def.clone());

        for player in [PlayerId::new(1), PlayerId::new(2)] {
            let card = state.create_instance(def.id.clone(), player).expect("create");
            state
                .place_card(card, Zone::Discard, player, Visibility::FaceUp, None)
                .expect("discard");
        }

        let yours = count_for(
            &state,
            card_query(Zone::Discard, PlayerRef::You, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count you");
        let any = count_for(
            &state,
            card_query(Zone::Discard, PlayerRef::Any, KindFilter::Character),
            PlayerId::new(1),
            first,
        )
        .expect("count any");

        assert_eq!(yours, 1);
        assert_eq!(any, 2);
    }

    #[test]
    fn counting_cards_in_the_bag_is_rejected() {
        let (state, first, _) = two_player_play_state();
        let result = count_for(
            &state,
            card_query(Zone::Bag, PlayerRef::Any, KindFilter::Any),
            PlayerId::new(1),
            first,
        );
        assert!(matches!(result, Err(GameStateError::UnsupportedValue(_))));
    }

    #[test]
    fn until_consumed_modifiers_are_rejected_but_turn_durations_are_accepted() {
        let (mut state, first, _) = two_player_play_state();
        let result = state.add_modifier(
            first,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(1),
            AmountTiming::Continuous,
            None,
            Duration::UntilConsumed,
            ApplicationMode::AppliedAtResolution,
            None,
            PlayerId::new(1),
        );
        assert!(matches!(result, Err(GameStateError::UnsupportedValue(_))));
        assert!(state.modifier_registry.characteristic.is_empty());

        // Turn-sequenced and event-scoped durations are created and evaluated
        // by the state engine now; see the duration expiry tests.
        for duration in [
            Duration::UntilStartOfNextTurn(PlayerRef::You),
            Duration::DuringNextTurn(PlayerRef::You),
            Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                kind: KindFilter::Character,
            })),
        ] {
            state
                .add_modifier(
                    first,
                    Characteristic::Strength,
                    ModifierOperation::Add,
                    ValueExpr::Fixed(1),
                    AmountTiming::Continuous,
                    None,
                    duration,
                    ApplicationMode::AppliedAtResolution,
                    None,
                    PlayerId::new(1),
                )
                .expect("turn-sequenced duration is accepted");
        }
        assert_eq!(state.modifier_registry.characteristic.len(), 3);
    }

    #[test]
    fn unsupported_while_condition_fails_loudly() {
        let (mut state, first, _) = two_player_play_state();
        let condition = ConditionExpr::Predicate(Predicate::CardExists(Box::new(card_query(
            Zone::Bag,
            PlayerRef::Any,
            KindFilter::Any,
        ))));
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::While(Box::new(condition)),
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("while durations are creatable");

        assert!(state.effective_characteristic(first, Characteristic::Strength).is_err());
        assert!(state.expire_modifiers().is_err());
        // The failed expiry leaves the modifier set unchanged.
        assert_eq!(state.modifier_registry.characteristic.len(), 1);
    }

    #[test]
    fn this_turn_modifier_stays_active_through_end_of_turn() {
        let (mut state, first, _) = two_player_play_state();
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");

        state.turn.phase = TurnPhase::EndOfTurn;
        // End-of-turn triggers may still read the modified value per CR 3.4.
        assert_eq!(
            state.effective_characteristic(first, Characteristic::Strength).expect("eff"),
            5
        );

        state.advance_turn().expect("advance");
        assert!(state.modifier_registry.characteristic.is_empty());
        assert_eq!(
            state.effective_characteristic(first, Characteristic::Strength).expect("eff after"),
            3
        );
    }

    #[test]
    fn failed_move_object_leaves_state_unchanged() {
        let (mut state, first, _) = two_player_play_state();
        let before = state.clone();

        let result = state.move_object(first, Zone::Discard, PlayerId::new(99), Visibility::FaceUp);

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn failed_shift_leaves_state_unchanged() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let before = state.clone();

        let unknown_object = ObjectInstanceId::new(999);
        let result =
            state.shift_card_onto_object(unknown_object, top, Visibility::FaceUp, PlayerId::new(1));

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn shift_rejects_unknown_controller() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                bottom,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        state
            .place_card(top, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        let object = state.object_for_instance(bottom).expect("object");

        let result =
            state.shift_card_onto_object(object, top, Visibility::FaceUp, PlayerId::new(99));
        assert!(matches!(result, Err(GameStateError::UnknownPlayer(_))));
    }

    #[test]
    fn keyword_grants_reject_unknown_targets_and_consumption_durations() {
        let (mut state, first, _) = two_player_play_state();

        let unknown = state.grant_keyword(
            ObjectInstanceId::new(999),
            Keyword::Evasive,
            None,
            Duration::ThisTurn,
            PlayerId::new(1),
            None,
        );
        assert!(matches!(unknown, Err(GameStateError::UnknownObject(_))));

        let consumed = state.grant_keyword(
            first,
            Keyword::Evasive,
            None,
            Duration::UntilConsumed,
            PlayerId::new(1),
            None,
        );
        assert!(matches!(consumed, Err(GameStateError::UnsupportedValue(_))));
        assert!(state.modifier_registry.keyword_grants.is_empty());
    }

    #[test]
    fn keyword_grants_reject_non_character_targets() {
        let (mut state, _, _) = two_player_play_state();
        let item_def = CardDefinition {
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
        state.add_definition(item_def.clone());
        let item_card =
            state.create_instance(item_def.id.clone(), PlayerId::new(1)).expect("create item");
        state
            .place_card(
                item_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play item");
        let item_object = state.object_for_instance(item_card).expect("item object");

        let granted = state.grant_keyword(
            item_object,
            Keyword::Rush,
            None,
            Duration::ThisTurn,
            PlayerId::new(1),
            None,
        );
        assert!(
            matches!(granted, Err(GameStateError::InvalidMove(_))),
            "a keyword grant onto a non-character must fail loudly, not lie inert"
        );
        assert!(state.modifier_registry.keyword_grants.is_empty());
    }

    #[test]
    fn granted_keywords_expire_at_the_turn_boundary() {
        let (mut state, first, _) = two_player_play_state();
        state
            .grant_keyword(
                first,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("grant");

        assert!(state.has_keyword(first, KeywordKind::Evasive).expect("query"));
        state.expire_keyword_grants().expect("expire");
        assert!(
            state.has_keyword(first, KeywordKind::Evasive).expect("query"),
            "a ThisTurn grant stays active through its turn"
        );

        state.advance_turn().expect("advance");
        assert!(!state.has_keyword(first, KeywordKind::Evasive).expect("query"));
        assert_eq!(
            state.active_keyword_grants(first).expect("grants"),
            Vec::<&KeywordGrant>::new()
        );
    }

    #[test]
    fn duplicate_non_numeric_grants_do_not_stack_and_the_longer_duration_controls_expiry() {
        let (mut state, first, second) = two_player_play_state();
        // Two Evasive grants: the first ends this turn, the second lasts
        // while the other character (the granting effect's source) stays in
        // play. CR 8.1.2: the longer duration applies, the other ceases to
        // exist.
        let short = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("short grant");
        let long = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                Some(second),
                Duration::IndefiniteWhileSourceInPlay,
                PlayerId::new(1),
                None,
            )
            .expect("long grant");
        assert_ne!(short, long, "the longer grant replaced the shorter one");
        assert_eq!(state.active_keyword_grants(first).expect("grants").len(), 1);

        state.advance_turn().expect("advance");
        assert!(state.has_keyword(first, KeywordKind::Evasive).expect("query"));
        assert_eq!(state.active_keyword_grants(first).expect("grants").len(), 1);

        // When the longer grant's source leaves play, the keyword ends.
        state
            .move_object(second, Zone::Discard, PlayerId::new(2), Visibility::FaceUp)
            .expect("remove source");
        assert!(!state.objects.contains_key(&second));
        assert!(!state.has_keyword(first, KeywordKind::Evasive).expect("query"));
    }

    #[test]
    fn a_shorter_duplicate_grant_ceases_to_exist() {
        let (mut state, first, second) = two_player_play_state();
        let indefinite = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                Some(second),
                Duration::IndefiniteWhileSourceInPlay,
                PlayerId::new(1),
                None,
            )
            .expect("indefinite grant");
        let short = state
            .grant_keyword(
                first,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("short grant");

        assert_eq!(short, indefinite, "the shorter duplicate kept the incumbent");
        assert_eq!(state.active_keyword_grants(first).expect("grants").len(), 1);

        state.advance_turn().expect("advance");
        assert!(
            state.has_keyword(first, KeywordKind::Evasive).expect("query"),
            "the shorter grant did not shorten the keyword's lifetime"
        );
    }

    #[test]
    fn challenger_bonuses_stack_across_configured_and_granted_instances() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let mut def = character_definition("test-lion", 3, 4, 1);
        def.keywords = vec![Keyword::Challenger(2)];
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
        let object = state.object_for_instance(card).expect("object");

        state
            .grant_keyword(
                object,
                Keyword::Challenger(3),
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("grant three");
        state
            .grant_keyword(
                object,
                Keyword::Challenger(1),
                None,
                Duration::IndefiniteWhileSourceInPlay,
                PlayerId::new(1),
                None,
            )
            .expect("grant one");

        assert_eq!(state.challenger_bonus(object).expect("bonus"), 6);

        state.advance_turn().expect("advance");
        assert_eq!(
            state.challenger_bonus(object).expect("bonus"),
            3,
            "the configured +2 and the indefinite +1 remain"
        );
    }

    #[test]
    fn resist_totals_stack_across_configured_and_granted_instances() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let mut def = character_definition("test-bulwark", 3, 4, 1);
        def.keywords = vec![Keyword::Resist(2)];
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
        let object = state.object_for_instance(card).expect("object");

        state
            .grant_keyword(
                object,
                Keyword::Resist(1),
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("grant one");
        state
            .grant_keyword(
                object,
                Keyword::Resist(3),
                None,
                Duration::IndefiniteWhileSourceInPlay,
                PlayerId::new(1),
                None,
            )
            .expect("grant three");

        assert_eq!(state.resist_total(object).expect("resist"), 6);

        // The ThisTurn grant expires with its duration; the configured +2
        // and the indefinite +3 keep reducing (CR 8.1.2).
        state.advance_turn().expect("advance");
        assert_eq!(state.resist_total(object).expect("resist"), 5);
    }

    #[test]
    fn failed_extract_leaves_state_unchanged() {
        let (mut state, first, _) = two_player_play_state();
        let before = state.clone();

        let result = state.extract_top_card(
            first,
            Zone::Discard,
            PlayerId::new(99),
            Visibility::FaceUp,
            None,
        );

        assert!(result.is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn modifiers_do_not_outlive_their_target() {
        let (mut state, first, _) = two_player_play_state();
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::IndefiniteWhileSourceInPlay,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");
        assert_eq!(state.modifier_registry.characteristic.len(), 1);

        state
            .move_object(first, Zone::Discard, PlayerId::new(1), Visibility::FaceUp)
            .expect("move");

        assert!(state.modifier_registry.characteristic.is_empty());
    }

    #[test]
    fn generation_event_must_be_a_recorded_event() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play");
        let object = state.object_for_instance(card).expect("object");
        let recorded = state.events.log.last().expect("event").id;

        let bogus = state.add_modifier(
            object,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(1),
            AmountTiming::Continuous,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            Some(EventId::new(999)),
            PlayerId::new(1),
        );
        assert!(matches!(bogus, Err(GameStateError::UnknownEvent(_))));

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                Some(recorded),
                PlayerId::new(1),
            )
            .expect("recorded event is valid provenance");

        let modifier = state.modifier_registry.characteristic.values().next().expect("modifier");
        assert_eq!(modifier.generation_event, Some(recorded));
    }

    #[test]
    fn add_modifier_does_not_consume_event_ids() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play");
        let object = state.object_for_instance(card).expect("object");
        let first_event = state.events.log.last().expect("event").id;

        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");

        state.advance_turn().expect("advance");
        let second_event = state.events.log.last().expect("event").id;
        assert_eq!(second_event.get(), first_event.get() + 1);
    }

    #[test]
    fn event_sequence_restarts_each_turn() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("play");

        let first = state.events.log.last().expect("event");
        assert_eq!(first.turn_number, 1);
        assert_eq!(first.sequence, 1);

        state.advance_turn().expect("advance");
        let advanced = state.events.log.last().expect("event");
        assert_eq!(advanced.turn_number, 2);
        assert_eq!(advanced.sequence, 1);
    }

    #[test]
    fn failed_advance_turn_leaves_state_unchanged() {
        let (mut state, first, _) = two_player_play_state();
        let condition = ConditionExpr::Predicate(Predicate::CardExists(Box::new(card_query(
            Zone::Bag,
            PlayerRef::Any,
            KindFilter::Any,
        ))));
        state
            .add_modifier(
                first,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::While(Box::new(condition)),
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("add");
        let before = state.clone();

        assert!(state.advance_turn().is_err());
        assert_eq!(state, before);
    }

    #[test]
    fn move_event_controller_is_the_cards_controller() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        // Player 2 controls the object even though player 1 is active.
        let card = state.create_instance(def.id.clone(), PlayerId::new(2)).expect("create");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(2),
                Visibility::FaceUp,
                Some(PlayerId::new(2)),
            )
            .expect("play");
        assert_eq!(state.players.active(), PlayerId::new(1));

        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Discard,
                destination_owner: PlayerId::new(2),
                visibility: Visibility::FaceUp,
                controller: None,
            })
            .expect("move");

        let event = state.events.log.last().expect("event");
        assert_eq!(event.controller, PlayerId::new(2));
    }

    #[test]
    fn play_event_controller_is_the_new_controller() {
        let a = Player::new(PlayerId::new(1));
        let b = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[a, b]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        // Player 1 owns the card but it enters play under player 2's control.
        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Play,
                destination_owner: PlayerId::new(2),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(2)),
            })
            .expect("play");

        let event = state.events.log.last().expect("event");
        assert_eq!(event.controller, PlayerId::new(2));
    }

    fn inked_state() -> (GameState, CardInstanceId, CardInstanceId) {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let first = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        let second = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        for card in [first, second] {
            state
                .place_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink card");
        }
        (state, first, second)
    }

    #[test]
    fn ink_enters_ready_and_exerted_ink_stays_in_the_inkwell() {
        let (mut state, first, _second) = inked_state();

        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 2);
        state.exert_ink(first).expect("exert ink");
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 1);
        assert_eq!(state.ready_ink_cards(PlayerId::new(1)).expect("ready").count(), 1);
        // The exerted card is still physically in the inkwell (CR 4.3.2.4).
        assert_eq!(
            state.zones.cards_in_zone(Zone::Inkwell, PlayerId::new(1)).expect("inkwell").len(),
            2
        );

        state.ready_ink(first).expect("ready ink");
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 2);
        assert!(state.resources.exerted_ink.is_empty());
    }

    #[test]
    fn ink_leaving_the_inkwell_enters_ready_again_when_returned() {
        let (mut state, first, _) = inked_state();
        state.exert_ink(first).expect("exert ink");

        state
            .move_card(first, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("leave inkwell");
        state
            .move_card(first, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("return to inkwell");

        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 2);
        assert!(state.resources.exerted_ink.is_empty());
    }

    #[test]
    fn ink_readiness_requires_a_card_in_the_inkwell() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        assert!(matches!(
            state.exert_ink(card),
            Err(GameStateError::InvalidMove("ink readiness applies only to cards in an inkwell"))
        ));
    }

    #[test]
    fn object_exertion_round_trips() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
        let object = state.object_for_instance(card).expect("object");

        state.exert_object(object).expect("exert");
        assert!(!state.objects.get(&object).expect("object").ready);
        state.ready_object(object).expect("ready");
        assert!(state.objects.get(&object).expect("object").ready);
        assert!(matches!(
            state.exert_object(ObjectInstanceId::new(999)),
            Err(GameStateError::UnknownObject(_))
        ));
    }

    #[test]
    fn ink_drop_counters_reject_overdraw_without_losing_counters() {
        let (mut state, _, _) = inked_state();
        state.add_ink_drop_counters(PlayerId::new(1), 3).expect("add counters");

        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1)).expect("count"), 3);
        state.remove_ink_drop_counters(PlayerId::new(1), 2).expect("remove");
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1)).expect("count"), 1);

        let error = state
            .remove_ink_drop_counters(PlayerId::new(1), 2)
            .expect_err("cannot overdraw counters");
        assert_eq!(
            error,
            GameStateError::InsufficientInkDropCounters { available: 1, requested: 2 }
        );
        // A failed removal leaves the state unchanged.
        assert_eq!(state.ink_drop_counter_count(PlayerId::new(1)).expect("count"), 1);
        assert!(matches!(
            state.ink_drop_counter_count(PlayerId::new(2)),
            Err(GameStateError::UnknownPlayer(_))
        ));
    }

    #[test]
    fn available_ink_combines_ready_ink_cards_and_counters() {
        let (mut state, first, _) = inked_state();
        state.add_ink_drop_counters(PlayerId::new(1), 2).expect("add counters");
        state.exert_ink(first).expect("exert one ink card");

        // One ready ink card plus two ink drop counters.
        assert_eq!(state.available_ink(PlayerId::new(1)).expect("available"), 3);
    }

    #[test]
    fn payment_modifier_reduces_quote_without_rewriting_declared_cost() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: Some(KindFilter::Character) },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
                None,
                None,
            )
            .expect("add modifier");

        assert_eq!(definition.cost, 3);
        let quoted = state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote");
        assert_eq!(quoted, 2);
        // The declared cost and the stored modifier are untouched by quoting.
        assert_eq!(state.definition(&definition.id).expect("definition").cost, 3);
        assert_eq!(state.payments.modifiers.len(), 1);
    }

    #[test]
    fn quoted_cost_floors_at_zero() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -5,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
                None,
                None,
            )
            .expect("add modifier");

        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 0);
    }

    #[test]
    fn this_turn_payment_modifier_expires_at_the_turn_boundary() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
                None,
                None,
            )
            .expect("add modifier");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 2);

        state.advance_turn().expect("advance");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 3);
        assert!(state.payments.modifiers.is_empty());
    }

    #[test]
    fn a_condition_failing_payment_modifier_applies_no_discount_and_expires_per_its_duration() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        // The condition's subject: a character in play.
        let subject =
            state.create_instance(definition.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                subject,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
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
            at_location: None,
            dynamic_cost: None,
        })));
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
                Some(condition),
                None,
            )
            .expect("add modifier");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 2);

        // The character leaves play: the condition stops holding, the
        // reduction applies no discount, and the modifier stays pending.
        state
            .move_card(subject, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 3);
        assert_eq!(state.payments.modifiers.len(), 1);

        // The turn boundary expires the modifier per its duration: with the
        // condition no longer holding, it expires without effect.
        state.advance_turn().expect("advance");
        assert!(state.payments.modifiers.is_empty());
    }

    #[test]
    fn until_consumed_payment_modifier_survives_the_turn_boundary() {
        let (mut state, card, _) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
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

        state.advance_turn().expect("advance");
        assert_eq!(state.quoted_cost(PlayerId::new(1), card, &definition).expect("quote"), 2);
        assert_eq!(state.payments.modifiers.len(), 1);
    }

    #[test]
    fn payment_modifier_scope_filters_controller_and_card() {
        let (mut state, card, other) = inked_state();
        let definition = state
            .definition(&state.instances.get(&card).expect("card").definition_id)
            .expect("definition")
            .clone();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::SpecificCard { instance: card },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
                None,
                None,
            )
            .expect("add modifier");

        // Specific-card scope matches only that instance.
        let modifiers =
            state.applicable_payment_modifiers(PlayerId::new(1), card, &definition).expect("match");
        assert_eq!(modifiers.len(), 1);
        let modifiers = state
            .applicable_payment_modifiers(PlayerId::new(1), other, &definition)
            .expect("no match");
        assert_eq!(modifiers, Vec::<&PaymentModifier>::new());
        // Controller filtering: the modifier belongs to player 1 only.
        let modifiers = state
            .applicable_payment_modifiers(PlayerId::new(2), card, &definition)
            .expect("other controller");
        assert_eq!(modifiers, Vec::<&PaymentModifier>::new());
    }

    #[test]
    fn payment_modifier_rejects_unsupported_durations_and_unknown_cards() {
        let (mut state, _, _) = inked_state();
        assert!(matches!(
            state.add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::While(Box::new(ConditionExpr::All(Vec::new()))),
                None,
                None,
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.add_payment_modifier(
                -1,
                PaymentModifierScope::SpecificCard { instance: CardInstanceId::new(999) },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
                None,
                None,
            ),
            Err(GameStateError::UnknownCard(_))
        ));
    }

    #[test]
    fn payment_queries_distinguish_paid_ink_from_other_removal() {
        let (mut state, _, _) = inked_state();
        let payment_id = state.next_payment_id().expect("payment id");
        let first_event_id = state.next_event_id().expect("event id");
        let second_event_id = state.next_event_id().expect("event id");

        // Ink paid for playing an action.
        state.events.log.push(EventRecord {
            id: first_event_id,
            kind: EventKind::PlayedCard,
            source: None,
            cause: EventCause::Command,
            controller: PlayerId::new(1),
            affected_cards: Vec::new(),
            affected_players: Vec::new(),
            origin: None,
            destination: None,
            ability: None,
            effect: None,
            payment: Some(PaymentProvenance {
                id: payment_id,
                purpose: PaymentPurpose::PlayAction,
                used_ink_cards: true,
                used_ink_drop_counters: false,
            }),
            play_option: None,
            challenge: None,
            subject_keywords: Vec::new(),
            subject_at_location: None,
            location: None,
            amount: None,
            turn_number: 1,
            sequence: 1,
        });
        // Ink drop counters removed as part of an alternate cost.
        state.events.log.push(EventRecord {
            id: second_event_id,
            kind: EventKind::CardLeftPlay,
            source: None,
            cause: EventCause::Ability,
            controller: PlayerId::new(1),
            affected_cards: Vec::new(),
            affected_players: Vec::new(),
            origin: None,
            destination: None,
            ability: None,
            effect: None,
            payment: Some(PaymentProvenance {
                id: payment_id,
                purpose: PaymentPurpose::AlternateCost,
                used_ink_cards: false,
                used_ink_drop_counters: true,
            }),
            play_option: None,
            challenge: None,
            subject_keywords: Vec::new(),
            subject_at_location: None,
            location: None,
            amount: None,
            turn_number: 1,
            sequence: 2,
        });

        let ink_paid = ValueExpr::EventExists(EventQuery::WasPaymentUsed {
            payment: PaymentKind::Ink,
            purpose: PaymentPurpose::PlayAction,
        });
        let counters_for_play = ValueExpr::EventExists(EventQuery::WasPaymentUsed {
            payment: PaymentKind::InkDrop,
            purpose: PaymentPurpose::PlayAction,
        });
        let counters_for_shift = ValueExpr::EventExists(EventQuery::WasPaymentUsed {
            payment: PaymentKind::InkDrop,
            purpose: PaymentPurpose::AlternateCost,
        });

        assert_ne!(
            state
                .evaluate_value_with(
                    &ink_paid,
                    &EvalScope::state_only(None, Some(ObjectInstanceId::new(1)), PlayerId::new(1))
                )
                .expect("evaluate"),
            0
        );
        assert_eq!(
            state
                .evaluate_value_with(
                    &counters_for_play,
                    &EvalScope::state_only(None, Some(ObjectInstanceId::new(1)), PlayerId::new(1))
                )
                .expect("evaluate"),
            0
        );
        assert_ne!(
            state
                .evaluate_value_with(
                    &counters_for_shift,
                    &EvalScope::state_only(None, Some(ObjectInstanceId::new(1)), PlayerId::new(1))
                )
                .expect("evaluate"),
            0
        );
    }

    #[test]
    fn generated_effect_with_a_source_expires_when_the_source_leaves_play() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");
        let card = state.create_instance(def, PlayerId::new(1)).expect("create card");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let object = state.object_for_instance(card).expect("in play");

        let effect = state
            .create_generated_effect(
                Some(object),
                PlayerId::new(1),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                None,
            )
            .expect("effect");
        let stored = state.durations.generated.get(&effect).cloned().expect("stored");
        assert!(!state.is_generated_effect_expired(&stored).expect("evaluated"));

        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");
        assert!(
            state.is_generated_effect_expired(&stored).expect("evaluated"),
            "a dead source ends an indefinite generated effect"
        );
        state.expire_generated_effects().expect("sweep");
        assert!(!state.durations.generated.contains_key(&effect));

        // A generated effect with no source object outlives every object.
        let floating = state
            .create_generated_effect(
                None,
                PlayerId::new(1),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                None,
            )
            .expect("effect");
        state.expire_generated_effects().expect("sweep");
        assert!(state.durations.generated.contains_key(&floating));
    }

    #[test]
    fn generated_effects_expire_on_their_generation_turn_boundaries() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");

        let this_turn = state
            .create_generated_effect(None, PlayerId::new(1), Duration::ThisTurn, None, None)
            .expect("effect");
        let until_start = state
            .create_generated_effect(
                None,
                PlayerId::new(1),
                Duration::UntilStartOfNextTurn(PlayerRef::You),
                None,
                None,
            )
            .expect("effect");
        let during_next = state
            .create_generated_effect(
                None,
                PlayerId::new(1),
                Duration::DuringNextTurn(PlayerRef::You),
                None,
                None,
            )
            .expect("effect");
        let until_start_stored =
            state.durations.generated.get(&until_start).cloned().expect("stored");
        let during_next_stored =
            state.durations.generated.get(&during_next).cloned().expect("stored");

        // A ThisTurn effect ends at the first boundary (CR 3.4).
        state.advance_turn().expect("turn 2");
        assert!(!state.durations.generated.contains_key(&this_turn));

        // The player's next turn after turn 1 is turn 3: both windows span it.
        assert!(!state.is_generated_effect_expired(&until_start_stored).expect("evaluated"));
        assert!(!state.is_generated_effect_expired(&during_next_stored).expect("evaluated"));

        state.advance_turn().expect("turn 3");
        assert!(
            !state.is_generated_effect_expired(&until_start_stored).expect("evaluated"),
            "active through the referenced turn's Start-of-Turn Phase"
        );
        assert!(!state.is_generated_effect_expired(&during_next_stored).expect("evaluated"));

        state.begin_main_phase().expect("turn 3 main");
        assert!(state.is_generated_effect_expired(&until_start_stored).expect("evaluated"));
        assert!(!state.is_generated_effect_expired(&during_next_stored).expect("evaluated"));
        state.expire_generated_effects().expect("sweep");
        assert!(!state.durations.generated.contains_key(&until_start));
        assert!(state.durations.generated.contains_key(&during_next));

        state.advance_turn().expect("turn 4");
        assert!(!state.durations.generated.contains_key(&during_next));
    }

    #[test]
    fn replacement_with_a_dead_source_does_not_survive_the_expiry_sweep() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");
        let card = state.create_instance(def, PlayerId::new(1)).expect("create card");
        state
            .place_card(
                card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let object = state.object_for_instance(card).expect("in play");
        state
            .move_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");

        let dangling = state
            .create_replacement(
                Some(object),
                PlayerId::new(1),
                ConditionExpr::All(Vec::new()),
                EffectExpr::Sequence(Vec::new()),
                Duration::IndefiniteWhileSourceInPlay,
            )
            .expect("replacement");
        let sourceless = state
            .create_replacement(
                None,
                PlayerId::new(1),
                ConditionExpr::All(Vec::new()),
                EffectExpr::Sequence(Vec::new()),
                Duration::IndefiniteWhileSourceInPlay,
            )
            .expect("replacement");

        state.expire_replacements().expect("sweep");
        assert!(
            !state.durations.replacements.contains_key(&dangling),
            "a replacement whose source object is gone cannot apply again"
        );
        assert!(state.durations.replacements.contains_key(&sourceless));
    }

    #[test]
    fn replacements_expire_on_their_generation_turn_boundaries() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let applies_to = ConditionExpr::All(Vec::new());
        let payload = EffectExpr::Sequence(Vec::new());

        let this_turn = state
            .create_replacement(
                None,
                PlayerId::new(1),
                applies_to.clone(),
                payload.clone(),
                Duration::ThisTurn,
            )
            .expect("replacement");
        let until_start = state
            .create_replacement(
                None,
                PlayerId::new(1),
                applies_to.clone(),
                payload.clone(),
                Duration::UntilStartOfNextTurn(PlayerRef::You),
            )
            .expect("replacement");
        let during_next = state
            .create_replacement(
                None,
                PlayerId::new(1),
                applies_to,
                payload,
                Duration::DuringNextTurn(PlayerRef::You),
            )
            .expect("replacement");

        state.advance_turn().expect("turn 2");
        assert!(!state.durations.replacements.contains_key(&this_turn));
        assert!(state.durations.replacements.contains_key(&until_start));
        assert!(state.durations.replacements.contains_key(&during_next));

        state.advance_turn().expect("turn 3");
        assert!(state.durations.replacements.contains_key(&until_start));
        assert!(state.durations.replacements.contains_key(&during_next));

        state.begin_main_phase().expect("turn 3 main");
        state.expire_replacements().expect("sweep");
        assert!(!state.durations.replacements.contains_key(&until_start));
        assert!(state.durations.replacements.contains_key(&during_next));

        state.advance_turn().expect("turn 4");
        assert!(!state.durations.replacements.contains_key(&during_next));
    }

    #[test]
    fn generation_events_must_exist_and_target_controller_durations_are_rejected() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
            .expect("enter play");
        let object = state.object_for_instance(card).expect("object");

        // Every creation seam validates the generation event against the log.
        assert!(matches!(
            state.create_generated_effect(
                Some(object),
                PlayerId::new(1),
                Duration::ThisTurn,
                None,
                Some(EventId::new(999))
            ),
            Err(GameStateError::UnknownEvent(_))
        ));
        assert!(matches!(
            state.add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(1),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                Some(EventId::new(999)),
                PlayerId::new(1),
            ),
            Err(GameStateError::UnknownEvent(_))
        ));
        assert!(matches!(
            state.add_rule_modifier(
                object,
                crate::expression::ability::Permission::Quest,
                None,
                Duration::ThisTurn,
                Some(EventId::new(999)),
                PlayerId::new(1),
                None,
            ),
            Err(GameStateError::UnknownEvent(_))
        ));
        assert!(matches!(
            state.grant_keyword(
                object,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                Some(EventId::new(999)),
            ),
            Err(GameStateError::UnknownEvent(_))
        ));

        // Target-controller durations need an affected object; the
        // objectless creation seams reject them loudly.
        assert!(matches!(
            state.create_generated_effect(
                None,
                PlayerId::new(1),
                Duration::DuringNextTurnOfTargetController,
                None,
                None
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.create_replacement(
                None,
                PlayerId::new(1),
                ConditionExpr::All(Vec::new()),
                EffectExpr::Sequence(Vec::new()),
                Duration::DuringNextTurnOfTargetController,
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn event_queries_scope_by_kind_owner_and_turn() {
        use crate::expression::values::{EventQuery, PlayerRef};
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");

        // One command-cause lore event for player 1 on turn 1.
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
            .expect("record");

        let counts = |query: EventQuery| {
            state
                .evaluate_value(&ValueExpr::EventCount(query), None, None, PlayerId::new(1))
                .expect("evaluate")
        };
        let kind = EventKind::LoreGained;
        assert_eq!(
            counts(EventQuery::CountEvents {
                kind,
                owner: PlayerRef::You,
                this_turn: false,
                except: None
            }),
            1,
            "your events count from your perspective"
        );
        assert_eq!(
            counts(EventQuery::CountEvents {
                kind,
                owner: PlayerRef::Opponent,
                this_turn: false,
                except: None
            }),
            0,
            "the opponent's events do not count"
        );
        assert_eq!(
            counts(EventQuery::CountEvents {
                kind,
                owner: PlayerRef::Any,
                this_turn: true,
                except: None
            }),
            1,
            "this-turn scoping keeps a current-turn event"
        );

        // A different kind never matches.
        assert_eq!(
            counts(EventQuery::CountEvents {
                kind: EventKind::DamageDealt,
                owner: PlayerRef::Any,
                this_turn: false,
                except: None
            }),
            0
        );

        // Iterated scopes are invalid outside per-player iteration.
        assert!(matches!(
            state.evaluate_value(
                &ValueExpr::EventCount(EventQuery::CountEvents {
                    kind: EventKind::LoreGained,
                    owner: PlayerRef::Iterated,
                    this_turn: false,
                    except: None
                }),
                None,
                None,
                PlayerId::new(1),
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn payment_provenance_queries_read_the_recorded_flags() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let payment_id = state.next_payment_id().expect("payment id");
        state
            .record_event(
                EventKind::PaymentApplied,
                None,
                EventCause::Command,
                PlayerId::new(1),
                Vec::new(),
                Vec::new(),
                None,
                None,
                None,
                None,
                Some(PaymentProvenance {
                    id: payment_id,
                    purpose: PaymentPurpose::PlayAction,
                    used_ink_cards: true,
                    used_ink_drop_counters: false,
                }),
            )
            .expect("record payment");
        let ink_paid = state
            .evaluate_value(
                &ValueExpr::EventExists(EventQuery::WasPaymentUsed {
                    payment: PaymentKind::Ink,
                    purpose: PaymentPurpose::PlayAction,
                }),
                None,
                None,
                PlayerId::new(1),
            )
            .expect("evaluate");
        assert_eq!(ink_paid, 1);
        let counters_used = state
            .evaluate_value(
                &ValueExpr::EventExists(EventQuery::WasPaymentUsed {
                    payment: PaymentKind::InkDrop,
                    purpose: PaymentPurpose::PlayAction,
                }),
                None,
                None,
                PlayerId::new(1),
            )
            .expect("evaluate");
        assert_eq!(counters_used, 0);
    }

    #[test]
    fn payment_modifier_windows_track_the_referenced_players_next_turn() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");

        let until_start = state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::UntilStartOfNextTurn(PlayerRef::Opponent),
                None,
                None,
            )
            .expect("add modifier");
        let during_next = state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::DuringNextTurn(PlayerRef::Opponent),
                None,
                None,
            )
            .expect("add modifier");
        let until_start = state.payments.modifiers.get(&until_start).cloned().expect("stored");
        let during_next = state.payments.modifiers.get(&during_next).cloned().expect("stored");

        // The controller's opponent takes the next turn (turn 2).
        assert!(state.is_payment_modifier_active(&until_start).expect("evaluated"));
        assert!(!state.is_payment_modifier_active(&during_next).expect("evaluated"));
        assert!(
            !state.is_payment_modifier_expired(&during_next).expect("evaluated"),
            "a BeforeItsWindow payment modifier has not ended"
        );

        state.advance_turn().expect("turn 2");
        assert!(
            state.is_payment_modifier_active(&until_start).expect("evaluated"),
            "active through the referenced turn's Start-of-Turn Phase"
        );
        assert!(state.is_payment_modifier_active(&during_next).expect("evaluated"));

        state.begin_main_phase().expect("turn 2 main");
        assert!(!state.is_payment_modifier_active(&until_start).expect("evaluated"));
        assert!(state.is_payment_modifier_expired(&until_start).expect("evaluated"));
        assert!(
            state.is_payment_modifier_active(&during_next).expect("evaluated"),
            "the window spans the whole referenced turn"
        );

        state.advance_turn().expect("turn 3");
        assert!(state.is_payment_modifier_expired(&during_next).expect("evaluated"));
        state.expire_payment_modifiers().expect("sweep");
        assert!(state.payments.modifiers.is_empty(), "both windows have ended");
    }

    /// A payment modifier fixture for direct lifetime evaluation: a -1
    /// adjustment for player 1, created this turn.
    fn modifier_fixture(
        id: u64,
        source: Option<EffectInstanceId>,
        duration: Duration,
        scope: PaymentModifierScope,
    ) -> PaymentModifier {
        PaymentModifier {
            id: PaymentModifierId::new(id),
            adjustment: -1,
            scope,
            controller: PlayerId::new(1),
            source,
            duration,
            created_turn: 1,
            created_sequence: 0,
            condition: None,
            source_object: None,
        }
    }

    #[test]
    fn payment_modifier_with_a_source_dies_when_the_source_leaves_play() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());
        let source_card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                source_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        let source = state.object_for_instance(source_card).expect("in play");

        let effect = state
            .create_generated_effect(
                Some(source),
                PlayerId::new(1),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                None,
            )
            .expect("effect");
        let id = state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                Some(effect),
                Duration::IndefiniteWhileSourceInPlay,
                None,
                None,
            )
            .expect("add modifier");
        let modifier = state.payments.modifiers.get(&id).cloned().expect("stored");
        assert!(state.is_payment_modifier_active(&modifier).expect("evaluated"));

        state
            .move_card(source_card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");
        assert!(!state.is_payment_modifier_active(&modifier).expect("evaluated"));
        assert!(state.is_payment_modifier_expired(&modifier).expect("evaluated"));

        // A dangling generated-effect reference never applies, while a
        // sourceless modifier outlives every object.
        let scope = PaymentModifierScope::NextCardPlayed { filter: None };
        let dangling = modifier_fixture(
            9001,
            Some(EffectInstanceId::new(999)),
            Duration::IndefiniteWhileSourceInPlay,
            scope.clone(),
        );
        assert!(!state.is_payment_modifier_active(&dangling).expect("evaluated"));
        let sourceless =
            modifier_fixture(9002, None, Duration::IndefiniteWhileSourceInPlay, scope.clone());
        assert!(state.is_payment_modifier_active(&sourceless).expect("evaluated"));

        // Durations whose drivers the payment layer does not model fail loudly.
        let target_controller =
            modifier_fixture(9003, None, Duration::DuringNextTurnOfTargetController, scope.clone());
        assert!(matches!(
            state.is_payment_modifier_active(&target_controller),
            Err(GameStateError::UnsupportedValue(_))
        ));
        assert!(matches!(
            state.is_payment_modifier_expired(&target_controller),
            Err(GameStateError::UnsupportedValue(_))
        ));
        let conditioned = modifier_fixture(
            9004,
            None,
            Duration::While(Box::new(ConditionExpr::All(Vec::new()))),
            scope,
        );
        assert!(matches!(
            state.is_payment_modifier_active(&conditioned),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    #[test]
    fn inking_through_a_command_records_an_inked_event() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());
        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let events = state
            .apply_command(&Command::MoveCard {
                instance_id: card,
                destination: Zone::Inkwell,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: None,
            })
            .expect("ink");
        assert_eq!(events.len(), 1);

        let event = state.events.log.last().expect("event");
        assert_eq!(event.kind, EventKind::InkedCard);
        assert_eq!(event.cause, EventCause::Command);
        assert_eq!(event.controller, PlayerId::new(1), "the pre-move controller is recorded");
        assert_eq!(event.affected_cards, vec![card]);
        assert_eq!(event.source, None, "ink placement creates no in-play object");
        assert_eq!(event.origin, Some(ZoneLocation { zone: Zone::Hand, owner: PlayerId::new(1) }));
        assert_eq!(
            event.destination,
            Some(ZoneLocation { zone: Zone::Inkwell, owner: PlayerId::new(1) })
        );
        assert_eq!(event.turn_number, state.turn.number);
    }

    #[test]
    fn object_move_commands_record_the_departure_of_the_whole_stack() {
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let bottom =
            state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create top");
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

        let events = state
            .apply_command(&Command::MoveObject {
                object_id: object,
                destination: Zone::Discard,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
            })
            .expect("move object");
        assert_eq!(events.len(), 1);

        let event = state.events.log.last().expect("event");
        assert_eq!(event.kind, EventKind::CardLeftPlay);
        assert_eq!(event.cause, EventCause::Command);
        assert_eq!(event.source, Some(object));
        assert_eq!(event.controller, PlayerId::new(1), "the object's controller is recorded");
        assert_eq!(event.affected_cards, vec![bottom, top]);
        assert_eq!(event.origin, Some(ZoneLocation { zone: Zone::Play, owner: PlayerId::new(1) }));
        assert_eq!(
            event.destination,
            Some(ZoneLocation { zone: Zone::Discard, owner: PlayerId::new(1) })
        );
        assert!(state.object_for_instance(bottom).is_none(), "the stack left play");
    }

    #[test]
    fn extract_top_commands_record_events_with_controller_attribution() {
        let player = Player::new(PlayerId::new(1));
        let other = Player::new(PlayerId::new(2));
        let mut state = GameState::new(0, &[player, other]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        // A departure keeps the object's controller for last-known information.
        let bottom =
            state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create bottom");
        let top = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create top");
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
        state
            .apply_command(&Command::ExtractTop {
                object_id: object,
                destination: Zone::Hand,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceDown,
                controller: None,
            })
            .expect("extract to hand");
        let event = state.events.log.last().expect("event");
        assert_eq!(event.kind, EventKind::CardLeftPlay);
        assert_eq!(event.source, Some(object));
        assert_eq!(event.controller, PlayerId::new(1), "a departure names the object's controller");
        assert_eq!(event.affected_cards, vec![top]);

        // A play extraction names the new controller and the object it came from.
        let replay_card =
            state.create_instance(def.id.clone(), PlayerId::new(2)).expect("create played");
        state
            .place_card(
                replay_card,
                Zone::Play,
                PlayerId::new(2),
                Visibility::FaceUp,
                Some(PlayerId::new(2)),
            )
            .expect("play for player 2");
        let replay_object = state.object_for_instance(replay_card).expect("played object");
        state
            .apply_command(&Command::ExtractTop {
                object_id: replay_object,
                destination: Zone::Play,
                destination_owner: PlayerId::new(2),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(2)),
            })
            .expect("extract to play");
        let event = state.events.log.last().expect("event");
        assert_eq!(event.kind, EventKind::PlayedCard);
        assert_eq!(event.controller, PlayerId::new(2), "a play names the new controller");
        assert_eq!(event.source, Some(replay_object));
        assert_eq!(event.affected_cards, vec![replay_card]);

        // Playing the extracted card again requires an explicit controller,
        // which the event then records.
        let bottom_object = state.object_for_instance(bottom).expect("bottom still in play");
        state
            .apply_command(&Command::ExtractTop {
                object_id: bottom_object,
                destination: Zone::Play,
                destination_owner: PlayerId::new(1),
                visibility: Visibility::FaceUp,
                controller: Some(PlayerId::new(1)),
            })
            .expect("extract bottom to play");
        let event = state.events.log.last().expect("event");
        assert_eq!(event.kind, EventKind::PlayedCard);
        assert_eq!(event.controller, PlayerId::new(1));
        assert!(state.object_for_instance(bottom).is_some(), "the card is in play again");
    }

    #[test]
    fn view_for_rejects_unknown_players() {
        let player = Player::new(PlayerId::new(1));
        let state = GameState::new(0, &[player]).expect("valid state");
        assert!(matches!(
            state.view_for(PlayerId::new(9)),
            Err(GameStateError::UnknownPlayer(id)) if id == PlayerId::new(9)
        ));
    }

    // -------------------------------------------------------------------
    // Effective characteristics and keyword families (task 4.1)
    // -------------------------------------------------------------------

    /// The object view reports effective strength, willpower, lore, and
    /// cost, with the modifier amounts visible: a continuous buff, a
    /// debuff, a cost modifier, and a granted keyword, each checked against
    /// the fixture definition.
    #[test]
    fn view_reports_effective_characteristics_keywords_and_modifier_amounts() {
        let opponent = Player::new(PlayerId::new(2));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[opponent, player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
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
        let object = state.object_for_instance(card).expect("object");

        // The printed baseline: 3/4 for 1 lore at cost 3.
        let view = state.view_for(PlayerId::new(2)).expect("view");
        let object_view = view.objects.get(&object).expect("object view");
        assert_eq!(object_view.effective_strength, 3);
        assert_eq!(object_view.effective_willpower, 4);
        assert_eq!(object_view.effective_lore, 1);
        assert_eq!(object_view.effective_cost, 3);
        assert_eq!(object_view.printed_keywords, Vec::new());
        assert_eq!(object_view.granted_keywords, Vec::new());

        // A continuous buff and a debuff: both amounts visible, effective
        // values follow.
        state
            .add_modifier(
                object,
                Characteristic::Strength,
                ModifierOperation::Add,
                ValueExpr::Fixed(2),
                AmountTiming::Continuous,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("buff");
        state
            .add_modifier(
                object,
                Characteristic::Willpower,
                ModifierOperation::Subtract,
                ValueExpr::Fixed(1),
                AmountTiming::ResolvedOnce,
                None,
                Duration::ThisTurn,
                ApplicationMode::AppliedAtResolution,
                None,
                PlayerId::new(1),
            )
            .expect("debuff");

        let view = state.view_for(PlayerId::new(2)).expect("view");
        let object_view = view.objects.get(&object).expect("object view");
        assert_eq!(object_view.effective_strength, 5, "printed 3 plus the continuous buff");
        assert_eq!(object_view.effective_willpower, 3, "printed 4 minus the debuff");
        let buff = view
            .modifiers
            .iter()
            .find(|modifier| {
                modifier.characteristic == Characteristic::Strength
                    && modifier.operation == ModifierOperation::Add
            })
            .expect("the buff is visible to the opponent");
        assert_eq!(buff.amount, Some(2), "the continuous amount is reported");
        let debuff = view
            .modifiers
            .iter()
            .find(|modifier| modifier.operation == ModifierOperation::Subtract)
            .expect("the debuff is visible");
        assert_eq!(debuff.amount, Some(1), "amount is the magnitude; Subtract carries the sign");

        // A cost modifier: the quoted cost drops below the printed cost.
        state
            .add_payment_modifier(
                -2,
                PaymentModifierScope::SpecificCard { instance: card },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
                None,
                None,
            )
            .expect("cost modifier");
        let view = state.view_for(PlayerId::new(1)).expect("view");
        assert_eq!(view.objects.get(&object).expect("object view").effective_cost, 1);

        // A granted keyword: reported as granted, distinct from the
        // definition's printed set.
        state
            .grant_keyword(
                object,
                Keyword::Evasive,
                None,
                Duration::ThisTurn,
                PlayerId::new(1),
                None,
            )
            .expect("grant");
        let view = state.view_for(PlayerId::new(2)).expect("view");
        let object_view = view.objects.get(&object).expect("object view");
        assert_eq!(object_view.printed_keywords, Vec::new(), "nothing printed on the fixture");
        assert_eq!(object_view.granted_keywords, vec![KeywordKind::Evasive]);
    }

    /// A hidden face stays hidden: the object view of a facedown object
    /// carries no effective characteristics or keywords.
    #[test]
    fn view_hides_effective_characteristics_of_hidden_faces() {
        let opponent = Player::new(PlayerId::new(2));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[opponent, player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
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

        let view = state.view_for(PlayerId::new(2)).expect("view");
        let object_view = view.objects.get(&object).expect("object view");
        assert_eq!(object_view.effective_strength, 0, "the opponent sees no characteristics");
        assert_eq!(object_view.effective_cost, 0);
        assert_eq!(object_view.printed_keywords, Vec::new());
        assert_eq!(object_view.granted_keywords, Vec::new());
        assert!(view.modifiers.is_empty(), "modifiers on hidden targets stay redacted");
    }

    // -------------------------------------------------------------------
    // Inkwell knowledge tiers (task 5.1)
    // -------------------------------------------------------------------

    /// The three inkwell knowledge tiers, for both viewers: a turn-action
    /// ink is public, an effect ink from a hand stays owner-known, and an
    /// effect ink from a deck stays anonymous to everyone.
    #[test]
    fn inkwell_tiering_is_public_owner_known_or_anonymous() {
        let opponent = Player::new(PlayerId::new(2));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[opponent, player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        // Tier 1 (CR 4.2.1.1): the turn-action ink is announced openly —
        // the recorded InkedCard command event makes it public.
        let turn_inked = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(turn_inked, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .move_card(turn_inked, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("ink");
        state
            .record_event(
                EventKind::InkedCard,
                None,
                EventCause::Command,
                PlayerId::new(1),
                vec![turn_inked],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Hand, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Inkwell, owner: PlayerId::new(1) }),
                None,
                None,
                None,
            )
            .expect("ink event");

        // Tier 2 (CR 4.2.3.2): an effect put this card into the inkwell
        // from its owner's hand — the owner keeps knowing it.
        let hand_inked = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(hand_inked, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .move_card(hand_inked, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("effect ink");
        state
            .record_event(
                EventKind::CardMoved,
                None,
                EventCause::Ability,
                PlayerId::new(1),
                vec![hand_inked],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Hand, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Inkwell, owner: PlayerId::new(1) }),
                None,
                None,
                None,
            )
            .expect("effect ink event");

        // Tier 3 (CR 7.5.6): an effect moved this card from the deck, which
        // nobody saw the face of — anonymous to everyone.
        let deck_inked = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(deck_inked, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("shuffle in");
        state
            .move_card(deck_inked, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("effect ink");
        state
            .record_event(
                EventKind::CardMoved,
                None,
                EventCause::Ability,
                PlayerId::new(1),
                vec![deck_inked],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Deck, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Inkwell, owner: PlayerId::new(1) }),
                None,
                None,
                None,
            )
            .expect("effect ink event");

        for viewer in [PlayerId::new(1), PlayerId::new(2)] {
            let view = state.view_for(viewer).expect("view");
            assert_eq!(
                view.instances[&turn_inked].definition_id,
                Some(def.id.clone()),
                "turn-action ink is public to viewer {viewer}"
            );
            let expected = if viewer == PlayerId::new(1) { Some(def.id.clone()) } else { None };
            assert_eq!(
                view.instances[&hand_inked].definition_id, expected,
                "hand-inked is owner-only knowledge, viewer {viewer}"
            );
            assert!(
                view.instances[&deck_inked].definition_id.is_none(),
                "deck-inked stays anonymous to viewer {viewer}"
            );
        }
    }

    /// An effect ink from a public source zone is known to every viewer
    /// (CR 7.5.6): everyone saw the card there.
    #[test]
    fn effect_ink_from_a_public_zone_is_public_knowledge() {
        let opponent = Player::new(PlayerId::new(2));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[opponent, player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("discard");
        state
            .move_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("effect ink");
        state
            .record_event(
                EventKind::CardMoved,
                None,
                EventCause::Ability,
                PlayerId::new(1),
                vec![card],
                Vec::new(),
                Some(ZoneLocation { zone: Zone::Discard, owner: PlayerId::new(1) }),
                Some(ZoneLocation { zone: Zone::Inkwell, owner: PlayerId::new(1) }),
                None,
                None,
                None,
            )
            .expect("effect ink event");

        let view = state.view_for(PlayerId::new(2)).expect("view");
        assert_eq!(view.instances[&card].definition_id, Some(def.id.clone()));
    }

    /// Exertion is public status (CR 7.5.4): after a three-ink payment each
    /// payer's inkwell card reports exerted, identically for every viewer.
    #[test]
    fn the_view_reports_the_exerted_ink_split() {
        let opponent = Player::new(PlayerId::new(2));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[opponent, player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let mut ink_cards = Vec::new();
        for _ in 0..3 {
            let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
            state
                .place_card(card, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("ink setup");
            ink_cards.push(card);
        }
        // The ink cards readied: pay for a three-cost card by exerting all
        // three.
        for card in &ink_cards {
            state.set_ink_ready_in_place(*card, false).expect("exert ink");
        }

        for viewer in [PlayerId::new(1), PlayerId::new(2)] {
            let view = state.view_for(viewer).expect("view");
            for card in &ink_cards {
                assert!(
                    view.instances[card].exerted,
                    "the exerted split is public, viewer {viewer}"
                );
            }
        }
    }

    // -------------------------------------------------------------------
    // Deck redaction and the look window (task 5.2)
    // -------------------------------------------------------------------

    /// Deck faces are count-only knowledge even to the owner (CR 7.2.2): a
    /// deck-top look grants the looked cards' faces for the knowledge
    /// window and a later move withdraws them again.
    #[test]
    fn deck_faces_stay_redacted_unless_a_look_grants_them() {
        let opponent = Player::new(PlayerId::new(2));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[opponent, player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("shuffle in");

        // The owner's deck carries no definitions in any view.
        for viewer in [PlayerId::new(1), PlayerId::new(2)] {
            let view = state.view_for(viewer).expect("view");
            assert!(
                view.instances[&card].definition_id.is_none(),
                "the deck face is redacted for viewer {viewer}"
            );
        }

        // A deck-top look makes the card privately known to the looker.
        state.set_visibility(card, Visibility::PrivatelyKnown(PlayerId::new(1))).expect("look");
        let view = state.view_for(PlayerId::new(1)).expect("owner view");
        assert_eq!(view.instances[&card].definition_id, Some(def.id.clone()));
        let view = state.view_for(PlayerId::new(2)).expect("opponent view");
        assert!(view.instances[&card].definition_id.is_none(), "the look is private");

        // The card moves: the knowledge is withdrawn with the move's
        // visibility.
        state
            .move_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("draw");
        let view = state.view_for(PlayerId::new(1)).expect("owner view");
        assert_eq!(view.instances[&card].definition_id, Some(def.id.clone()), "own hand");
        state
            .move_card(card, Zone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("back to the deck");
        let view = state.view_for(PlayerId::new(1)).expect("owner view");
        assert!(
            view.instances[&card].definition_id.is_none(),
            "the look's knowledge does not outlive the move"
        );
    }

    // -------------------------------------------------------------------
    // No free look at inkwell faces (task 5.3)
    // -------------------------------------------------------------------

    /// The inkwell view exposes nothing beyond the knowledge tiers and
    /// exertion: no query path performs a free look at inkwell faces
    /// (CR 7.5.4).
    #[test]
    fn the_inkwell_view_exposes_only_tiered_identities_and_exertion() {
        let opponent = Player::new(PlayerId::new(2));
        let player = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[opponent, player]).expect("valid state");
        let def = character_definition("test-bear", 3, 4, 1);
        state.add_definition(def.clone());

        // A card placed into the inkwell with no ink event at all — the
        // raw placement carries no provenance, so it stays anonymous even
        // to its owner.
        let anonymous = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(anonymous, Zone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("place ink");

        // A card explicitly placed Revealed is forced face-down by the
        // inkwell placement and stays hidden.
        let revealed = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(revealed, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        state
            .move_card(revealed, Zone::Inkwell, PlayerId::new(1), Visibility::Revealed, None)
            .expect("ink revealed");

        // Exertion is the only extra status the inkwell view reports, and
        // it never drags the face with it.
        state.set_ink_ready_in_place(revealed, false).expect("exert ink");
        for viewer in [PlayerId::new(1), PlayerId::new(2)] {
            let view = state.view_for(viewer).expect("view");
            for card in [anonymous, revealed] {
                assert!(
                    view.instances[&card].definition_id.is_none(),
                    "card {card} stays anonymous to viewer {viewer}"
                );
            }
            assert!(view.instances[&revealed].exerted, "exertion is public status");
            assert!(!view.instances[&anonymous].exerted);
        }
    }

    #[test]
    fn set_character_location_rejects_non_character_and_non_location_objects() {
        let p1 = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[p1]).expect("valid state");
        let character_def = character_definition("test-visitor", 2, 3, 1);
        let location_def = CardDefinition {
            kind: CardKind::Location {
                version: "1".to_string(),
                move_cost: 2,
                willpower: 3,
                lore: 1,
            },
            ..character_definition("test-haven", 2, 3, 1)
        };
        state.add_definition(character_def.clone());
        state.add_definition(location_def.clone());
        let character_card =
            state.create_instance(character_def.id.clone(), PlayerId::new(1)).expect("create");
        let location_card =
            state.create_instance(location_def.id.clone(), PlayerId::new(1)).expect("create");
        for card in [character_card, location_card] {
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
        let character = state.object_for_instance(character_card).expect("character object");
        let location = state.object_for_instance(location_card).expect("location object");

        // A location cannot be the moving character (CR 4.7.1).
        assert_eq!(
            state.set_character_location(location, location),
            Err(GameStateError::InvalidMove("only characters can be at a location")),
        );

        // The target must be a location: an in-play character is rejected.
        let other_card =
            state.create_instance(character_def.id.clone(), PlayerId::new(1)).expect("other");
        state
            .place_card(
                other_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let other = state.object_for_instance(other_card).expect("other object");
        assert_eq!(
            state.set_character_location(character, other),
            Err(GameStateError::InvalidMove("characters can be at in-play locations only",)),
        );

        // Unknown object ids fail loudly with the offending id.
        let missing = ObjectInstanceId::from(999);
        assert_eq!(
            state.set_character_location(missing, location),
            Err(GameStateError::UnknownObject(missing)),
        );
        assert_eq!(
            state.set_character_location(character, missing),
            Err(GameStateError::UnknownObject(missing)),
        );
    }

    #[test]
    fn a_located_character_leaving_play_keeps_the_others_located() {
        let p1 = Player::new(PlayerId::new(1));
        let mut state = GameState::new(0, &[p1]).expect("valid state");
        let character_def = character_definition("test-visitor", 2, 3, 1);
        let location_def = CardDefinition {
            kind: CardKind::Location {
                version: "1".to_string(),
                move_cost: 2,
                willpower: 3,
                lore: 1,
            },
            ..character_definition("test-haven", 2, 3, 1)
        };
        state.add_definition(character_def.clone());
        state.add_definition(location_def.clone());
        let first_card =
            state.create_instance(character_def.id.clone(), PlayerId::new(1)).expect("create");
        let second_card =
            state.create_instance(character_def.id.clone(), PlayerId::new(1)).expect("create");
        let location_card =
            state.create_instance(location_def.id.clone(), PlayerId::new(1)).expect("create");
        for card in [first_card, second_card, location_card] {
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
        let first = state.object_for_instance(first_card).expect("first object");
        let second = state.object_for_instance(second_card).expect("second object");
        let location = state.object_for_instance(location_card).expect("location object");
        state.set_character_location(first, location).expect("locate first");
        state.set_character_location(second, location).expect("locate second");

        // CR 5.6.6: the departing character clears its own relation without
        // touching the other characters at the same location.
        state
            .move_object(first, Zone::Discard, PlayerId::new(1), Visibility::FaceUp)
            .expect("leave play");
        assert!(!state.objects.contains_key(&first), "the mover left play");
        assert_eq!(
            state.objects.get(&second).map(|object| object.at_location),
            Some(Some(location)),
            "the character that stayed is still at the location",
        );
    }
}
