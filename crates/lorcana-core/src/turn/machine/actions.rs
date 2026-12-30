//! Player actions: ink, card plays, activated abilities, quest, and
//! challenge, with the shared legality guards they rely on.

use crate::expression::ability::AbilityId;
use crate::expression::cost::CostExpr;
use crate::expression::keyword::{is_support_trigger, KeywordKind};
use crate::expression::values::{Duration, EventKind, PaymentPurpose, UsagePolicy, Zone};
use crate::resolution::{ResolutionError, Resolver};
use crate::schema::{CardDefinition, CardKind};
use crate::state::planner::{self, DeterministicChoices, PaymentContext, ResolvedPlayOption};
use crate::state::queue::EffectContext;
use crate::state::stack::Object;
use crate::state::{
    CardInstanceId, EventCause, GameState, GameStateError, ObjectInstanceId, PlayerId, TurnPhase,
    Visibility,
};
use crate::turn::command::{ActionRejection, RejectionKind, TurnOutcome};

use super::{
    ChallengeReplacementChoice, ChallengeStep, PendingChallengeRewrite, PlayDeclaration, Stage,
    TurnError, TurnFlow, TurnMachine, TurnResult,
};

/// The challenge target validated by [`TurnMachine::validate_defender`].
struct ValidatedDefender {
    /// The defender's top card.
    top: CardInstanceId,
    /// The defending player.
    controller: PlayerId,
    /// Locations have no ready/exerted state and no character-only
    /// challenge requirements (CR 4.6.8.2, CR 8.3.3).
    is_location: bool,
}

/// How one side's proposed challenge damage is settled (CR 6.5): a
/// replacement rewrite was scheduled instead of the damage, several
/// applicable applicants parked the affected player's choice, or no
/// replacement applies and the damage is dealt directly.
enum SideProposal {
    /// The settled or sole applicant's rewrite was scheduled in place of
    /// the damage.
    Rewritten,
    /// Several applicable applicants: the choice parks until the
    /// affected player answers (CR 6.5.3).
    Park,
    /// No replacement applies: the damage is dealt directly (CR 1.8.1.4).
    Deal,
}

/// Maps a payment-planning failure to its player-facing rejection: a cost
/// that cannot be paid is a rejection, not an engine failure (CR 4.1.4).
/// Unsupported capabilities stay engine errors so they fail loudly.
fn plan_failure(error: GameStateError) -> TurnError {
    match error {
        GameStateError::InvalidMove(reason) => {
            ActionRejection::new(RejectionKind::UnpayableCost { reason }).into()
        }
        GameStateError::InsufficientInkDropCounters { .. } => {
            ActionRejection::new(RejectionKind::UnpayableCost {
                reason: "not enough ready ink to pay the cost",
            })
            .into()
        }
        other => other.into(),
    }
}

/// Whether an activated ability carries an empty printed name — the grant
/// payload's reserved shape (design D9).
fn activated_name_is_empty(found: Option<&crate::expression::ability::ActivatedAbility>) -> bool {
    found.is_some_and(|activated| activated.name.as_deref().is_some_and(str::is_empty))
}

/// Whether an ability expression is a static continuous grant of `ability`.
fn grants_ability(
    expression: &crate::expression::ability::AbilityExpr,
    ability: &AbilityId,
) -> bool {
    use crate::expression::ability::{AbilityExpr, StaticModifier};
    matches!(
        expression,
        AbilityExpr::Static(static_ability)
            if matches!(
                &static_ability.modifier,
                StaticModifier::GrantAbility { ability: granted, .. } if granted == ability
            )
    )
}

impl TurnMachine {
    // ------------------------------------------------------------------
    // Shared guards
    // ------------------------------------------------------------------

    /// Verifies the machine is idle in the Main Phase and `player` acts.
    pub(super) fn ensure_actionable(
        &self,
        player: Option<PlayerId>,
    ) -> Result<(), ActionRejection> {
        if !matches!(self.stage, Stage::Main) {
            return Err(RejectionKind::TurnStructurePending.into());
        }
        if self.resolution.is_some() {
            return Err(RejectionKind::ResolutionPending.into());
        }
        let active = self.state.players.active();
        if let Some(player) = player {
            if player != active {
                return Err(RejectionKind::NotActivePlayer { player }.into());
            }
        }
        if self.state.turn.phase != TurnPhase::Main {
            return Err(RejectionKind::NotMainPhase.into());
        }
        Ok(())
    }

    /// The top card instance of an in-play object controlled by `player`.
    fn object_top_of(
        &self,
        object: ObjectInstanceId,
        player: Option<PlayerId>,
        reason: &'static str,
    ) -> Result<CardInstanceId, ActionRejection> {
        let Some(object_state) = self.state.objects.get(&object) else {
            return Err(RejectionKind::InvalidObject { object, reason }.into());
        };
        if !object_state.is_in_play() {
            return Err(RejectionKind::InvalidObject { object, reason }.into());
        }
        if let Some(player) = player {
            if object_state.controller != player {
                return Err(RejectionKind::InvalidObject { object, reason }.into());
            }
        }
        object_state
            .top_instance()
            .ok_or(ActionRejection::new(RejectionKind::InvalidObject { object, reason }))
    }

    /// The loaded definition of an in-play object.
    fn definition_of_object(
        &self,
        object: ObjectInstanceId,
    ) -> Result<CardDefinition, GameStateError> {
        self.state
            .definition_of_object(object)
            .cloned()
            .ok_or(GameStateError::UnknownObject(object))
    }

    // ------------------------------------------------------------------
    // Ink a card (CR 4.2)
    // ------------------------------------------------------------------

    pub(super) fn ink(&mut self, card: CardInstanceId) -> TurnResult {
        let player = self.state.players.active();
        self.ensure_actionable(Some(player))?;

        let definition_id = {
            let instance = self
                .state
                .instances
                .get(&card)
                .ok_or(ActionRejection::new(RejectionKind::UnknownCard { card }))?;
            let in_hand = instance
                .location
                .is_some_and(|location| location.zone == Zone::Hand && location.owner == player);
            if !in_hand {
                return Err(RejectionKind::CardNotInHand { card }.into());
            }
            instance.definition_id.clone()
        };
        let definition = self
            .state
            .definition(&definition_id)
            .ok_or_else(|| ActionRejection::new(RejectionKind::UnknownCard { card }))?;
        if !definition.inkable && !self.state.hand_card_counts_as_inkable(card, player)? {
            // CR 4.2.2: the card must be inkable, unless a continuous
            // static makes the player's hand count as inkable ("all cards
            // in your hand count as having ◉") — either the dedicated
            // whole-hand grant or the generic inkable characteristic
            // carried over a hand-zone query.
            return Err(RejectionKind::NotInkable.into());
        }
        // CR 4.2.3: the ink action is limited to once per turn. The action
        // count reads the event log, so rollback and replay stay honest.
        let used = self
            .state
            .events
            .log
            .iter()
            .filter(|event| {
                event.kind == EventKind::InkedCard
                    && event.cause == EventCause::Command
                    && event.controller == player
                    && event.turn_number == self.state.turn.number
            })
            .count();
        let allowance = usize::try_from(self.state.normal_ink_allowance(player)?)
            .map_err(|_| GameStateError::IntegerOverflow)?;
        if used >= allowance {
            return Err(RejectionKind::AlreadyInkedThisTurn.into());
        }

        let mut candidate = self.state.clone();
        candidate.move_card_in_place(card, Zone::Inkwell, player, Visibility::FaceDown, None)?;
        let origin = crate::state::ZoneLocation { zone: Zone::Hand, owner: player };
        candidate.record_event(
            EventKind::InkedCard,
            None,
            EventCause::Command,
            player,
            vec![card],
            Vec::new(),
            Some(origin),
            Some(crate::state::ZoneLocation { zone: Zone::Inkwell, owner: player }),
            None,
            None,
            None,
        )?;
        let watermark = self.watermark();
        self.state = candidate;
        self.seed_checkpoints(watermark);
        self.drive()
    }

