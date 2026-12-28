//! Effect primitives: the state mutations one resolving clause performs,
//! from payments and damage to movement, reveals, and play-for-effect.

use super::PaymentFlow;
use super::Resolver;
use crate::expression::cost::{CostExpr, Placement, PlayOptionKind};
use crate::expression::effects::{
    AmountSpec, DestinationOwner, EffectExpr, EffectPlayCost, ModifierCharacteristic, ObjectTarget,
    RevealSource, ValueTiming,
};
use crate::expression::keyword::KeywordKind;
use crate::expression::values::{
    BindingId, Characteristic, ConditionExpr, Duration, EffectStepId, EventKind, PaymentPurpose,
    PlayerRef, Quantity, ReferenceExpr, SelectionVisibility, ValueExpr, Zone,
};
use crate::resolution::error::ResolutionError;
use crate::resolution::step::{DamageDelivery, EffectCursor, ResolutionStep, SelectionAction};
use crate::state::events::EventCause;
use crate::state::planner::{pay_cost, DeterministicChoices, PaymentChoices, PaymentContext};
use crate::state::queue::EffectContext;
use crate::state::{Binding, CardInstanceId, GameState, ObjectInstanceId, PlayerId, Visibility};

/// Resolves a granted ability's full body from the granting card's
/// definition. The payload travels on the ability instance so the grant
/// keeps resolving after the granter leaves play. A named ability the
/// granting card does not define is a data error: grants are data, and
/// resolving one to a no-op would hide the gap.
fn granted_ability_payload(
    ability: &crate::expression::ability::AbilityId,
    context: &EffectContext,
    state: &GameState,
) -> Result<crate::expression::ability::AbilityExpr, ResolutionError> {
    use crate::expression::ability::{effective_ability_id, AbilityExpr};
    let Some(source) = context.source else {
        return Err(ResolutionError::Unsupported(
            "grant ability has no source card to resolve the granted ability from",
        ));
    };
    let Some(definition) = state.definition_of_object(source) else {
        return Err(ResolutionError::Unsupported("grant ability source has no card definition"));
    };
    for expr in &definition.abilities {
        let named = match expr {
            AbilityExpr::Triggered(triggered) => {
                effective_ability_id(triggered.id.as_ref(), triggered.name.as_deref())
            }
            AbilityExpr::Activated(activated) => {
                effective_ability_id(Some(&activated.id), activated.name.as_deref())
            }
            AbilityExpr::Static(static_ability) => {
                effective_ability_id(static_ability.id.as_ref(), static_ability.name.as_deref())
            }
            AbilityExpr::Replacement(replacement) => {
                effective_ability_id(replacement.id.as_ref(), replacement.name.as_deref())
            }
            AbilityExpr::Unencoded { .. } => None,
        };
        if named.as_ref() == Some(ability) {
            return Ok(expr.clone());
        }
    }
    Err(ResolutionError::Unsupported("granted ability is not defined on the granting card"))
}

/// The outcome of one move-to-location resolution.
pub(super) struct MoveCharactersOutcome {
    /// The characters that arrived, in resolution order.
    pub moved: Vec<ObjectInstanceId>,
    /// Why a character's move cost could not be paid, when one failed.
    /// The unpayable character stays where it is; the rest still move
    /// (CR 6.1.5.1's recorded-outcome rule).
    pub unpayable: Option<&'static str>,
}

