//! Turn-structure steps: the Start-of-Turn and End-of-Turn phase steps and
//! the end-turn declaration that opens them.

use crate::expression::values::{Characteristic, Duration, EventKind, Zone};
use crate::resolution::Resolver;
use crate::schema::CardKind;
use crate::state::player::PlayerOrderError;
use crate::state::stack::Object;
use crate::state::{
    CardInstanceId, EventCause, GameEndReason, GameResult, GameState, GameStateError,
    ObjectInstanceId, PlayerId,
};
use crate::turn::command::RejectionKind;

use super::{EndStep, Stage, StartStep, TurnError, TurnFlow, TurnMachine, TurnResult};

impl TurnMachine {
    // ------------------------------------------------------------------
    // End of turn (CR 3.3.2, CR 3.4)
    // ------------------------------------------------------------------

    pub(super) fn end_turn(&mut self, player: PlayerId) -> TurnResult {
        // CR 3.3.2: ending the turn is the active player's declaration.
        self.ensure_actionable(Some(player))?;
        // CR 3.3.2.1: no abilities may wait in the bag when the turn ends.
        for player in self.state.players.all() {
            let empty = self.state.zones.bag_is_empty(*player).map_err(TurnError::from)?;
            if !empty {
                return Err(RejectionKind::BagNotEmpty.into());
            }
        }
        // CR 8.7.3: the turn cannot end while a ready Reckless character of
        // the active player has a legal opposing character to challenge.
        if let Some(reckless) = self.ready_reckless_with_target(player)? {
            return Err(RejectionKind::RecklessChallengeRequired { object: reckless }.into());
        }

        self.state.begin_end_of_turn_phase()?;
        // CR 3.4.1.1: end-of-turn triggers queue at the following
        // game-state check and resolve from the bag first. The scan
        // watermark precedes the phase-start event so the check sees it.
        let watermark = self.watermark();
        self.state.record_event(
            EventKind::EndOfTurnStarted,
            None,
            EventCause::Rule,
            self.state.players.active(),
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            None,
            None,
        )?;
        self.stage = Stage::TurnFlow(TurnFlow::EndOfTurn { step: EndStep::Triggers });
        self.seed_checkpoints(watermark);
        self.drive()
    }

    /// Ends every effect whose duration is "this turn" (CR 3.4.1.2).
    ///
    /// The state layer keeps `ThisTurn` state alive through the whole
    /// End-of-Turn Phase so end-of-turn triggers can still read it; the
    /// turn machine removes it here, after those triggers resolved and
    /// before the final game-state check.
    fn expire_this_turn_effects(state: &mut GameState) {
        state
            .modifier_registry
            .characteristic
            .retain(|_, modifier| modifier.duration != Duration::ThisTurn);
        state.durations.generated.retain(|_, effect| effect.duration != Duration::ThisTurn);
        state
            .durations
            .replacements
            .retain(|_, replacement| replacement.duration != Duration::ThisTurn);
    }

    /// Runs one End-of-Turn step after its checkpoint completed
    /// (CR 3.4.1.1–CR 3.4.2).
    pub(super) fn end_of_turn_step(&mut self, step: EndStep) -> Result<Option<EndStep>, TurnError> {
        match step {
            EndStep::Triggers => Ok(Some(EndStep::Expiry)),
            EndStep::Expiry => {
                Self::expire_this_turn_effects(&mut self.state);
                // Triggers caused by expiry resolve through the next
                // checkpoint's check and bag pass.
                let watermark = self.watermark();
                self.seed_checkpoints(watermark);
                Ok(Some(EndStep::Final))
            }
            EndStep::Final => {
                // CR 1.8.1.2 with CR 3.4.2: the turn ends with a final
                // game-state check; a player whose turn ends with no cards
                // in their deck loses. Several remaining players resolve in
                // turn order (CR 1.8.4, CR 2.3.3.3).
                let active = self.state.players.active();
                if self.state.result.is_none()
                    && self.state.zones.cards_in_zone(Zone::Deck, active)?.is_empty()
                {
                    // Games have at least two players (CR 1.3.1), so a
                    // single-player order cannot record a winner; report it
                    // as the state failure it is instead of guessing.
                    let winner = self
                        .state
                        .players
                        .all()
                        .iter()
                        .copied()
                        .find(|player| *player != active)
                        .ok_or(GameStateError::Player(PlayerOrderError::Empty))?;
                    self.state.result = Some(GameResult { winner, reason: GameEndReason::DeckOut });
                }
                if self.state.result.is_some() {
                    // drive() surfaces the ended game; the turn does not
                    // advance past its final check.
                    return Ok(None);
                }
                // CR 3.4.2: the turn ends and the next player starts their
                // turn.
                self.state.advance_turn()?;
                Ok(None)
            }
        }
    }