    // ------------------------------------------------------------------
    // Play a card (CR 4.3)
    // ------------------------------------------------------------------

    pub(super) fn play_card(
        &mut self,
        card: CardInstanceId,
        option: Option<usize>,
        declaration: PlayDeclaration,
    ) -> TurnResult {
        let player = self.state.players.active();
        self.ensure_actionable(Some(player))?;

        let instance = self
            .state
            .instances
            .get(&card)
            .ok_or(ActionRejection::new(RejectionKind::UnknownCard { card }))?;
        let in_hand = instance
            .location
            .is_some_and(|location| location.zone == Zone::Hand && location.owner == player);
        if !in_hand {
            return Err(RejectionKind::CardNotInHand { card }.into());
        }
        let definition = self
            .state
            .definition(&instance.definition_id)
            .ok_or(ActionRejection::new(RejectionKind::UnknownCard { card }))?
            .clone();
        // CR 1.2.2 with CR 4.3.1: continuous play prevention is a play
        // limiter checked at declaration, superseding permission; nothing is
        // planned or paid for a prevented play.
        if self.state.play_prevention_applies(player, &definition)? {
            return Err(RejectionKind::PlayPrevented.into());
        }
        match &definition.kind {
            CardKind::Character { .. }
            | CardKind::Action { .. }
            | CardKind::Item
            | CardKind::Location { .. } => {}
        }
        // Bodyguard's entry rides on PlayCard like Shift's target: pending
        // choices resume effect cursors, while this input must stay atomic
        // with payment and the turn-action enter-play step.
        let can_enter_exerted = matches!(definition.kind, CardKind::Character { .. })
            && definition.keywords.iter().any(|keyword| keyword.kind() == KeywordKind::Bodyguard);
        if declaration.enter_exerted && !can_enter_exerted {
            return Err(RejectionKind::ExertedEntryRequiresBodyguard { card }.into());
        }

        // CR 4.3.2.2–4.3.2.4: choose one complete play option, determine
        // the total cost, and plan its payment. An option index the card
        // does not declare is a player input error, not an engine fault.
        let resolved = planner::choose_play_option(
            &self.state,
            player,
            card,
            option,
            &mut DeterministicChoices,
        )
        .map_err(|error| -> TurnError {
            match error {
                GameStateError::InvalidMove(reason) => {
                    ActionRejection::new(RejectionKind::IllegalTarget { reason }).into()
                }
                other => other.into(),
            }
        })?;
        let plan = self.plan_play(player, card, &resolved, declaration.shift_target)?;
        self.commit_play(player, card, &resolved, &plan, &definition, declaration)
    }

    /// Plans the payment for one play option (CR 4.3.2.3).
    fn plan_play(
        &self,
        player: PlayerId,
        card: CardInstanceId,
        resolved: &ResolvedPlayOption,
        shift_target: Option<ObjectInstanceId>,
    ) -> Result<planner::PaymentPlan, TurnError> {
        use crate::expression::cost::PlayOptionKind;
        let planned = match &resolved.kind {
            PlayOptionKind::Shift { .. } => {
                let Some(target) = shift_target else {
                    return Err(RejectionKind::IllegalTarget {
                        reason: "a Shift play requires a target character",
                    }
                    .into());
                };
                planner::plan_shift(&self.state, player, card, target, &mut DeterministicChoices)
            }
            PlayOptionKind::Sing => {
                planner::plan_singing(&self.state, player, card, &mut DeterministicChoices)
            }
            // Free play ignores all costs (CR 4.3.2.2) and still consumes
            // applicable payment modifiers (CR 4.3.6).
            PlayOptionKind::Free => {
                let ctx = PaymentContext::play(
                    PaymentPurpose::AlternateCost,
                    player,
                    card,
                    EventCause::Command,
                );
                planner::plan_payment(&self.state, &CostExpr::None, &ctx, &mut DeterministicChoices)
            }
            PlayOptionKind::Normal => planner::plan_card_play(
                &self.state,
                player,
                card,
                resolved,
                &mut DeterministicChoices,
            ),
        };
        planned.map_err(plan_failure)
    }