impl Resolver {
    /// Moves the answered cards to the destination zone, recording events.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn move_cards(
        cards: &[CardInstanceId],
        destination: Zone,
        placement: Placement,
        destination_owner: DestinationOwner,
        reveal: bool,
        enter_exerted: bool,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let visibility = match destination {
            Zone::Play | Zone::Discard => Visibility::FaceUp,
            Zone::Hand | Zone::Deck | Zone::Inkwell => Visibility::FaceDown,
            Zone::Bag => {
                return Err(ResolutionError::Unsupported(
                    "cards never move into the bag; the bag holds resolving effects",
                ));
            }
        };
        let visibility = if reveal { Visibility::Revealed } else { visibility };
        // Bottom placement lands the group underneath the existing contents,
        // in the submitted order from bottom to top.
        if destination == Zone::Deck && placement == Placement::Bottom {
            let mut bottom_first: Vec<CardInstanceId> = cards.to_vec();
            bottom_first.reverse();
            for card in bottom_first {
                Self::move_one_card(
                    card,
                    destination,
                    destination_owner,
                    visibility,
                    enter_exerted,
                    context,
                    state,
                )?;
                let owner = state.instances.get(&card).map(|instance| instance.owner).ok_or(
                    ResolutionError::State(crate::state::GameStateError::UnknownCard(card)),
                )?;
                state.zones.move_to_deck_bottom(card, owner).map_err(ResolutionError::from)?;
            }
            return Ok(());
        }
        for card in cards {
            Self::move_one_card(
                *card,
                destination,
                destination_owner,
                visibility,
                enter_exerted,
                context,
                state,
            )?;
        }
        Ok(())
    }

    /// Moves one card, resolving the destination owner and recording the
    /// zone-change event. Ink landing exerted cannot pay until it is
    /// legally readied (CR 7.5.6).
    #[allow(clippy::too_many_arguments)]
    fn move_one_card(
        card: CardInstanceId,
        destination: Zone,
        destination_owner: DestinationOwner,
        visibility: Visibility,
        enter_exerted: bool,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let Some(instance) = state.instances.get(&card) else {
            return Err(ResolutionError::State(crate::state::GameStateError::UnknownCard(card)));
        };
        let origin = instance.location;
        let owner = match destination_owner {
            DestinationOwner::EffectController => context.controller,
            DestinationOwner::CardOwner => instance.owner,
            DestinationOwner::IteratedPlayer => {
                context.iterated_player.unwrap_or(context.controller)
            }
        };
        let controller = if destination == Zone::Play { Some(context.controller) } else { None };
        // The departure provenance names the departed object, matching
        // whole-object moves, so a leaving card's abilities are findable
        // after the move removed the object (CR 1.8.2 scan).
        let departed = if origin.map(|l| l.zone) == Some(Zone::Play) {
            state.object_for_instance(card)
        } else {
            None
        };
        state.move_card(card, destination, owner, visibility, controller)?;
        if destination == Zone::Inkwell && enter_exerted {
            state.set_ink_ready_in_place(card, false)?;
        }
        let kind = match (origin.map(|l| l.zone), destination) {
            (Some(Zone::Play), _) => EventKind::CardLeftPlay,
            (_, Zone::Play) => EventKind::PlayedCard,
            _ => EventKind::CardMoved,
        };
        // A play's event provenance names the in-play object created for
        // the card, matching command-driven plays; a departure names the
        // departed object. Zone moves carry their origin and destination
        // so moved-card triggers can scope the move.
        let event_source =
            if destination == Zone::Play { state.object_for_instance(card) } else { departed };
        let destination_location = Some(crate::state::ZoneLocation { zone: destination, owner });
        Self::record_card_event(
            state,
            kind,
            context,
            event_source,
            &[card],
            Some((origin, destination_location)),
        )?;
        Ok(())
    }

    /// Discards the answered cards to their owners' discard piles.
    pub(super) fn discard_cards(
        cards: &[CardInstanceId],
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for card in cards {
            let Some(instance) = state.instances.get(card) else { continue };
            let owner = instance.owner;
            state.move_card(*card, Zone::Discard, owner, Visibility::FaceUp, None)?;
            Self::record_card_event(
                state,
                EventKind::CardDiscarded,
                context,
                None,
                &[*card],
                None,
            )?;
        }
        Ok(())
    }

    /// Moves characters to an in-play location through the move flow
    /// (CR 4.7): the destination's move cost is planned and paid per
    /// character unless the move is free, moving to the current location
    /// is a free no-op (CR 4.7.2), and every arrival is announced so
    /// arrival triggers resolve (CR 4.7.4). The move cost quotes against
    /// the location's definition so its payment modifiers apply
    /// (CR 4.7.3.2–4.7.3.4).
    pub(super) fn move_characters_to_location(
        characters: &[ObjectInstanceId],
        destination: ObjectInstanceId,
        free_move: bool,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<MoveCharactersOutcome, ResolutionError> {
        // A destination that is not an in-play location is a broken
        // definition, not an empty result: validation should have rejected
        // it, so reaching resolution fails loudly (CR 4.7.1).
        let Some(location_object) = state.objects.get(&destination) else {
            return Err(ResolutionError::Unsupported(
                "a move-to-location destination must be an object in play",
            ));
        };
        if !location_object.is_in_play() {
            return Err(ResolutionError::Unsupported(
                "a move-to-location destination must be in play",
            ));
        }
        let location_card = location_object.top_instance().ok_or(ResolutionError::Unsupported(
            "a move-to-location destination has no top card",
        ))?;
        let location_definition = state.definition_of_object(destination).ok_or(
            ResolutionError::Unsupported("a move-to-location destination has no definition"),
        )?;
        let crate::schema::CardKind::Location { move_cost, .. } = &location_definition.kind else {
            return Err(ResolutionError::Unsupported(
                "a move-to-location destination must be a location",
            ));
        };
        let move_cost = *move_cost;

        // Every moved object must be a character: checking the whole batch
        // before any payment keeps a broken definition from paying for a
        // partial move (CR 4.7.1).
        for character in characters {
            let is_character = state.definition_of_object(*character).is_some_and(|definition| {
                matches!(definition.kind, crate::schema::CardKind::Character { .. })
            });
            if !is_character {
                return Err(ResolutionError::Unsupported(
                    "a move-to-location effect only moves characters",
                ));
            }
        }

        let mut outcome = MoveCharactersOutcome { moved: Vec::new(), unpayable: None };
        for character in characters {
            // Moving to the character's current location is a legal no-op:
            // no cost, no event (CR 4.7.2).
            if state.objects.get(character).and_then(|object| object.at_location)
                == Some(destination)
            {
                continue;
            }
            if !free_move {
                let ctx = PaymentContext::card_cost(
                    PaymentPurpose::EffectCost,
                    context.controller,
                    location_card,
                    Some(destination),
                    EventCause::Ability,
                );
                let cost = CostExpr::Ink(ValueExpr::Fixed(move_cost));
                // An unpayable move cost is a recorded outcome, not a
                // machine failure (CR 6.1.5.1): this character stays where
                // it is and the remaining characters still move.
                if let Err(error) = pay_cost(state, &cost, &ctx, &mut DeterministicChoices) {
                    match error {
                        crate::state::GameStateError::InvalidMove(_) => {
                            outcome.unpayable = Some("the location's move cost cannot be paid");
                            continue;
                        }
                        other => return Err(ResolutionError::State(other)),
                    }
                }
            }
            state.set_character_location(*character, destination)?;
            let character_card = state
                .objects
                .get(character)
                .and_then(crate::state::stack::Object::top_instance)
                .ok_or(ResolutionError::Unsupported("a moved character has no top card"))?;
            state.record_location_move_event(
                *character,
                destination,
                EventCause::Ability,
                context.controller,
                character_card,
                location_card,
                None,
            )?;
            outcome.moved.push(*character);
        }
        Ok(outcome)
    }

    /// Records one move-to-location outcome: an unpayable move cost is a
    /// recorded failure outcome, not a machine error (CR 6.1.5.1).
    pub(super) fn record_move_outcome(
        &mut self,
        outcome: &MoveCharactersOutcome,
        context: &EffectContext,
    ) {
        if let Some(reason) = outcome.unpayable {
            self.failures.push(crate::resolution::step::RecordedFailure {
                kind: crate::resolution::step::FailureKind::UnpayableCost,
                controller: context.controller,
                reason,
            });
        }
    }

    /// Attempts a pay-then cost through the payment planner.
    pub(super) fn pay_for_effect(
        cost: &CostExpr,
        context: &EffectContext,
        state: &mut GameState,
        branch: Option<usize>,
    ) -> Result<PaymentFlow, ResolutionError> {
        let ctx = PaymentContext::for_effect(
            PaymentPurpose::EffectCost,
            context.controller,
            context.source,
            EventCause::Ability,
        );
        let mut choices: Box<dyn PaymentChoices> = match branch {
            Some(index) => Box::new(FixedBranchChoice::new(index)),
            None => Box::new(DeterministicChoices),
        };
        match pay_cost(state, cost, &ctx, choices.as_mut()) {
            Ok(record) => Ok(PaymentFlow::Paid(Box::new(record))),
            // A cost the player cannot pay is a recorded outcome, not a
            // machine failure (CR 6.1.5.1). Cost shapes the planner cannot
            // express stay loud as unsupported values.
            Err(crate::state::GameStateError::InvalidMove(reason)) => {
                Ok(PaymentFlow::Unpayable(reason))
            }
            Err(error) => Err(ResolutionError::State(error)),
        }
    }

    /// Applies a characteristic modifier to the referenced objects.
    #[allow(clippy::too_many_lines)]
    #[allow(clippy::too_many_arguments)]
    /// Applies a modifier to the resolved objects.
    pub(super) fn apply_modifier_to_objects(
        &mut self,
        objects: Vec<ObjectInstanceId>,
        characteristic: ModifierCharacteristic,
        amount: &ValueTiming,
        operation: crate::expression::effects::ModifierOperation,
        duration: &Duration,
        unless: Option<&ConditionExpr>,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let rule_permission = match characteristic {
            ModifierCharacteristic::CanQuest => Some(crate::expression::ability::Permission::Quest),
            ModifierCharacteristic::CanChallenge => {
                Some(crate::expression::ability::Permission::Challenge)
            }
            ModifierCharacteristic::CanTakeChallengeDamage => {
                Some(crate::expression::ability::Permission::ChallengeDamage)
            }
            ModifierCharacteristic::CanReady => Some(crate::expression::ability::Permission::Ready),
            // The inkable property scopes a player's hand, and hand cards
            // are not objects a runtime modifier could attach to: the
            // continuous static over a hand-zone query is the supported
            // form, so an effect-created one fails loudly (CR 4.2.2).
            ModifierCharacteristic::Inkable => {
                return Err(ResolutionError::Unsupported(
                    "the inkable rule modifier is hand-scoped; effect-created inkability \
                     modifiers are not supported",
                ));
            }
            ModifierCharacteristic::Strength
            | ModifierCharacteristic::Willpower
            | ModifierCharacteristic::Lore => None,
        };
        if let Some(permission) = rule_permission {
            if operation != crate::expression::effects::ModifierOperation::Set {
                return Err(ResolutionError::Unsupported(
                    "rule modifiers only support setting permission to false",
                ));
            }
            let ValueTiming::Resolved(value) = amount else {
                return Err(ResolutionError::Unsupported(
                    "rule modifiers require a resolved false permission value",
                ));
            };
            if self.evaluate_value(value, context, state)? != 0 {
                return Err(ResolutionError::Unsupported(
                    "granting rules permissions is not a meaningful generated modifier",
                ));
            }
            for object in objects {
                if !state.objects.contains_key(&object) {
                    continue;
                }
                state.add_rule_modifier(
                    object,
                    permission,
                    None,
                    duration.clone(),
                    context.generation_event,
                    context.controller,
                    unless.cloned(),
                )?;
            }
            return Ok(());
        }
        if unless.is_some() {
            return Err(ResolutionError::Unsupported(
                "an escape condition only applies to rule preventions",
            ));
        }
        let characteristic = match characteristic {
            ModifierCharacteristic::Strength => Characteristic::Strength,
            ModifierCharacteristic::Willpower => Characteristic::Willpower,
            ModifierCharacteristic::Lore => Characteristic::Lore,
            ModifierCharacteristic::CanQuest
            | ModifierCharacteristic::CanChallenge
            | ModifierCharacteristic::CanTakeChallengeDamage
            | ModifierCharacteristic::CanReady
            | ModifierCharacteristic::Inkable => unreachable!("rule modifiers returned above"),
        };
        let operation = match operation {
            crate::expression::effects::ModifierOperation::Add => {
                crate::state::ModifierOperation::Add
            }
            crate::expression::effects::ModifierOperation::Subtract => {
                crate::state::ModifierOperation::Subtract
            }
            crate::expression::effects::ModifierOperation::Set => {
                crate::state::ModifierOperation::Set
            }
        };
        // Resolved amounts are evaluated once here, with the resolution
        // context available, then stored as a constant. Continuous amounts
        // re-evaluate from state; bindings do not outlive the resolution, so
        // a continuous expression that needs one fails loudly at query time.
        let (amount_expr, timing) = match amount {
            ValueTiming::Resolved(expr) => {
                let evaluated = self.evaluate_value(expr, context, state)?;
                let fixed = i32::try_from(evaluated).map_err(|_| {
                    ResolutionError::State(crate::state::GameStateError::IntegerOverflow)
                })?;
                (ValueExpr::Fixed(fixed), crate::state::AmountTiming::ResolvedOnce)
            }
            ValueTiming::Current(expr) => {
                ((**expr).clone(), crate::state::AmountTiming::Continuous)
            }
        };
        for object in objects {
            if !state.objects.contains_key(&object) {
                continue;
            }
            state.add_modifier(
                object,
                characteristic,
                operation,
                amount_expr.clone(),
                timing,
                None,
                duration.clone(),
                crate::state::ApplicationMode::AppliedAtResolution,
                context.generation_event,
                context.controller,
            )?;
        }
        Ok(())
    }

    /// Grants a complete named ability to the resolved objects. The
    /// granting card's definition supplies the granted ability's full
    /// definition, which travels on the ability instance so the grant keeps
    /// resolving after the granter leaves play.
    pub(super) fn grant_ability_to_objects(
        objects: Vec<ObjectInstanceId>,
        ability: &crate::expression::ability::AbilityId,
        duration: &Duration,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let payload = granted_ability_payload(ability, context, state)?;
        for object in objects {
            if !state.objects.contains_key(&object) {
                continue;
            }
            // The grant's duration is tracked as a generated effect so the
            // duration work (task 4.1) can expire it.
            let grant_effect = state.create_generated_effect(
                Some(object),
                context.controller,
                duration.clone(),
                None,
                context.generation_event,
            )?;
            state.create_granted_ability_instance(
                object,
                ability.clone(),
                payload.clone(),
                context.controller,
                grant_effect,
            )?;
        }
        Ok(())
    }

    /// Grants a typed keyword instance to the resolved objects. The
    /// granting object anchors `IndefiniteWhileSourceInPlay` grants.
    pub(super) fn grant_keyword_to_objects(
        objects: Vec<ObjectInstanceId>,
        keyword: &crate::expression::keyword::Keyword,
        duration: &Duration,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in objects {
            if !state.objects.contains_key(&object) {
                continue;
            }
            state.grant_keyword(
                object,
                keyword.clone(),
                context.source,
                duration.clone(),
                context.controller,
                context.generation_event,
            )?;
        }
        Ok(())
    }

    /// Deals or puts damage on the targeted objects.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parameters mirror the damage effect node's fields"
    )]
    pub(super) fn damage_step(
        &mut self,
        target: &ObjectTarget,
        amount: &AmountSpec,
        source: Option<ObjectInstanceId>,
        delivery: DamageDelivery,
        bind: Option<BindingId>,
        step_id: EffectStepId,
        cursor: &mut EffectCursor,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        if let ObjectTarget::Select(selection) = target {
            let AmountSpec::Exactly(expr) = amount else {
                return Err(ResolutionError::Unsupported(
                    "up-to damage amounts need the choice work (task 2.1)",
                ));
            };
            let evaluated = self.evaluate_value(expr, context, state)?;
            let amount = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
            let step = self.card_selection_step(
                selection,
                bind,
                Some(SelectionAction::Damage { amount, source, delivery }),
                cursor,
                state,
            )?;
            return Ok(step);
        }
        let objects = self.resolve_object_target(target, context, state)?;
        let AmountSpec::Exactly(expr) = amount else {
            return Err(ResolutionError::Unsupported(
                "up-to damage amounts need the choice work (task 2.1)",
            ));
        };
        let evaluated = self.evaluate_value(expr, context, state)?;
        let damage = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
        let total = Self::apply_damage(&objects, damage, source, delivery, context, state)?;
        let affected_cards = Self::top_cards_of(&objects, state);
        self.record_outcome(step_id, |outcome| {
            outcome.amount_gained = i64::from(total);
            outcome.affected = affected_cards;
        });
        self.bind_value(bind, i64::from(total));
        Ok(None)
    }

    /// Applies `amount` damage to each object, returning the total actually
    /// placed, with one provenance-bearing event for the batch. Dealt damage
    /// is reduced per object by that object's Resist before it is placed;
    /// put damage is not (CR 8.8.1, CR 8.8.3). A dealt amount that Resist
    /// reduces to zero is still a deal (CR 8.8.2's example: the triggered
    /// ability watching "deals damage" occurs), so the event fires whenever
    /// a positive amount was dealt to a real object, even if no counters
    /// were placed.
    pub(super) fn apply_damage(
        objects: &[ObjectInstanceId],
        amount: u32,
        source: Option<ObjectInstanceId>,
        delivery: DamageDelivery,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<u32, ResolutionError> {
        let mut total: u32 = 0;
        let mut victims = 0usize;
        for object in objects {
            // CR 8.8.1: the victim's total effective Resist reduces the
            // damage dealt to it (CR 1.9.4.2), floored at zero; reduced to
            // zero means no damage (CR 8.8.2). Each application reads the
            // pre-application amount once, so two deals are each reduced
            // independently.
            let amount = match delivery {
                DamageDelivery::Dealt => {
                    let resist = state.resist_total(*object)?;
                    amount.saturating_sub(u32::try_from(resist.max(0)).unwrap_or(u32::MAX))
                }
                DamageDelivery::Put => amount,
            };
            let Some(game_object) = state.objects.get_mut(object) else { continue };
            victims += 1;
            let before = game_object.damage;
            game_object.damage = before.saturating_add(amount);
            if game_object.damage > before {
                total += game_object.damage - before;
            }
        }
        if amount > 0 && victims > 0 {
            let affected_cards: Vec<CardInstanceId> =
                Self::top_cards_of(objects, state).into_iter().collect();
            // An explicit damage source is the event's provenance; absent
            // one, the effect's own source is responsible for the damage.
            // The recorded amount is the pre-Resist dealt amount (CR 1.9):
            // Resist reduces the counters placed, not the deal that the
            // event reports.
            Self::record_event_parts_with_amount(
                state,
                EventKind::DamageDealt,
                source.or(context.source),
                context,
                affected_cards,
                &[],
                Some(amount),
            )?;
        }
        Ok(total)
    }

    /// The in-play objects for the answered cards, deduplicated.
    pub(super) fn objects_of_cards(
        cards: &[CardInstanceId],
        state: &GameState,
    ) -> Vec<ObjectInstanceId> {
        let mut objects = Vec::new();
        for card in cards {
            if let Some(object) = state.object_for_instance(*card) {
                if !objects.contains(&object) {
                    objects.push(object);
                }
            }
        }
        objects
    }

    /// Exerts the selected objects, recording one event per exerted object.
    pub(super) fn exert_selected_objects(
        cards: &[CardInstanceId],
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in Self::objects_of_cards(cards, state) {
            if state.objects.contains_key(&object) && state.exert_object(object).is_ok() {
                Self::record_event(state, EventKind::ObjectExerted, context, &[object], &[])?;
            }
        }
        Ok(())
    }

    /// Readies the selected objects, recording one event per object that
    /// actually transitions from exerted to ready — the Ready step readies
    /// only not-ready objects (CR 3.2.1.1), and readying an already-ready
    /// object is no readying.
    pub(super) fn ready_selected_objects(
        cards: &[CardInstanceId],
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in Self::objects_of_cards(cards, state) {
            let exerted = state.objects.get(&object).is_some_and(|object| !object.ready);
            if exerted && state.ready_object(object).is_ok() {
                Self::record_event(state, EventKind::ObjectReadied, context, &[object], &[])?;
            }
        }
        Ok(())
    }

    /// Banishes the selected objects with effect provenance, mirroring the
    /// direct `Banish` clause's event details.
    pub(super) fn banish_selected_objects(
        cards: &[CardInstanceId],
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        for object in Self::objects_of_cards(cards, state) {
            let Some(game_object) = state.objects.get(&object) else { continue };
            let victim_controller = game_object.controller;
            let Some(top) = game_object.top_instance() else { continue };
            // Read before the move dissolves the object (CR 5.6.6).
            let subject_at_location = game_object.at_location;
            let mut subject_keywords = Vec::new();
            for kind in KeywordKind::ALL {
                if state.has_keyword(object, kind)? {
                    subject_keywords.push(kind);
                }
            }
            let Some(owner) = state.instances.get(&top).map(|instance| instance.owner) else {
                continue;
            };
            if state.move_object(object, Zone::Discard, owner, Visibility::FaceUp).is_ok() {
                state
                    .record_event_with_banishment_details(
                        EventKind::Banished,
                        Some(object),
                        EventCause::Ability,
                        victim_controller,
                        vec![top],
                        None,
                        subject_keywords,
                        subject_at_location,
                    )
                    .map_err(ResolutionError::from)?;
            }
        }
        Ok(())
    }

    /// Removes damage from each of the given objects, returning the total
    /// amount actually removed.
    ///
    /// The amount applies per object, mirroring the dealing side: "remove
    /// up to 3 damage from each of your characters" lets every character
    /// lose up to 3 independently (CR 5.2.4 "each" wording). Removal is
    /// beneficial-only, so the deterministic amount is the maximum the
    /// object's damage allows; no Set 1 interaction rewards removing less.
    /// Dealing damage up to N stays a loud unsupported case because choosing
    /// less can be strategic.
    pub(super) fn remove_damage(
        &mut self,
        objects: &[ObjectInstanceId],
        amount: &AmountSpec,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<u32, ResolutionError> {
        let expr = match amount {
            AmountSpec::Exactly(expr) | AmountSpec::UpTo(expr) => expr,
        };
        let evaluated = self.evaluate_value(expr, context, state)?;
        let limit = u32::try_from(evaluated.max(0)).unwrap_or(u32::MAX);
        Self::remove_damage_up_to(objects, limit, context, state)
    }

    /// Removes up to `limit` damage from each object, recording one
    /// provenance-bearing event per batch.
    pub(super) fn remove_damage_up_to(
        objects: &[ObjectInstanceId],
        limit: u32,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<u32, ResolutionError> {
        let mut removed_total: u32 = 0;
        let mut damaged_objects = Vec::new();
        for object in objects {
            // CR 5.2.4: RemoveDamage prevention skips objects that cannot
            // have their damage removed (covers RemoveDamage + MoveDamage
            // from-side). Check prevention before get_mut to avoid borrowing
            // conflicts.
            if state
                .prevention_applies(*object, crate::expression::ability::Permission::RemoveDamage)?
            {
                continue;
            }
            let Some(game_object) = state.objects.get_mut(object) else { continue };
            let removed = game_object.damage.min(limit);
            game_object.damage -= removed;
            removed_total += removed;
            if removed > 0 {
                damaged_objects.push(*object);
            }
        }
        if !damaged_objects.is_empty() {
            Self::record_event(state, EventKind::DamageRemoved, context, &damaged_objects, &[])?;
        }
        Ok(removed_total)
    }

    /// Looks at cards from a source, privately known to the chooser, and
    /// returns them for binding.
    pub(super) fn look_at_cards(
        &self,
        from: &RevealSource,
        quantity: Quantity,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<Vec<CardInstanceId>, ResolutionError> {
        // Both bounded quantities look at up to the counted cards.
        let wanted = match quantity {
            Quantity::Exactly(n) | Quantity::UpTo(n) => usize::try_from(n).unwrap_or(usize::MAX),
            _ => usize::MAX,
        };
        let mut cards: Vec<CardInstanceId> = match from {
            RevealSource::TopOfDeck { count, owner } => {
                let owner_player = self.resolve_player(owner.clone(), context, state)?;
                let deck = state.zones.cards_in_zone(Zone::Deck, owner_player)?;
                let count = usize::try_from(*count).unwrap_or(usize::MAX).min(deck.len());
                deck[deck.len() - count..].to_vec()
            }
            RevealSource::Group(name) => match self.context.binding(name) {
                Some(Binding::Cards(cards)) => cards.iter().copied().collect(),
                _ => return Err(ResolutionError::UnknownBinding(name.clone())),
            },
            RevealSource::Zone { zone, owner } => {
                let owner_player = self.resolve_player(owner.clone(), context, state)?;
                state
                    .zones
                    .cards_in_zone(*zone, owner_player)?
                    .iter()
                    .rev()
                    .copied()
                    .take(wanted)
                    .collect()
            }
        };
        cards.truncate(wanted);
        for card in &cards {
            state.set_visibility(*card, Visibility::PrivatelyKnown(context.controller))?;
        }
        Ok(cards)
    }

    /// Reveals cards from a zone, the top of a deck, or a bound group.
    pub(super) fn reveal_cards(
        &mut self,
        from: &RevealSource,
        visibility: SelectionVisibility,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<Vec<CardInstanceId>, ResolutionError> {
        let cards: Vec<CardInstanceId> = match from {
            RevealSource::Zone { zone, owner } => {
                let owner_player = self.resolve_player(owner.clone(), context, state)?;
                state
                    .zones
                    .cards_in_zone(*zone, owner_player)
                    .map_err(ResolutionError::from)?
                    .to_vec()
            }
            RevealSource::TopOfDeck { count, owner } => {
                let owner_player = self.resolve_player(owner.clone(), context, state)?;
                let deck = state
                    .zones
                    .cards_in_zone(Zone::Deck, owner_player)
                    .map_err(ResolutionError::from)?;
                let count = usize::try_from(*count).unwrap_or(usize::MAX).min(deck.len());
                deck[deck.len() - count..].to_vec()
            }
            RevealSource::Group(name) => match self.context.binding(name) {
                Some(Binding::Cards(cards)) => cards.iter().copied().collect(),
                _ => return Err(ResolutionError::UnknownBinding(name.clone())),
            },
        };
        let viewer = match visibility {
            SelectionVisibility::Public => None,
            SelectionVisibility::PrivateToChooser => Some(context.controller),
        };
        for card in &cards {
            state.reveal(*card, viewer)?;
        }
        // Reveals are observable: the provenance event lists exactly the
        // cards that became known, while private looks record nothing.
        Self::record_card_event(state, EventKind::CardRevealed, context, None, &cards, None)?;
        Ok(cards)
    }

    /// Plays referenced cards through the shared payment algebra and the
    /// normal entered-play event shape. Actions become nested work with a
    /// follow-up move to the discard after their effects finish. Every
    /// candidate is validated against the play's typed restrictions before
    /// any candidate pays or moves, so a refused candidate never leaves a
    /// partial play behind (CR 1.5.5.3).
    #[expect(
        clippy::too_many_arguments,
        reason = "the parameters mirror the play expression's fields"
    )]
    pub(super) fn play_cards_for_effect(
        &mut self,
        reference: &ReferenceExpr,
        player: PlayerRef,
        play_cost: &EffectPlayCost,
        restrictions: &crate::expression::effects::EffectPlayRestrictions,
        enter_exerted: bool,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let player = self.resolve_player(player, context, state)?;
        let cards = self.resolve_reference_cards(reference, context, state)?;
        let source_zone = restrictions.source_zone.unwrap_or(Zone::Hand);
        let mut resolved = Vec::with_capacity(cards.len());
        for card in cards {
            let (definition_id, owner, location) = {
                let instance = state.instances.get(&card).ok_or(ResolutionError::State(
                    crate::state::GameStateError::UnknownCard(card),
                ))?;
                (
                    instance.definition_id.clone(),
                    instance.owner,
                    instance.location.ok_or(ResolutionError::State(
                        crate::state::GameStateError::NotInZone(card),
                    ))?,
                )
            };
            if location.zone != source_zone || location.owner != player {
                return Err(ResolutionError::Unsupported(
                    "effect-initiated plays require the referenced card in the playing player's source zone",
                ));
            }
            let definition = state
                .definitions
                .get(&definition_id)
                .ok_or_else(|| {
                    ResolutionError::State(crate::state::GameStateError::UnknownDefinition(
                        definition_id.clone(),
                    ))
                })?
                .clone();
            self.check_play_restrictions(card, &definition, restrictions, state)?;
            // CR 1.2.2: a continuous play prevention denies the play itself,
            // exactly like the turn-action path — an effect cannot launder a
            // play the rules prevent.
            if state.play_prevention_applies(player, &definition)? {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "play prevention",
                });
            }
            resolved.push((card, owner, location, definition));
        }
        for (card, owner, location, definition) in resolved {
            self.play_one_card_for_effect(
                card,
                owner,
                location,
                &definition,
                play_cost,
                enter_exerted,
                player,
                context,
                state,
            )?;
        }
        Ok(())
    }

    /// Pays for, moves, and announces one already-validated candidate, and
    /// schedules an action's effect as nested work.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parameters mirror the played card's validation and provenance inputs"
    )]
    fn play_one_card_for_effect(
        &mut self,
        card: CardInstanceId,
        owner: PlayerId,
        location: crate::state::ZoneLocation,
        definition: &crate::schema::CardDefinition,
        play_cost: &EffectPlayCost,
        enter_exerted: bool,
        player: PlayerId,
        context: &EffectContext,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let (cost, purpose) = match play_cost {
            EffectPlayCost::Normal => (
                CostExpr::Ink(ValueExpr::Fixed(i32::from(definition.cost))),
                PaymentPurpose::PlayCard,
            ),
            EffectPlayCost::Free => (CostExpr::None, PaymentPurpose::AlternateCost),
            EffectPlayCost::AlternateCost(cost) => {
                ((**cost).clone(), PaymentPurpose::AlternateCost)
            }
        };
        let payment_context = PaymentContext::play(purpose, player, card, EventCause::Ability);
        pay_cost(state, &cost, &payment_context, &mut DeterministicChoices)?;
        state.move_card_in_place(card, Zone::Play, owner, Visibility::FaceUp, Some(player))?;
        let object = state.object_for_instance(card);
        if matches!(definition.kind, crate::schema::CardKind::Character { .. }) {
            if let Some(object_id) = object {
                if let Some(object) = state.objects.get_mut(&object_id) {
                    object.drying = true;
                    // The card's own printed entry marker rides the effect
                    // play exactly like the turn-action play path.
                    if enter_exerted || definition.enters_play_exerted() {
                        object.ready = false;
                    }
                }
            }
        }
        let generated_effect = match context.usage_key {
            Some(crate::state::UsageKey::Effect(effect)) => Some(effect),
            _ => None,
        };
        // The cost mode maps onto the named play-option provenance: Normal
        // and Free are named options; a configured alternate cost is an
        // unnamed cost expression, not one of the card's options.
        let play_option = match play_cost {
            EffectPlayCost::Normal => Some(PlayOptionKind::Normal),
            EffectPlayCost::Free => Some(PlayOptionKind::Free),
            EffectPlayCost::AlternateCost(_) => None,
        };
        state.record_played_event(
            object,
            EventCause::Ability,
            player,
            vec![card],
            Some(location),
            Some(crate::state::ZoneLocation { zone: Zone::Play, owner: player }),
            generated_effect,
            play_option,
        )?;

        if matches!(definition.kind, crate::schema::CardKind::Action { .. }) {
            let mut clauses = definition.effects.clone();
            clauses.push(EffectExpr::MoveReferencedCards {
                reference: ReferenceExpr::TriggeringCard,
                expected_zone: Some(Zone::Play),
                destination: Zone::Discard,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                reveal: false,
                enter_exerted: false,
                bind: None,
            });
            let nested_context = EffectContext {
                source: object,
                controller: player,
                triggering_card: Some(card),
                triggering_player: Some(player),
                generation_event: None,
                iterated_player: None,
                usage_key: None,
                proposed_event: None,
                bindings: context.bindings.clone(),
            };
            self.schedule_nested_action(EffectExpr::Sequence(clauses), nested_context);
        }
        Ok(())
    }

    /// Checks one candidate against the play's typed restrictions. The
    /// printed cost decides legality: payment modifiers and free plays
    /// adjust the amount paid only (CR 1.5.4, CR 4.3.5, CR 4.3.6).
    fn check_play_restrictions(
        &self,
        card: CardInstanceId,
        definition: &crate::schema::CardDefinition,
        restrictions: &crate::expression::effects::EffectPlayRestrictions,
        state: &GameState,
    ) -> Result<(), ResolutionError> {
        Self::check_card_shape(card, definition, restrictions)?;
        self.check_play_costs(card, definition, restrictions, state)?;
        self.check_same_name(card, definition, restrictions, state)
    }

    fn check_card_shape(
        card: CardInstanceId,
        definition: &crate::schema::CardDefinition,
        restrictions: &crate::expression::effects::EffectPlayRestrictions,
    ) -> Result<(), ResolutionError> {
        if let Some(kind) = restrictions.kind {
            let matches = match kind {
                crate::expression::values::KindFilter::Any => true,
                crate::expression::values::KindFilter::Character => {
                    matches!(definition.kind, crate::schema::CardKind::Character { .. })
                }
                crate::expression::values::KindFilter::Action => {
                    matches!(definition.kind, crate::schema::CardKind::Action { .. })
                }
                crate::expression::values::KindFilter::Song => {
                    matches!(definition.kind, crate::schema::CardKind::Action { song: true })
                }
                crate::expression::values::KindFilter::Item => {
                    matches!(definition.kind, crate::schema::CardKind::Item)
                }
                crate::expression::values::KindFilter::Location => {
                    matches!(definition.kind, crate::schema::CardKind::Location { .. })
                }
            };
            if !matches {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "card kind filter",
                });
            }
        }
        if let Some(required) = &restrictions.classifications {
            let has_all = required
                .iter()
                .all(|wanted| definition.classifications.iter().any(|have| have == wanted));
            if !has_all {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "required classification",
                });
            }
        }
        Ok(())
    }

    fn check_play_costs(
        &self,
        card: CardInstanceId,
        definition: &crate::schema::CardDefinition,
        restrictions: &crate::expression::effects::EffectPlayRestrictions,
        state: &GameState,
    ) -> Result<(), ResolutionError> {
        if let Some(cost) = &restrictions.printed_cost {
            if !cost.op.holds(i64::from(definition.cost), i64::from(cost.value)) {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "printed-cost bound",
                });
            }
        }
        if let Some(bound) = &restrictions.at_most_cost_of {
            let ceiling = self.bound_card_cost(bound, state)?;
            if i64::from(definition.cost) > ceiling {
                return Err(ResolutionError::PlayRestrictionViolation {
                    card,
                    reason: "bound printed-cost ceiling",
                });
            }
        }
        Ok(())
    }

    fn check_same_name(
        &self,
        card: CardInstanceId,
        definition: &crate::schema::CardDefinition,
        restrictions: &crate::expression::effects::EffectPlayRestrictions,
        state: &GameState,
    ) -> Result<(), ResolutionError> {
        let Some(binding) = &restrictions.same_name_as else {
            return Ok(());
        };
        let Some(binding_val) = self.context.binding(binding) else {
            return Err(ResolutionError::UnknownBinding(binding.clone()));
        };
        let Binding::Cards(cards) = binding_val else {
            return Err(ResolutionError::Unsupported("a same-name-as binding must bind cards"));
        };
        let Some(bound_card) = (cards.len() == 1).then(|| cards.first()).flatten() else {
            return Err(ResolutionError::Unsupported(
                "a same-name-as binding must hold exactly one card",
            ));
        };
        let bound_definition = bound_definition(*bound_card, state)?;
        if definition.name.name != bound_definition.name.name {
            return Err(ResolutionError::PlayRestrictionViolation {
                card,
                reason: "same-name binding",
            });
        }
        Ok(())
    }

    fn bound_card_cost(
        &self,
        binding: &BindingId,
        state: &GameState,
    ) -> Result<i64, ResolutionError> {
        let Some(binding_val) = self.context.binding(binding) else {
            return Err(ResolutionError::UnknownBinding(binding.clone()));
        };
        let Binding::Cards(cards) = binding_val else {
            return Err(ResolutionError::Unsupported("a bound-cost binding must bind cards"));
        };
        let Some(card) = (cards.len() == 1).then(|| cards.first()).flatten() else {
            return Err(ResolutionError::Unsupported(
                "a bound-cost binding must hold exactly one card",
            ));
        };
        Ok(i64::from(bound_definition(*card, state)?.cost))
    }
}

fn bound_definition(
    card: CardInstanceId,
    state: &GameState,
) -> Result<&crate::schema::CardDefinition, ResolutionError> {
    let instance = state
        .instances
        .get(&card)
        .ok_or(ResolutionError::State(crate::state::GameStateError::UnknownCard(card)))?;
    state.definitions.get(&instance.definition_id).ok_or_else(|| {
        ResolutionError::State(crate::state::GameStateError::UnknownDefinition(
            instance.definition_id.clone(),
        ))
    })
}

/// A payment-choices implementation that pays the branch a player chose.
struct FixedBranchChoice {
    branch: usize,
}

impl FixedBranchChoice {
    const fn new(branch: usize) -> Self {
        Self { branch }
    }
}

impl PaymentChoices for FixedBranchChoice {
    fn choose_branch(&mut self, _branches: usize) -> Option<usize> {
        Some(self.branch)
    }
}