    /// Runs one Start-of-Turn step (CR 3.2).
    pub(super) fn start_of_turn_step(
        &mut self,
        step: StartStep,
    ) -> Result<Option<StartStep>, TurnError> {
        let active = self.state.players.active();
        match step {
            StartStep::Ready => {
                // The scan watermark precedes every event this step
                // records, so the check below sees each exactly once.
                let watermark = self.watermark();
                // CR 3.2.1.1: ready all cards in play and in the inkwell.
                let object_ids: Vec<ObjectInstanceId> = self
                    .state
                    .objects
                    .iter()
                    .filter(|(_, object)| object.controller == active && !object.ready)
                    .map(|(object_id, _)| *object_id)
                    .collect();
                for object_id in object_ids {
                    // CR 3.2.1.1 with CR 1.2.2: ready prevention keeps the
                    // object exerted through the ready step.
                    if self.state.rule_modifier_prevents(
                        object_id,
                        crate::expression::ability::Permission::Ready,
                    )? {
                        continue;
                    }
                    let top = self.state.objects.get(&object_id).and_then(Object::top_instance);
                    self.state.set_object_ready_in_place(object_id, true)?;
                    self.state.record_event(
                        EventKind::ObjectReadied,
                        Some(object_id),
                        EventCause::Rule,
                        active,
                        top.into_iter().collect(),
                        Vec::new(),
                        None,
                        None,
                        None,
                        None,
                        None,
                    )?;
                }
                let exerted: Vec<CardInstanceId> =
                    self.state.resources.exerted_ink.iter().copied().collect();
                for ink_card in exerted {
                    let owner = self
                        .state
                        .instances
                        .get(&ink_card)
                        .map(|instance| instance.owner)
                        .ok_or(GameStateError::UnknownCard(ink_card))?;
                    if owner == active {
                        self.state.set_ink_ready_in_place(ink_card, true)?;
                    }
                }
                // CR 3.2.1.4: "at the start of your turn" triggers queue
                // during the Ready step but do not resolve until after the
                // Set step.
                self.state.record_event(
                    EventKind::StartOfTurnStarted,
                    None,
                    EventCause::Rule,
                    active,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    None,
                    None,
                    None,
                )?;
                // CR 1.8.1: a game-state check ends the Ready step; the
                // bag drains only after the Set step (CR 3.2.2.3).
                self.resolution = Some(Resolver::for_state_check(watermark));
                Ok(Some(StartStep::Set))
            }
            StartStep::Set => {
                // CR 3.2.2.1: the active player's characters stop drying.
                for object in self.state.objects.values_mut() {
                    if object.controller == active {
                        object.drying = false;
                    }
                }
                self.gain_location_lore(active)?;
                // CR 3.2.2.3: triggers queued during Ready and Set resolve
                // now, through the checkpoint's check and bag pass.
                let watermark = self.watermark();
                self.seed_checkpoints(watermark);
                Ok(Some(StartStep::Draw))
            }
            StartStep::Draw => {
                // The scan watermark precedes the draw so a "whenever a
                // card is drawn" trigger sees the turn draw (CR 3.2.3.1:
                // the starting player skips the draw on the first turn).
                let watermark = self.watermark();
                if self.state.turn.number > 1 {
                    Self::draw_one(&mut self.state, active)?;
                }
                self.seed_checkpoints(watermark);
                Ok(None)
            }
        }
    }

    /// CR 3.2.2.2: the active player gains lore from their in-play
    /// locations with a Lore value. This is not a triggered ability and
    /// does not use the bag; one event is recorded per location in
    /// object-ID order so the log stays deterministic.
    fn gain_location_lore(&mut self, active: PlayerId) -> Result<(), TurnError> {
        let location_ids: Vec<ObjectInstanceId> = self
            .state
            .objects
            .iter()
            .filter(|(id, object)| {
                object.controller == active
                    && object.is_in_play()
                    && self.state.definition_of_object(**id).is_some_and(|definition| {
                        matches!(definition.kind, CardKind::Location { .. })
                    })
            })
            .map(|(id, _)| *id)
            .collect();
        for object_id in location_ids {
            let lore = self.state.effective_characteristic(object_id, Characteristic::Lore)?;
            let Some(top) = self.state.objects.get(&object_id).and_then(Object::top_instance)
            else {
                continue;
            };
            if lore > 0 {
                self.state.gain_lore(active, u32::try_from(lore).unwrap_or(u32::MAX))?;
                self.state.record_event(
                    EventKind::LoreGained,
                    Some(object_id),
                    EventCause::Rule,
                    active,
                    vec![top],
                    vec![active],
                    None,
                    None,
                    None,
                    None,
                    None,
                )?;
            }
        }
        Ok(())
    }
}