    /// Pays, enters play, and schedules the follow-up work of one play
    /// (CR 4.3.3, CR 4.3.4).
    fn commit_play(
        &mut self,
        player: PlayerId,
        card: CardInstanceId,
        resolved: &ResolvedPlayOption,
        plan: &planner::PaymentPlan,
        definition: &CardDefinition,
        declaration: PlayDeclaration,
    ) -> TurnResult {
        use crate::expression::cost::PlayOptionKind;
        let watermark = self.watermark();
        let is_action = matches!(definition.kind, CardKind::Action { .. });
        let effects = definition.effects.clone();
        // A Shift play's target was validated during planning; normal plays
        // enter play as their own object.
        let shift_target = match &resolved.kind {
            PlayOptionKind::Shift { .. } => declaration.shift_target,
            _ => None,
        };

        let mut candidate = self.state.clone();
        // CR 4.3.2.4: pay the complete total cost before the card is played.
        let purpose = plan.purpose;
        let ctx = PaymentContext::play(purpose, player, card, EventCause::Command);
        let record =
            planner::commit_payment(&mut candidate, plan, &ctx).map_err(TurnError::from)?;

        // CR 4.3.2: the card is played from the zone it changed to during
        // its own play process.
        let played_from = candidate
            .instances
            .get(&card)
            .ok_or(ActionRejection::new(RejectionKind::UnknownCard { card }))?
            .location
            .ok_or(ActionRejection::new(RejectionKind::UnknownCard { card }))?;
        if played_from.zone == Zone::Play {
            return Err(RejectionKind::IllegalTarget {
                reason: "the announced card is already in play",
            }
            .into());
        }

        // CR 4.3.3: the paid card enters play. Enter-play modifiers apply
        // during this step, before the played card is observable and before
        // its triggers queue; a Shift play inherits the covered stack's
        // state as it enters (CR 8.10).
        let source = if let Some(target) = shift_target {
            candidate.shift_card_onto_object(target, card, Visibility::FaceUp, player)?;
            Some(target)
        } else {
            let owner = played_from.owner;
            candidate.move_card_in_place(
                card,
                Zone::Play,
                owner,
                Visibility::FaceUp,
                Some(player),
            )?;
            let object_id = candidate.object_for_instance(card);
            // CR 5.1.1.11, CR 5.1.2.1: a character enters play drying; the
            // Set step of the controller's next turn ends it (CR 3.2.2.1).
            // Items enter play without drying (CR 5.1.2.2).
            if matches!(definition.kind, CardKind::Character { .. }) {
                if let Some(object_id) = object_id {
                    if let Some(object) = candidate.objects.get_mut(&object_id) {
                        object.drying = true;
                    }
                }
            }
            object_id
        };
        let printed_exerted_entry = matches!(definition.kind, CardKind::Character { .. })
            && definition.enters_play_exerted();
        if declaration.enter_exerted || printed_exerted_entry {
            // CR 8.3.2: Bodyguard's optional entry is an enter-play state,
            // not a separate exert action; a printed "enters play exerted"
            // marker is the same enter-play state on the card's own play.
            // Apply it after Shift inheritance and before PlayedCard makes
            // the completed entry observable.
            let object = source.ok_or(GameStateError::InvalidMove(
                "an exerted-entry play did not create an in-play object",
            ))?;
            candidate.set_object_ready_in_place(object, false)?;
        }
        candidate.record_played_event(
            source,
            EventCause::Command,
            player,
            vec![card],
            Some(played_from),
            Some(crate::state::ZoneLocation { zone: Zone::Play, owner: player }),
            None,
            Some(resolved.kind.clone()),
        )?;

        // CR 5.4.4.2: a committed singing payment publishes the
        // performance as a CharacterSangSong event for sing watchers.
        Self::record_sang_event(&mut candidate, &resolved.kind, &record, player, card)?;

        if is_action {
            // CR 4.3.3.2: an action's effect resolves while the card is in
            // the Play zone; the card moves to the discard after the effect
            // resolves and before the bag drains (CR 6.7.1.2). The cursor
            // flattens a root sequence, so the card's clauses resolve in
            // written order.
            self.state = candidate;
            self.stage = Stage::TurnFlow(TurnFlow::ActionResolution { card, watermark });
            let context = EffectContext {
                source,
                controller: player,
                triggering_card: Some(card),
                triggering_player: Some(player),
                generation_event: None,
                iterated_player: None,
                usage_key: None,
                proposed_event: None,
                bindings: std::collections::BTreeMap::new(),
            };
            let effect = crate::expression::effects::EffectExpr::Sequence(effects);
            let mut action_resolver =
                Resolver::for_effect_with_watermark(effect, context, watermark);
            // The machine schedules the post-resolution checkpoints itself,
            // after the action moves to the discard.
            action_resolver.set_schedules_check(false);
            self.resolution = Some(action_resolver);
            return self.drive();
        }

        self.state = candidate;
        self.seed_checkpoints(watermark);
        self.drive()
    }

    // ------------------------------------------------------------------
    // Use an activated ability (CR 4.4)
    // ------------------------------------------------------------------

    pub(super) fn activate_ability(
        &mut self,
        object: ObjectInstanceId,
        ability: AbilityId,
    ) -> TurnResult {
        let player = self.state.players.active();
        self.ensure_actionable(Some(player))?;
        self.object_top_of(object, Some(player), "not an object you control in play")?;

        let definition = self.definition_of_object(object)?;
        let found = definition.abilities.iter().find_map(|expression| match expression {
            crate::expression::ability::AbilityExpr::Activated(activated)
                if activated.id == ability
                    || activated
                        .name
                        .as_deref()
                        .and_then(|name| AbilityId::from_name(name).ok())
                        .is_some_and(|derived| derived == ability) =>
            {
                Some(activated.clone())
            }
            _ => None,
        });
        // Design D9: an empty printed name keeps an ability off the
        // printed-ability surface. When the same definition also carries a
        // static grant referencing the ability, the empty-named ability is
        // that grant's payload and is legal exactly when an active static
        // grant covers this object — cogsworth's quoted "{E} — Gain 1
        // lore." is the shape. An empty-named ability no grant on the
        // definition references is an unnamed printed ability of the card
        // itself — sword-in-the-stone's "{E}, 2 {I}: ..." — and activates
        // directly like any named one. Name emptiness alone cannot tell
        // the two apart; the definition's own grant is the typed marker.
        let is_grant_payload = activated_name_is_empty(found.as_deref())
            && definition.abilities.iter().any(|expression| grants_ability(expression, &ability));
        let activated = match found {
            Some(_) if is_grant_payload => {
                match self.state.statically_granted_activated_ability(object, &ability)? {
                    Some(granted) => granted,
                    None => return Err(RejectionKind::AbilityUnknown { ability }.into()),
                }
            }
            Some(activated) => *activated,
            None => match self.state.statically_granted_activated_ability(object, &ability)? {
                Some(granted) => granted,
                None => return Err(RejectionKind::AbilityUnknown { ability }.into()),
            },
        };

        // CR 4.4.2.1: only dry characters exert for activated abilities.
        // The ability instance backs the usage receipt and is created on
        // the candidate, so a rejected activation leaves no instance.
        let mut candidate = self.state.clone();
        let instance_id = candidate.ability_instance_for(object, ability.clone(), player)?;
        if activated.usage_policy == UsagePolicy::OncePerTurn
            && candidate.usage_used_this_turn(crate::state::UsageKey::Ability(instance_id))
        {
            return Err(RejectionKind::AbilityAlreadyUsed.into());
        }

        let ctx = PaymentContext::for_effect(
            PaymentPurpose::ActivateAbility,
            player,
            Some(object),
            EventCause::Command,
        )
        .with_eligibility(planner::ExertEligibility::ReadyAndDry);
        // Planning is pure: an unpayable cost is rejected before any part
        // of the ability applies (CR 4.4.3.4, CR 4.1.4).
        let plan =
            planner::plan_payment(&self.state, &activated.cost, &ctx, &mut DeterministicChoices)
                .map_err(plan_failure)?;

        let watermark = self.watermark();
        let usage_key = crate::state::UsageKey::Ability(instance_id);
        planner::commit_payment(&mut candidate, &plan, &ctx)?;
        self.state = candidate;

        // Named payments become effect bindings: a `DiscardBound` or
        // `BanishBound` cost part records the cards it paid — with their
        // last-known characteristics (CR 6.7.7) — under its binding name, so
        // the ability's effect reads "the discarded character" or "that
        // character" through `PaidWith` (CR 1.5.4's named payments).
        let mut bindings = std::collections::BTreeMap::new();
        for (name, paid) in plan.payment_bindings {
            bindings.insert(
                name,
                crate::state::Binding::PaidCards {
                    cards: paid.cards.into_iter().collect(),
                    last_known: paid.last_known,
                },
            );
        }
        let context = EffectContext {
            source: Some(object),
            controller: player,
            triggering_card: None,
            triggering_player: Some(player),
            generation_event: None,
            iterated_player: None,
            usage_key: Some(usage_key),
            proposed_event: None,
            bindings,
        };
        let mut resolver =
            Resolver::for_effect_with_watermark(activated.effect.clone(), context, watermark);
        resolver.set_usage_completion(usage_key, activated.usage_policy);
        self.resolution = Some(resolver);
        self.drive()
    }

    // ------------------------------------------------------------------
    // Quest (CR 4.5)
    // ------------------------------------------------------------------

    fn quest_prevention_applies(&self, object: ObjectInstanceId) -> Result<bool, TurnError> {
        // CR 4.5.1.2 with CR 1.2.2: continuous statics and generated rule
        // modifiers are quest limiters checked at declaration, superseding
        // permission.
        Ok(self.state.prevention_applies(object, crate::expression::ability::Permission::Quest)?
            || self
                .state
                .rule_modifier_prevents(object, crate::expression::ability::Permission::Quest)?)
    }

    pub(super) fn quest(&mut self, object: ObjectInstanceId) -> TurnResult {
        let player = self.state.players.active();
        self.ensure_actionable(Some(player))?;
        let top =
            self.object_top_of(object, Some(player), "not a character you control in play")?;
        let definition = self.definition_of_object(object)?;
        if !matches!(definition.kind, CardKind::Character { .. }) {
            return Err(RejectionKind::IllegalTarget { reason: "only characters can quest" }.into());
        }
        if !self.state.objects.get(&object).is_some_and(|object| object.ready) {
            return Err(
                RejectionKind::CharacterNotAvailable { reason: "character is exerted" }.into()
            );
        }
        if self.state.objects.get(&object).is_some_and(|object| object.drying) {
            return Err(
                RejectionKind::CharacterNotAvailable { reason: "character is drying" }.into()
            );
        }
        if self.quest_prevention_applies(object)? {
            return Err(RejectionKind::CharacterNotAvailable {
                reason: "a prevention effect keeps this character from questing",
            }
            .into());
        }
        // CR 8.7.2: a Reckless character can't quest.
        if self.state.has_keyword(object, KeywordKind::Reckless)? {
            return Err(RejectionKind::CharacterNotAvailable {
                reason: "a Reckless character cannot quest",
            }
            .into());
        }

        let mut candidate = self.state.clone();
        // CR 4.5.1.3: exert the questing character.
        candidate.set_object_ready_in_place(object, false)?;
        candidate.record_event(
            EventKind::ObjectExerted,
            Some(object),
            EventCause::Command,
            player,
            vec![top],
            Vec::new(),
            None,
            None,
            None,
            None,
            None,
        )?;
        // CR 4.5.1.4: gain lore equal to the character's Lore value; a
        // negative value gains nothing (CR 4.5.3.1).
        let lore = candidate
            .effective_characteristic(object, crate::expression::values::Characteristic::Lore)?;
        if lore > 0 {
            candidate.gain_lore(player, u32::try_from(lore).unwrap_or(u32::MAX))?;
            candidate.record_event(
                EventKind::LoreGained,
                Some(object),
                EventCause::Command,
                player,
                vec![top],
                vec![player],
                None,
                None,
                None,
                None,
                None,
            )?;
        }
        // Questing completes with the lore gained; quest triggers queue at
        // the following game-state check and resolve through the bag, so
        // lore is gained before quest triggers resolve (CR 4.5.2).
        candidate.record_event(
            EventKind::CharacterQuested,
            Some(object),
            EventCause::Command,
            player,
            vec![top],
            vec![player],
            None,
            None,
            None,
            None,
            None,
        )?;

        // CR 8.13.1: Support is a triggered ability that fires whenever
        // this character quests. The synthesized floating trigger carries
        // it and resolves through the bag with the quest's other triggers.
        // A still-live carrier from an earlier quest this turn (the
        // character was readied by an effect) would match the new quest
        // event again, so replace it: each quest queues exactly one
        // Support trigger.
        if candidate.has_keyword(object, KeywordKind::Support)? {
            candidate.durations.generated.retain(|_, effect| {
                !(effect.source == Some(object)
                    && effect.trigger.as_ref().is_some_and(is_support_trigger))
            });
            let support =
                crate::expression::keyword::support_triggered_ability().map_err(|_| {
                    GameStateError::UnsupportedValue("the Support ability binding is invalid")
                })?;
            candidate.create_generated_effect(
                Some(object),
                player,
                Duration::ThisTurn,
                Some(support),
                None,
            )?;
        }

        let watermark = self.watermark();
        self.state = candidate;
        self.seed_checkpoints(watermark);
        self.drive()
    }

    // ------------------------------------------------------------------
    // Move a character (CR 4.7)
    // ------------------------------------------------------------------

    /// Moves one of `player`'s characters to one of their locations (CR
    /// 4.7.1–4.7.5). Choosing the character's current location is a legal
    /// no-op that pays nothing (CR 4.7.2); otherwise the location's move cost
    /// is determined, paid in full, and the character moves.
    pub(super) fn move_character_to_location(
        &mut self,
        character: ObjectInstanceId,
        location: ObjectInstanceId,
    ) -> TurnResult {
        let player = self.state.players.active();
        self.ensure_actionable(Some(player))?;

        // CR 4.7.1: only the active player's characters move, and only to
        // their locations.
        let character_top =
            self.object_top_of(character, Some(player), "not a character you control in play")?;
        let location_top =
            self.object_top_of(location, Some(player), "not a location you control in play")?;
        let character_definition = self.definition_of_object(character)?;
        if !matches!(character_definition.kind, CardKind::Character { .. }) {
            return Err(RejectionKind::InvalidObject {
                object: character,
                reason: "only characters can move",
            }
            .into());
        }
        let location_definition = self.definition_of_object(location)?;
        let CardKind::Location { move_cost, .. } = &location_definition.kind else {
            return Err(RejectionKind::InvalidObject {
                object: location,
                reason: "characters move to locations only",
            }
            .into());
        };

        // CR 4.7.2: moving to the location the character is already at does
        // nothing; no cost is paid and no event is recorded.
        if self.state.objects.get(&character).and_then(|object| object.at_location)
            == Some(location)
        {
            return Ok(TurnOutcome::AwaitingAction);
        }

        let mut candidate = self.state.clone();

        // CR 4.7.3.2–4.7.3.4: determine the total move cost from the
        // location's move cost plus payment modifiers, then pay it in full.
        let ctx = PaymentContext::card_cost(
            PaymentPurpose::TurnAction,
            player,
            location_top,
            Some(location),
            EventCause::Command,
        );
        let cost = CostExpr::Ink(crate::expression::values::ValueExpr::Fixed(*move_cost));
        let plan = planner::plan_payment(&self.state, &cost, &ctx, &mut DeterministicChoices)
            .map_err(plan_failure)?;
        planner::commit_payment(&mut candidate, &plan, &ctx).map_err(TurnError::from)?;

        // CR 4.7.4: the character moves to the location.
        candidate.set_character_location(character, location)?;
        candidate.record_location_move_event(
            character,
            location,
            EventCause::Command,
            player,
            character_top,
            location_top,
            None,
        )?;

        self.state = candidate;
        let watermark = self.watermark();
        self.seed_checkpoints(watermark);
        self.drive()
    }

    // ------------------------------------------------------------------
    // Challenge (CR 4.6)
    // ------------------------------------------------------------------

    /// Validates the challenged target (CR 4.6.4.2): an exerted opposing
    /// character, or an opposing location, which can be challenged at any
    /// time and is never ready or exerted (CR 4.6.8). Returns the target's
    /// top card, controller, and whether the defender is a location (which
    /// gates the character-only requirements below).
    fn validate_defender(
        &self,
        player: PlayerId,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
    ) -> Result<ValidatedDefender, ActionRejection> {
        let defender_top = self.object_top_of(defender, None, "not an opposing object in play")?;
        let Some(object) = self.state.objects.get(&defender) else {
            return Err(ActionRejection::new(RejectionKind::InvalidObject {
                object: defender,
                reason: "not an opposing object in play",
            }));
        };
        if object.controller == player {
            return Err(RejectionKind::IllegalTarget {
                reason: "the challenged character must be an opposing character",
            }
            .into());
        }
        let definition = self.definition_of_object(defender).map_err(|_| {
            ActionRejection::new(RejectionKind::InvalidObject {
                object: defender,
                reason: "not an opposing object in play",
            })
        })?;
        let location_defender = matches!(definition.kind, CardKind::Location { .. });
        if !location_defender && !matches!(definition.kind, CardKind::Character { .. }) {
            return Err(RejectionKind::IllegalTarget {
                reason: "only characters and locations can be challenged",
            }
            .into());
        }
        // CR 4.6.4.2 with the challenger's permission grants: a
        // challenge-ready-characters grant waives the exerted-defender
        // requirement for this challenger while it is active. Locations are
        // never ready or exerted and can be challenged at any time (CR
        // 4.6.8.2), so the requirement does not apply to them.
        if !location_defender {
            let may_challenge_ready = self
                .state
                .permission_grant_active(
                    challenger,
                    crate::expression::ability::PermissionGrant::ChallengeReadyCharacters,
                )
                .map_err(|error| {
                    ActionRejection::new(RejectionKind::InvalidObject {
                        object: challenger,
                        reason: match error {
                            GameStateError::UnsupportedValue(reason) => reason,
                            _ => "permission grant could not be evaluated",
                        },
                    })
                })?;
            if object.ready && !may_challenge_ready {
                return Err(RejectionKind::IllegalTarget {
                    reason: "the challenged character must be exerted",
                }
                .into());
            }
        }
        Ok(ValidatedDefender {
            top: defender_top,
            controller: object.controller,
            is_location: location_defender,
        })
    }

    /// Whether the challenged player controls a legal Bodyguard target other
    /// than `defender` for this challenge (CR 8.3.3): an exerted opposing
    /// character whose Evasive limiter this challenger satisfies.
    fn other_bodyguard_available(
        &self,
        player: PlayerId,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
    ) -> Result<bool, TurnError> {
        // A challenge-ready grant makes ready characters legal targets, so
        // a ready Bodyguard satisfies the limiter under the same waiver.
        let may_challenge_ready = self
            .state
            .permission_grant_active(
                challenger,
                crate::expression::ability::PermissionGrant::ChallengeReadyCharacters,
            )
            .map_err(TurnError::from)?;
        let Some(defender_object) = self.state.objects.get(&defender) else {
            return Ok(false);
        };
        let challenged_player = defender_object.controller;
        for (&object_id, object) in &self.state.objects {
            if object_id == defender
                || object.controller != challenged_player
                || object.controller == player
                || !object.is_in_play()
                || (object.ready && !may_challenge_ready)
            {
                continue;
            }
            // Only characters can be challenged, so a keyword on any other
            // kind is not a legal target and cannot satisfy the limiter
            // (CR 4.6.1, CR 4.6.4.2).
            let Some(definition) = self.state.definition_of_object(object_id) else { continue };
            if !matches!(definition.kind, CardKind::Character { .. }) {
                continue;
            }
            if !self.state.has_keyword(object_id, KeywordKind::Bodyguard)? {
                continue;
            }
            if self.state.has_keyword(object_id, KeywordKind::Evasive)?
                && !self.state.has_keyword(challenger, KeywordKind::Evasive)?
            {
                continue;
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// The first ready Reckless character of `player` that can legally
    /// challenge right now, if any (CR 8.7.3). The probe must apply exactly
    /// the legality the challenge command applies — including the drying
    /// restriction (CR 8.9.1), generated prevention (CR 4.6.4.3), the
    /// Evasive limiter (CR 8.6.1), and the Bodyguard limiter (CR 8.3.3) —
    /// because a character that cannot challenge cannot block the end of
    /// the turn either.
    pub(super) fn ready_reckless_with_target(
        &self,
        player: PlayerId,
    ) -> Result<Option<ObjectInstanceId>, TurnError> {
        let mut candidates: Vec<ObjectInstanceId> = self
            .state
            .objects
            .iter()
            .filter(|(_, object)| {
                object.controller == player && object.is_in_play() && object.ready
            })
            .map(|(&object_id, _)| object_id)
            .collect();
        // The rejection names one character, so the choice must not depend
        // on map iteration order.
        candidates.sort_unstable();
        for object_id in candidates {
            if !self.state.has_keyword(object_id, KeywordKind::Reckless)? {
                continue;
            }
            // CR 8.9.1 with CR 4.6.4.1: a drying challenger without Rush
            // cannot challenge, so it cannot satisfy the requirement.
            if self.state.objects.get(&object_id).is_some_and(|object| object.drying)
                && !self.state.has_keyword(object_id, KeywordKind::Rush)?
            {
                continue;
            }
            // CR 4.6.4.3 with CR 1.2.2: generated challenge prevention is
            // checked at declaration, so it also lifts the requirement.
            if self.state.rule_modifier_prevents(
                object_id,
                crate::expression::ability::Permission::Challenge,
            )? {
                continue;
            }
            if self.can_challenge_an_opposing_character(object_id)? {
                return Ok(Some(object_id));
            }
        }
        Ok(None)
    }

    /// Whether `challenger` has a legal opposing character to challenge
    /// (CR 4.6.4.2): an exerted opposing character satisfying the Evasive
    /// limiter (CR 8.6.1), relational challenge prevention (CR 4.6.4.3),
    /// and the Bodyguard limiter (CR 8.3.3) — the same checks the challenge
    /// command applies to a chosen pair.
    fn can_challenge_an_opposing_character(
        &self,
        challenger: ObjectInstanceId,
    ) -> Result<bool, TurnError> {
        let Some(challenger_object) = self.state.objects.get(&challenger) else {
            return Ok(false);
        };
        let challenging_player = challenger_object.controller;
        let mut defenders: Vec<ObjectInstanceId> = self
            .state
            .objects
            .iter()
            .filter(|(_, object)| {
                object.controller != challenging_player && object.is_in_play() && !object.ready
            })
            .map(|(&object_id, _)| object_id)
            .collect();
        defenders.sort_unstable();
        for object_id in defenders {
            let Some(definition) = self.state.definition_of_object(object_id) else { continue };
            if !matches!(definition.kind, CardKind::Character { .. }) {
                continue;
            }
            if self.state.has_keyword(object_id, KeywordKind::Evasive)?
                && !self.state.has_keyword(challenger, KeywordKind::Evasive)?
            {
                continue;
            }
            if self.state.relational_challenge_prevention_applies(challenger, object_id)? {
                continue;
            }
            if !self.state.has_keyword(object_id, KeywordKind::Bodyguard)?
                && self.other_bodyguard_available(challenging_player, challenger, object_id)?
            {
                continue;
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn validate_challenger(
        &self,
        player: PlayerId,
        challenger: ObjectInstanceId,
    ) -> Result<CardInstanceId, TurnError> {
        let top =
            self.object_top_of(challenger, Some(player), "not a character you control in play")?;
        let definition = self.definition_of_object(challenger)?;
        if !matches!(definition.kind, CardKind::Character { .. }) {
            return Err(
                RejectionKind::IllegalTarget { reason: "only characters can challenge" }.into()
            );
        }
        let Some(object) = self.state.objects.get(&challenger) else {
            return Err(RejectionKind::InvalidObject {
                object: challenger,
                reason: "not a character you control in play",
            }
            .into());
        };
        if !object.ready {
            return Err(
                RejectionKind::CharacterNotAvailable { reason: "challenger is exerted" }.into()
            );
        }
        // CR 8.9.1: Rush challenges as though the character were in play at
        // the beginning of the turn, overriding the drying restriction;
        // every other legality requirement still applies (CR 4.6.4.1).
        if object.drying && !self.state.has_keyword(challenger, KeywordKind::Rush)? {
            return Err(
                RejectionKind::CharacterNotAvailable { reason: "challenger is drying" }.into()
            );
        }
        // CR 4.6.4.3 with CR 1.2.2: generated challenge prevention is a
        // limiter checked at declaration and supersedes permission.
        if self
            .state
            .rule_modifier_prevents(challenger, crate::expression::ability::Permission::Challenge)?
        {
            return Err(RejectionKind::CharacterNotAvailable {
                reason: "a prevention effect keeps this character from challenging",
            }
            .into());
        }
        Ok(top)
    }

    pub(super) fn challenge(
        &mut self,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
    ) -> TurnResult {
        let player = self.state.players.active();
        self.ensure_actionable(Some(player))?;
        if challenger == defender {
            return Err(RejectionKind::IllegalTarget {
                reason: "a character cannot challenge itself",
            }
            .into());
        }
        let challenger_top = self.validate_challenger(player, challenger)?;
        let validated_defender = self.validate_defender(player, challenger, defender)?;
        let defender_top = validated_defender.top;
        let defender_controller = validated_defender.controller;
        let location_defender = validated_defender.is_location;
        if self.state.relational_challenge_prevention_applies(challenger, defender)? {
            return Err(RejectionKind::IllegalTarget {
                reason: "a prevention effect keeps this character from challenging that target",
            }
            .into());
        }

        // CR 8.6.1: an Evasive character can't be challenged except by a
        // character with Evasive.
        if self.state.has_keyword(defender, KeywordKind::Evasive)?
            && !self.state.has_keyword(challenger, KeywordKind::Evasive)?
        {
            return Err(RejectionKind::IllegalTarget {
                reason: "only characters with Evasive can challenge an Evasive character",
            }
            .into());
        }
        // CR 8.3.3: the challenger must choose a Bodyguard character of the
        // challenged player if one is able to be challenged. The limiter
        // applies only when a character is being challenged (CR 8.3.3 names
        // characters), so challenging a location never triggers it.
        if !location_defender
            && !self.state.has_keyword(defender, KeywordKind::Bodyguard)?
            && self.other_bodyguard_available(player, challenger, defender)?
        {
            return Err(RejectionKind::IllegalTarget {
                reason: "a Bodyguard character must be challenged if able",
            }
            .into());
        }

        let mut candidate = self.state.clone();
        // CR 4.6.4-4.6.7: the challenge window opens at the declaration, so
        // "while being challenged" conditions hold for the declaration
        // triggers, the damage step, and everything between.
        candidate.challenge = Some(crate::state::game::ActiveChallenge { challenger, defender });
        // "Was challenged this turn" wordings read the defender set, which
        // the turn boundary clears.
        candidate.challenged_this_turn.insert(defender);
        // CR 4.6.4.4: the challenging player exerts the challenging
        // character.
        candidate.set_object_ready_in_place(challenger, false)?;
        candidate.record_event(
            EventKind::ObjectExerted,
            Some(challenger),
            EventCause::Command,
            player,
            vec![challenger_top],
            Vec::new(),
            None,
            None,
            None,
            None,
            None,
        )?;
        // CR 4.6.4.5: the challenge occurs. Declaration triggers queue at
        // the following game-state check and resolve from the bag before
        // the damage step (CR 4.6.5).
        candidate.record_event(
            EventKind::ChallengeDeclared,
            Some(challenger),
            EventCause::Command,
            player,
            vec![challenger_top, defender_top],
            vec![player, defender_controller],
            None,
            None,
            None,
            None,
            None,
        )?;

        let watermark = self.watermark();
        self.state = candidate;
        self.stage = Stage::TurnFlow(TurnFlow::Challenge {
            challenger,
            defender,
            step: ChallengeStep::DeclarationBag,
            pending_rewrites: Vec::new(),
            damage_watermark: 0,
        });
        self.seed_checkpoints(watermark);
        self.drive()
    }

    /// Records the [`EventKind::CharacterSangSong`] performance event when
    /// a play committed a singing payment (CR 5.4.4.2): the singer is the
    /// object the payment exerted, and the song is the event's subject. A
    /// non-singing play does nothing.
    fn record_sang_event(
        state: &mut GameState,
        play_option: &crate::expression::cost::PlayOptionKind,
        record: &planner::PaymentRecord,
        player: PlayerId,
        song: CardInstanceId,
    ) -> Result<(), GameStateError> {
        if !matches!(play_option, crate::expression::cost::PlayOptionKind::Sing) {
            return Ok(());
        }
        // The singer is the object the singing payment exerted as its
        // alternate cost.
        let singer = record.exerted_objects.first().copied();
        state.record_event(
            EventKind::CharacterSangSong,
            singer,
            EventCause::Command,
            player,
            vec![song],
            Vec::new(),
            None,
            None,
            None,
            None,
            None,
        )?;
        Ok(())
    }

    /// Records one challenge-damage event when `dealt` is positive — the
    /// dealt amount gates the event, not the placed one: a deal fully
    /// reduced by Resist is still a deal (CR 8.8.2's example), so the
    /// trigger substrate sees it.
    fn record_challenge_deal_event(
        state: &mut GameState,
        attacker: ObjectInstanceId,
        victim: ObjectInstanceId,
        dealt: u32,
        victim_role: crate::state::events::ChallengeRole,
    ) -> Result<(), GameStateError> {
        if dealt == 0 {
            return Ok(());
        }
        let victim_top = state.objects.get(&victim).and_then(Object::top_instance);
        let controller = state
            .objects
            .get(&attacker)
            .map_or_else(|| state.players.active(), |object| object.controller);
        // The event carries the pre-Resist dealt amount (CR 1.9) so a
        // "the same amount of damage" trigger reads the deal, not the
        // post-Resist counters placed, and the banisher/victim-role mark
        // (CR 4.6.6) so a "deals damage to another character in a
        // challenge" trigger can attribute the deal.
        state.record_event_with_amount_and_challenge(
            EventKind::DamageDealt,
            Some(attacker),
            EventCause::Command,
            controller,
            victim_top.into_iter().collect(),
            Vec::new(),
            None,
            None,
            None,
            None,
            None,
            Some(crate::state::events::ChallengeDamageMark { banisher: attacker, victim_role }),
            Some(dealt),
        )?;
        Ok(())
    }

    /// Runs one challenge step after its checkpoint completed
    /// (CR 4.6.6, CR 4.6.7, CR 4.6.9).
    #[allow(clippy::too_many_lines)]
    pub(super) fn challenge_step(
        &mut self,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
        step: ChallengeStep,
        pending_rewrites: &mut Vec<PendingChallengeRewrite>,
        damage_watermark: &mut usize,
    ) -> Result<Option<ChallengeStep>, TurnError> {
        match step {
            ChallengeStep::DeclarationBag => Ok(Some(ChallengeStep::Damage)),
            ChallengeStep::Damage => {
                // CR 4.6.9: a removed participant ends the challenge before
                // the damage step; remaining bag work resolves first.
                let challenger_gone =
                    !self.state.objects.get(&challenger).is_some_and(Object::is_in_play);
                let defender_gone =
                    !self.state.objects.get(&defender).is_some_and(Object::is_in_play);
                if challenger_gone || defender_gone {
                    let watermark = self.watermark();
                    self.seed_checkpoints(watermark);
                    return Ok(Some(ChallengeStep::End));
                }
                // CR 4.6.6.3: the post-damage check scans from before the
                // damage events so the check sees them exactly once.
                *damage_watermark = self.watermark();
                let parked =
                    self.propose_challenge_damage(challenger, defender, pending_rewrites)?;
                if parked {
                    // A replacement choice is parked (CR 6.5.3): the stage
                    // stays at Damage so the proposal re-runs once the
                    // affected player answers.
                    Ok(Some(ChallengeStep::Damage))
                } else if pending_rewrites.is_empty() {
                    self.seed_checkpoints(*damage_watermark);
                    Ok(Some(ChallengeStep::End))
                } else {
                    Ok(Some(ChallengeStep::DamageRewrites))
                }
            }
            ChallengeStep::DamageRewrites => {
                // Drain one scheduled rewrite per pass: the rewrite runs as
                // the machine's resolution with the proposed event's facts
                // in scope, and this step re-enters when it completes.
                if let Some(rewrite) = pending_rewrites.first().cloned() {
                    pending_rewrites.remove(0);
                    let context = EffectContext {
                        source: rewrite.source,
                        controller: rewrite.controller,
                        triggering_card: None,
                        triggering_player: None,
                        generation_event: None,
                        iterated_player: None,
                        usage_key: None,
                        proposed_event: Some(rewrite.facts),
                        bindings: std::collections::BTreeMap::new(),
                    };
                    let mut resolver = Resolver::for_effect_with_watermark(
                        rewrite.effect,
                        context,
                        self.watermark(),
                    );
                    // The post-damage checkpoint scans from before the
                    // damage step, so the rewrite must not schedule its own
                    // scan: its committed events would queue twice.
                    resolver.set_schedules_check(false);
                    self.resolution = Some(resolver);
                    Ok(Some(ChallengeStep::DamageRewrites))
                } else {
                    // CR 4.6.6.3: the check and bag drain after all damage
                    // (direct and rewritten) has been applied, scanning
                    // every event of the damage step exactly once.
                    self.seed_checkpoints(*damage_watermark);
                    Ok(Some(ChallengeStep::End))
                }
            }
            ChallengeStep::End => {
                // CR 4.6.7: the challenge ends; "while challenging" and
                // "while being challenged" conditions stop applying.
                self.state.challenge = None;
                Ok(None)
            }
        }
    }

    /// Computes both sides' challenge damage and proposes each deal as an
    /// event (CR 6.5): the affected player chooses among several applicable
    /// applicants for one side's damage (CR 6.5.3), a single applicable
    /// replacement's rewrite is scheduled instead of the damage, and a side
    /// with no replacement applies directly with its challenge-damage mark
    /// (CR 1.8.1.4). The proposed amount is the pre-Resist dealt amount —
    /// the same reading as the clause-shaped proposal path, where the
    /// proposed amount is the clause's amount and Resist reduces at
    /// application. When a choice is parked nothing commits: the whole
    /// proposal re-runs once the affected player answers, so a side's
    /// damage can never be committed twice (CR 4.6.6.2).
    ///
    /// Returns whether a replacement choice is parked and unanswered.
    fn propose_challenge_damage(
        &mut self,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
        pending_rewrites: &mut Vec<PendingChallengeRewrite>,
    ) -> Result<bool, TurnError> {
        let (challenger_dealt, defender_dealt, challenger_damage, defender_damage) =
            self.challenge_damage_amounts(challenger, defender)?;

        let mut candidate = self.state.clone();
        // CR 4.6.6.2: the damage is simultaneous, so both proposals read
        // the pre-damage state — neither side's placed damage may make the
        // other side's applicability see a changed board mid-application.
        let proposal_state = self.state.clone();
        let mut parked = false;
        let mut deferred: Vec<PendingChallengeRewrite> = Vec::new();
        for (attacker, victim, dealt, placed, victim_role) in [
            (
                challenger,
                defender,
                challenger_dealt,
                challenger_damage,
                crate::state::events::ChallengeRole::Defender,
            ),
            (
                defender,
                challenger,
                defender_dealt,
                defender_damage,
                crate::state::events::ChallengeRole::Challenger,
            ),
        ] {
            if dealt == 0 {
                continue;
            }
            // CR 1.2.2: ChallengeDamage prevention supersedes permission.
            // If the victim has ChallengeDamage prevention, skip dealing
            // damage entirely (no mark, no event).
            if self.state.prevention_applies(
                victim,
                crate::expression::ability::Permission::ChallengeDamage,
            )? {
                continue;
            }
            let facts = crate::state::ProposedEventFacts {
                kind: EventKind::DamageDealt,
                victims: vec![victim],
                amount: Some(i64::from(dealt)),
                challenge: Some(crate::state::ProposedEventChallenge { challenger, defender }),
            };
            match self.side_proposal(victim, facts, &proposal_state, &mut deferred)? {
                SideProposal::Rewritten => {}
                SideProposal::Park => parked = true,
                SideProposal::Deal => {
                    if placed > 0 {
                        if let Some(victim_object) = candidate.objects.get_mut(&victim) {
                            // CR 4.6.6.2: all damage is dealt simultaneously.
                            // The victim carries a mark of the challenge
                            // damage so the following game state check can
                            // attribute a banishment to the challenge
                            // (CR 1.8.1.4).
                            victim_object.damage = victim_object.damage.saturating_add(placed);
                            victim_object.challenge_damage =
                                Some(crate::state::events::ChallengeDamageMark {
                                    banisher: attacker,
                                    victim_role,
                                });
                        }
                    }
                    Self::record_challenge_deal_event(
                        &mut candidate,
                        attacker,
                        victim,
                        dealt,
                        victim_role,
                    )?;
                }
            }
        }
        if parked {
            // Nothing commits while a choice is unanswered: the proposal
            // re-runs after the answer, and a partial commit would place
            // the other side's damage twice (CR 4.6.6.2).
            return Ok(true);
        }
        pending_rewrites.extend(deferred);
        self.state = candidate;
        // Every settled entry was consumed by the proposal above.
        self.challenge_replacements.clear();
        Ok(false)
    }

    /// Each side's dealt and placed challenge damage: `(challenger_dealt,
    /// defender_dealt, challenger_damage, defender_damage)`, negative
    /// strength counting as zero.
    ///
    /// CR 4.6.6.1: calculate each character's damage. CR 8.5.1: the
    /// challenging character gains its Challenger bonus while challenging;
    /// the challenged character never does (CR 8.5.2). The bonus is
    /// computed only here, so it ends with the challenge (CR 4.6.7). CR
    /// 8.8.1: the victim's total effective Resist reduces the damage dealt
    /// to it before the counters are placed (CR 1.9.4.2, CR 4.6.6.1),
    /// floored at zero; reduced to zero means no damage (CR 8.8.2). The
    /// pre-Resist amounts stay the dealt amounts: a deal fully reduced by
    /// Resist still counts as dealing damage (CR 8.8.2's example), so its
    /// event fires even though no counters are placed.
    fn challenge_damage_amounts(
        &self,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
    ) -> Result<(u32, u32, u32, u32), TurnError> {
        let challenger_dealt = {
            let strength = self
                .state
                .effective_characteristic(
                    challenger,
                    crate::expression::values::Characteristic::Strength,
                )?
                .saturating_add(self.state.challenger_bonus(challenger)?);
            u32::try_from(strength.max(0)).unwrap_or(u32::MAX)
        };
        let strength_of = |state: &GameState, object| {
            state
                .effective_characteristic(
                    object,
                    crate::expression::values::Characteristic::Strength,
                )
                .map(|strength| u32::try_from(strength.max(0)).unwrap_or(u32::MAX))
        };
        let defender_dealt = strength_of(&self.state, defender)?;
        let resist_of = |state: &GameState, object: ObjectInstanceId| {
            state
                .resist_total(object)
                .map(|resist| u32::try_from(resist.max(0)).unwrap_or(u32::MAX))
        };
        let challenger_damage = challenger_dealt.saturating_sub(resist_of(&self.state, defender)?);
        let defender_damage = defender_dealt.saturating_sub(resist_of(&self.state, challenger)?);
        Ok((challenger_dealt, defender_dealt, challenger_damage, defender_damage))
    }

    /// Decides how one side's proposed damage is settled (CR 6.5): a
    /// settled choice's rewrite or a single applicant's rewrite is
    /// scheduled in `deferred`, several applicants park a choice, or the
    /// damage is dealt directly.
    fn side_proposal(
        &mut self,
        victim: ObjectInstanceId,
        facts: crate::state::ProposedEventFacts,
        proposal_state: &GameState,
        deferred: &mut Vec<PendingChallengeRewrite>,
    ) -> Result<SideProposal, TurnError> {
        // A settled choice consumes the answer for this side: the
        // chosen instance rewrites the deal (CR 6.5.3).
        let settled = self
            .challenge_replacements
            .iter()
            .find(|entry| entry.victim == victim)
            .and_then(|entry| entry.chosen);
        if let Some(chosen) = settled {
            let replacement = proposal_state.durations.replacements.get(&chosen).ok_or(
                ResolutionError::Unsupported("the chosen challenge replacement no longer exists"),
            )?;
            deferred.push(PendingChallengeRewrite {
                effect: replacement.effect.clone(),
                source: replacement.source,
                controller: replacement.controller,
                facts,
            });
            return Ok(SideProposal::Rewritten);
        }
        let applicable = Self::applicable_challenge_replacements(proposal_state, victim, &facts)?;
        if applicable.len() > 1 {
            // Several applicable applicants: the affected player — the
            // victim's controller (CR 6.5.7) — chooses which rewrites
            // the deal (CR 6.5.3). No default first pick: the choice
            // parks until the answer arrives.
            let chooser = self
                .state
                .objects
                .get(&victim)
                .map(|object| object.controller)
                .ok_or(GameStateError::UnknownObject(victim))?;
            match self.challenge_replacements.iter().position(|entry| entry.victim == victim) {
                Some(position) => {
                    // The side parked before and is still unanswered;
                    // the applicants are unchanged.
                    self.challenge_replacements[position].options = applicable;
                }
                None => self.challenge_replacements.push(ChallengeReplacementChoice {
                    victim,
                    chooser,
                    options: applicable,
                    chosen: None,
                }),
            }
            return Ok(SideProposal::Park);
        }
        if let Some(replacement_id) = applicable.first() {
            let replacement = &proposal_state.durations.replacements[replacement_id];
            deferred.push(PendingChallengeRewrite {
                effect: replacement.effect.clone(),
                source: replacement.source,
                controller: replacement.controller,
                facts,
            });
            return Ok(SideProposal::Rewritten);
        }
        Ok(SideProposal::Deal)
    }

    /// All replacements whose `applies_to` holds for the proposed challenge
    /// damage, in presentation order: the victim's own replacement first (a
    /// self-shield outranks a bystander's redirect), then identifier order
    /// (CR 6.5.2). Several applicants mean the affected player chooses
    /// (CR 6.5.3); a single applicant applies without a choice.
    fn applicable_challenge_replacements(
        state: &GameState,
        victim: ObjectInstanceId,
        facts: &crate::state::ProposedEventFacts,
    ) -> Result<Vec<crate::state::EffectInstanceId>, TurnError> {
        let mut applicable: Vec<(bool, crate::state::EffectInstanceId)> = Vec::new();
        for replacement in state.durations.replacements.values() {
            if Resolver::replacement_applies_to_facts(state, replacement, facts)? {
                applicable.push((replacement.source != Some(victim), replacement.id));
            }
        }
        applicable.sort_by_key(|(not_self, id)| (*not_self, *id));
        Ok(applicable.into_iter().map(|(_, id)| id).collect())
    }
}
