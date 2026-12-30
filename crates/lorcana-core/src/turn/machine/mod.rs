//! The turn machine: deterministic setup, turn phases, and core player
//! actions.
//!
//! Every action is an explicit process with official internal ordering
//! (CR 4.1–4.7): validate the complete action, commit it atomically, then
//! run the game-state check and bag barrier at the official points. A
//! rejected command changes nothing (CR 1.7.6); a committed action's
//! triggers resolve through the bag before the next command is accepted
//! (CR 4.1.2).

use std::collections::{BTreeMap, VecDeque};

use crate::expression::values::{EventKind, Zone};
use crate::resolution::{
    ChoiceRequest, OptionalAnswer, PendingChoice, PendingDecision, ResolutionError,
    ResolutionOutcome, Resolver,
};
use crate::schema::{CardDefinition, CardDefinitionId};
use crate::state::{
    CardInstanceId, EventCause, GameState, GameStateError, ObjectInstanceId, Player, PlayerId,
    TurnPhase, Visibility, ZoneError,
};

use super::command::{ActionRejection, RejectionKind, TurnCommand, TurnOutcome};

mod actions;
mod steps;

/// Why processing a command or answer failed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TurnError {
    /// The command was rejected; nothing changed.
    Rejected(ActionRejection),
    /// An engine-level state failure while processing.
    State(GameStateError),
    /// A resolution failure while processing.
    Resolution(ResolutionError),
}

impl From<ActionRejection> for TurnError {
    fn from(rejection: ActionRejection) -> Self {
        Self::Rejected(rejection)
    }
}

impl From<RejectionKind> for ActionRejection {
    fn from(kind: RejectionKind) -> Self {
        Self::new(kind)
    }
}

impl From<RejectionKind> for TurnError {
    fn from(kind: RejectionKind) -> Self {
        Self::Rejected(ActionRejection::new(kind))
    }
}

impl From<ZoneError> for TurnError {
    fn from(error: ZoneError) -> Self {
        Self::State(GameStateError::Zone(error))
    }
}

impl From<GameStateError> for TurnError {
    fn from(error: GameStateError) -> Self {
        Self::State(error)
    }
}

impl From<ResolutionError> for TurnError {
    fn from(error: ResolutionError) -> Self {
        Self::Resolution(error)
    }
}

impl std::fmt::Display for TurnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(rejection) => rejection.fmt(f),
            Self::State(error) => write!(f, "state error: {error}"),
            Self::Resolution(error) => write!(f, "resolution error: {error}"),
        }
    }
}

impl std::error::Error for TurnError {}

type TurnResult = Result<TurnOutcome, TurnError>;

/// Where the machine is between commands.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Stage {
    /// Setup stage: mulligan decisions in turn order (CR 2.2.2).
    Setup {
        /// The players still to decide, in turn order.
        remaining: VecDeque<PlayerId>,
        /// Which players altered their hand by one or more cards and
        /// therefore shuffle afterward (CR 2.2.2.3).
        altered: BTreeMap<PlayerId, bool>,
    },
    /// Turn-structure work in progress.
    TurnFlow(TurnFlow),
    /// Main Phase: the active player may act (CR 3.3).
    Main,
}

/// Turn-structure work between commands.
#[derive(Clone, Debug, Eq, PartialEq)]
enum TurnFlow {
    /// The Start-of-Turn Phase: ready, set, and draw (CR 3.2).
    StartOfTurn {
        /// The step currently running.
        step: StartStep,
    },
    /// The End-of-Turn Phase: triggers, expiry, final check (CR 3.4).
    EndOfTurn {
        /// The step currently running.
        step: EndStep,
    },
    /// The Challenge process between commands (CR 4.6).
    Challenge {
        /// The challenging character.
        challenger: ObjectInstanceId,
        /// The character being challenged.
        defender: ObjectInstanceId,
        /// The step currently running.
        step: ChallengeStep,
        /// Challenge-damage rewrites (CR 6.5) still to resolve before the
        /// damage step's checkpoint. Empty everywhere else in the
        /// challenge.
        pending_rewrites: Vec<PendingChallengeRewrite>,
        /// The event-log length from before the damage step, so the
        /// post-damage checkpoint scans the direct damage events and the
        /// rewrites' committed events exactly once (CR 4.6.6.3).
        damage_watermark: usize,
    },
    /// An action card's resolution: the card stays in the Play zone while
    /// resolving and moves to the discard after (CR 4.3.3.2). `watermark`
    /// is the event-log length from before the play command, so the
    /// post-process checkpoint scans the play and its resolution.
    ActionResolution {
        /// The resolving action card.
        card: CardInstanceId,
        /// The event-log length before the play command committed.
        watermark: usize,
    },
}

/// One challenge-damage rewrite (CR 6.5) scheduled by the damage step: the
/// applicable replacement's clause, resolved against the replacement's own
/// source and controller with the proposed event's facts in scope, before
/// the damage step's checkpoint runs.
#[derive(Clone, Debug, Eq, PartialEq)]
struct PendingChallengeRewrite {
    /// The rewriting clause.
    effect: crate::expression::effects::EffectExpr,
    /// The replacement's source object ("this character" in the rewrite).
    source: Option<ObjectInstanceId>,
    /// The replacement's controller.
    controller: PlayerId,
    /// The proposed damage event the rewrite replaces.
    facts: crate::state::ProposedEventFacts,
}

/// One challenge-damage replacement choice (CR 6.5.3): several applicable
/// applicants for one side's proposed damage event, and the affected player
/// — the victim's controller (CR 6.5.7) — chooses which applies. The
/// unchosen duplicate instances of the chosen effect cease to exist
/// (CR 6.5.8). A settled entry (`chosen` filled) is consumed by the next
/// damage proposal; the list clears when the proposal completes.
#[derive(Clone, Debug, Eq, PartialEq)]
struct ChallengeReplacementChoice {
    /// The victim whose proposed damage event is at stake.
    victim: ObjectInstanceId,
    /// The player who chooses: the affected character's controller.
    chooser: PlayerId,
    /// The offered applicant instances, in presentation order.
    options: Vec<crate::state::EffectInstanceId>,
    /// The chosen instance; `None` while the choice waits for its answer.
    chosen: Option<crate::state::EffectInstanceId>,
}

/// The Start-of-Turn steps (CR 3.2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StartStep {
    /// Ready step: ready cards, queue start-of-turn triggers (CR 3.2.1).
    Ready,
    /// Set step: drying ends, location lore, queued triggers resolve
    /// (CR 3.2.2).
    Set,
    /// Draw step: draw one and finish the phase (CR 3.2.3).
    Draw,
}

/// The End-of-Turn steps (CR 3.4, engine-model checkpoint order).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EndStep {
    /// End-of-turn triggers resolve from the bag (CR 3.4.1.1).
    Triggers,
    /// Effects that end at the end of turn expire; triggers caused by
    /// expiry resolve (CR 3.4.1.2).
    Expiry,
    /// The final game-state check before the turn advances (CR 3.4.2).
    Final,
}

/// The Challenge steps (CR 4.6).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ChallengeStep {
    /// Declaration triggers resolve from the bag before damage
    /// (CR 4.6.4.5, CR 4.6.5).
    DeclarationBag,
    /// Damage calculation, simultaneous damage, and the post-damage
    /// checkpoint (CR 4.6.6).
    Damage,
    /// Scheduled challenge-damage rewrites (CR 6.5) resolve, one per pass,
    /// before the damage checkpoint.
    DamageRewrites,
    /// The challenge ends; "while challenging" effects end and
    /// after-challenge abilities resolve (CR 4.6.7).
    End,
}

/// The deterministic turn machine over a [`GameState`].
///
/// The machine owns the state and at most one resolution in flight. Player
/// commands enter through [`TurnMachine::submit`]; pending decisions are
/// answered through the `submit_*` methods, which delegate to the in-flight
/// resolution.
#[derive(Clone, Debug)]
pub struct TurnMachine {
    state: GameState,
    resolution: Option<Resolver>,
    stage: Stage,
    /// Challenge-damage replacement choices still to settle or settled and
    /// awaiting consumption (CR 6.5.3), in proposal order.
    challenge_replacements: Vec<ChallengeReplacementChoice>,
}

/// Turn-action choices that accompany a declared play-cost option.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PlayDeclaration {
    shift_target: Option<ObjectInstanceId>,
    enter_exerted: bool,
}

impl TurnMachine {
    /// Runs the setup stage (CR 2.2): load definitions, build and shuffle
    /// each deck, deal seven-card opening hands, and await mulligan
    /// decisions in turn order.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when the player list is empty, a deck
    /// references an unknown definition or player, or a state operation
    /// fails.
    pub fn setup(
        seed: u64,
        players: &[Player],
        definitions: impl IntoIterator<Item = CardDefinition>,
        decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    ) -> Result<Self, TurnError> {
        let mut state = GameState::new(seed, players)?;
        for definition in definitions {
            state.add_definition(definition);
        }
        let player_ids: Vec<PlayerId> = state.players.all().to_vec();
        // CR 2.1: a deck with an unencoded placeholder never reaches game
        // state — a missing ability is visible data, never a silent no-op.
        for definition in state.definitions.values() {
            for ability in &definition.abilities {
                if let crate::expression::ability::AbilityExpr::Unencoded { name, .. } = ability {
                    return Err(TurnError::State(GameStateError::UnencodedAbility {
                        definition: definition.id.clone(),
                        ability: name.clone(),
                    }));
                }
            }
            if definition.effects.iter().any(|effect| {
                matches!(effect, crate::expression::effects::EffectExpr::Unencoded { .. })
            }) {
                return Err(TurnError::State(GameStateError::UnencodedAbility {
                    definition: definition.id.clone(),
                    ability: "<action effect>".to_owned(),
                }));
            }
        }
        for player in &player_ids {
            let Some(deck) = decks.get(player) else {
                return Err(TurnError::State(GameStateError::UnknownPlayer(*player)));
            };
            for definition_id in deck {
                if !state.definitions.contains_key(definition_id) {
                    return Err(TurnError::State(GameStateError::UnknownDefinition(
                        definition_id.clone(),
                    )));
                }
                let card = state.create_instance(definition_id.clone(), *player)?;
                state.place_card(card, Zone::Deck, *player, Visibility::FaceDown, None)?;
            }
            // CR 2.2.1.2: each player shuffles their deck.
            state.shuffle_deck(*player)?;
            // CR 2.2.1.4: each player draws seven opening-hand cards.
            for _ in 0..7 {
                Self::draw_one(&mut state, *player)?;
            }
        }
        let remaining: VecDeque<PlayerId> = state.players.all().to_vec().into();
        let machine = Self {
            state,
            resolution: None,
            stage: Stage::Setup { remaining, altered: BTreeMap::new() },
            challenge_replacements: Vec::new(),
        };
        Ok(machine)
    }

    /// The next mulligan decision awaited, if setup is not complete.
    #[must_use]
    pub fn awaiting_mulligan(&self) -> Option<PlayerId> {
        match &self.stage {
            Stage::Setup { remaining, .. } => remaining.front().copied(),
            _ => None,
        }
    }

    /// Whether the setup stage completed and the In-Game stage began.
    #[must_use]
    pub const fn setup_complete(&self) -> bool {
        !matches!(self.stage, Stage::Setup { .. })
    }

    /// The underlying game state, for views and assertions.
    #[must_use]
    pub const fn state(&self) -> &GameState {
        &self.state
    }

    /// Mutable access to the underlying state, for test arrangement and
    /// future client plumbing. Commands remain the only sanctioned way to
    /// advance the game; direct mutation between commands must keep the
    /// event log consistent for the next trigger scan.
    #[must_use]
    pub fn state_mut(&mut self) -> &mut GameState {
        &mut self.state
    }

    /// Submits a player command.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError::Rejected`] for an illegal command; nothing
    /// changed. Returns the engine error variants when processing fails
    /// after the action committed.
    pub fn submit(&mut self, command: TurnCommand) -> TurnResult {
        // CR 2.3.3: the game has ended; nothing is accepted afterwards.
        if let Some(result) = self.state.result {
            return Err(RejectionKind::GameEnded { result }.into());
        }
        match command {
            TurnCommand::Mulligan { player, cards } => self.mulligan(player, &cards),
            TurnCommand::Ink { card } => self.ink(card),
            TurnCommand::PlayCard { card, option, shift_target, enter_exerted } => {
                self.play_card(card, option, PlayDeclaration { shift_target, enter_exerted })
            }
            TurnCommand::ActivateAbility { object, ability } => {
                self.activate_ability(object, ability)
            }
            TurnCommand::Quest { object } => self.quest(object),
            TurnCommand::Challenge { challenger, defender } => self.challenge(challenger, defender),
            TurnCommand::EndTurn { player } => self.end_turn(player),
            TurnCommand::MoveCharacterToLocation { character, location } => {
                self.move_character_to_location(character, location)
            }
        }
    }

    /// The pending resolution decision, if any.
    #[must_use]
    pub fn pending_choice(&self) -> Option<PendingChoice> {
        self.resolution
            .as_ref()
            .and_then(Resolver::pending_choice)
            .or_else(|| self.parked_challenge_choice())
    }

    /// The challenge-damage replacement choice the machine waits on, if any
    /// (CR 6.5.3): the first parked choice whose answer has not arrived yet.
    #[must_use]
    fn parked_challenge_choice(&self) -> Option<PendingChoice> {
        let entry = self.challenge_replacements.iter().find(|entry| entry.chosen.is_none())?;
        Some(PendingChoice {
            request: ChoiceRequest::Replacement { options: entry.options.clone() },
            chooser: entry.chooser,
        })
    }

    /// The decision context the machine waits on, if any: a pending
    /// resolution choice with its source, a parked challenge-damage
    /// replacement choice (CR 6.5.3), or the setup mulligan decision.
    /// `None` when the machine awaits a command rather than an answer.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the setup mulligan hand cannot be
    /// read from the zones.
    pub fn pending_decision(&self) -> Result<Option<PendingDecision>, GameStateError> {
        if let Some(player) = self.awaiting_mulligan() {
            let hand = self.state.zones.cards_in_zone(Zone::Hand, player)?.to_vec();
            return Ok(Some(PendingDecision {
                request: ChoiceRequest::Mulligan { hand },
                chooser: player,
                source: None,
            }));
        }
        if let Some(pending) = self.parked_challenge_choice() {
            return Ok(Some(PendingDecision {
                request: pending.request,
                chooser: pending.chooser,
                source: None,
            }));
        }
        Ok(self.resolution.as_ref().and_then(Resolver::pending_decision))
    }

    /// Submits an optional-clause answer to the pending decision.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no matching decision is pending or the
    /// answer is illegal; the state is untouched.
    pub fn submit_optional(&mut self, answer: OptionalAnswer) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_optional(answer))
    }

    /// Submits a single mode selection.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no matching decision is pending or the
    /// index is out of range.
    pub fn submit_mode(&mut self, index: usize) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_mode(index))
    }

    /// Submits mode selections within the pending quantity.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no matching decision is pending or an
    /// index or count is illegal.
    pub fn submit_modes(&mut self, indices: &[usize]) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_modes(indices))
    }

    /// Submits the cards selected from the pending candidates.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no matching decision is pending or a
    /// card is not a candidate.
    pub fn submit_cards(&mut self, cards: &[CardInstanceId]) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_cards(cards))
    }

    /// Submits the players selected from the pending candidates.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no matching decision is pending or a
    /// player is not a candidate.
    pub fn submit_players(&mut self, players: &[PlayerId]) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_players(players))
    }

    /// Submits a named card name.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no naming decision is pending or the
    /// name is not in the loaded namespace.
    pub fn submit_name(&mut self, name: &str) -> TurnResult {
        match self.resolution.as_mut() {
            Some(resolver) => {
                resolver.submit_name(name, &self.state)?;
                self.drive()
            }
            None => Err(RejectionKind::NoPendingAnswer.into()),
        }
    }

    /// Submits an ordering of the offered cards.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no matching decision is pending or the
    /// order is not a permutation of the offered cards.
    pub fn submit_ordering(&mut self, order: &[CardInstanceId]) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_ordering(order))
    }

    /// Submits the chosen payment branch for a pending interactive cost.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no payment is pending or the branch is
    /// out of range.
    pub fn submit_cost_branch(&mut self, index: usize) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_cost_branch(index))
    }

    /// Submits the bag ability to resolve from the pending selection.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no bag selection is pending or the entry
    /// is not one of the chooser's own abilities.
    pub fn submit_bag_ability(&mut self, effect_id: crate::state::EffectInstanceId) -> TurnResult {
        self.with_resolution(|resolver| resolver.submit_bag_ability(effect_id))
    }

    /// Submits the replacement to apply to the proposed node.
    ///
    /// # Errors
    ///
    /// Returns [`TurnError`] when no replacement choice is pending or the
    /// chosen replacement is not one of the options.
    pub fn submit_replacement(
        &mut self,
        replacement: crate::state::EffectInstanceId,
    ) -> TurnResult {
        // A challenge-damage replacement choice is parked on the turn
        // machine itself (CR 6.5.3): the answer belongs to the challenge
        // proposal, not the resolver.
        if let Some(entry) =
            self.challenge_replacements.iter_mut().find(|entry| entry.chosen.is_none())
        {
            if !entry.options.contains(&replacement) {
                return Err(ResolutionError::IllegalChoice {
                    reason: "the chosen replacement is not among the offered options",
                }
                .into());
            }
            // CR 6.5.8: the unchosen instances of the same effect cease to
            // exist — removed without applying, consuming receipts, or
            // recording history.
            Resolver::cease_unchosen_duplicates(&mut self.state, &entry.options, replacement);
            entry.chosen = Some(replacement);
            return self.drive();
        }
        self.with_resolution(|resolver| resolver.submit_replacement(replacement))
    }

    fn with_resolution(
        &mut self,
        submit: impl FnOnce(&mut Resolver) -> Result<(), ResolutionError>,
    ) -> TurnResult {
        match self.resolution.as_mut() {
            Some(resolver) => {
                submit(resolver)?;
                self.drive()
            }
            None => Err(RejectionKind::NoPendingAnswer.into()),
        }
    }

    // ------------------------------------------------------------------
    // Setup: mulligan
    // ------------------------------------------------------------------

    /// CR 2.2.2.1: selected cards go to the bottom of the deck unrevealed
    /// and the player redraws to seven. CR 2.2.2.3: players who altered
    /// their hand shuffle once every player has decided.
    fn mulligan(&mut self, player: PlayerId, cards: &[CardInstanceId]) -> TurnResult {
        let Stage::Setup { remaining, altered } = &mut self.stage else {
            return Err(RejectionKind::MulliganUnavailable { player }.into());
        };
        if remaining.front().copied() != Some(player) {
            return Err(RejectionKind::MulliganUnavailable { player }.into());
        }
        let hand = self.state.zones.cards_in_zone(Zone::Hand, player).map_err(TurnError::from)?;
        let mut seen = std::collections::BTreeSet::new();
        for card in cards {
            if !hand.contains(card) || !seen.insert(*card) {
                return Err(RejectionKind::IllegalMulligan.into());
            }
        }

        let mut candidate = self.state.clone();
        for card in cards {
            candidate.move_card_in_place(*card, Zone::Deck, player, Visibility::FaceDown, None)?;
            candidate.zones.move_to_deck_bottom(*card, player)?;
        }
        let altered_hand = !cards.is_empty();
        // Draw until seven cards; drawing from an empty deck ends the
        // refill (CR 1.12, CR 2.2.2.1) so the loop stays bounded.
        loop {
            let hand_len =
                candidate.zones.cards_in_zone(Zone::Hand, player).map_err(TurnError::from)?.len();
            if hand_len >= 7 || candidate.deck_top(player)?.is_none() {
                break;
            }
            Self::draw_one(&mut candidate, player)?;
        }
        self.state = candidate;

        altered.insert(player, altered_hand);
        remaining.pop_front();
        if remaining.is_empty() {
            // CR 2.2.2.3: players who altered their hand shuffle, in turn
            // order, after every player has decided.
            let order: Vec<PlayerId> = self.state.players.all().to_vec();
            for order_player in &order {
                if altered.get(order_player).copied().unwrap_or(false) {
                    self.state.shuffle_deck(*order_player)?;
                }
            }
            self.stage = Stage::TurnFlow(TurnFlow::StartOfTurn { step: StartStep::Ready });
            self.state.turn.phase = TurnPhase::StartOfTurn;
            return self.drive();
        }
        match remaining.front().copied() {
            Some(next) => Ok(TurnOutcome::AwaitingMulligan { player: next }),
            None => self.drive(),
        }
    }

    /// Draws the top card of `player`'s deck and records the draw
    /// (CR 1.12.1). An empty deck draws nothing and records no event.
    fn draw_one(state: &mut GameState, player: PlayerId) -> Result<(), GameStateError> {
        let origin = crate::state::ZoneLocation { zone: Zone::Deck, owner: player };
        if let Some(card) = state.draw_from_deck(player)? {
            state.record_event(
                EventKind::CardDrawn,
                None,
                EventCause::Rule,
                player,
                vec![card],
                Vec::new(),
                Some(origin),
                Some(crate::state::ZoneLocation { zone: Zone::Hand, owner: player }),
                None,
                None,
                None,
            )?;
        }
        Ok(())
    }

    /// Seeds the checkpoint work that follows a committed action: a
    /// game-state check followed by the bag barrier where queued triggers
    /// resolve (CR 1.8.1, CR 4.1.5).
    fn seed_checkpoints(&mut self, watermark: usize) {
        self.resolution = Some(Resolver::for_turn_checkpoints(watermark));
    }

    /// Runs one challenge step and re-arms the stage machine (CR 4.6).
    /// The challenge is over when `challenge_step` reports no next step
    /// (CR 4.6.7); the active player then chooses their next turn action.
    fn continue_challenge(
        &mut self,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
        step: ChallengeStep,
        pending_rewrites: &mut Vec<PendingChallengeRewrite>,
        damage_watermark: &mut usize,
    ) -> Result<(), TurnError> {
        match self.challenge_step(challenger, defender, step, pending_rewrites, damage_watermark)? {
            Some(next) => {
                self.stage = Stage::TurnFlow(TurnFlow::Challenge {
                    challenger,
                    defender,
                    step: next,
                    pending_rewrites: std::mem::take(pending_rewrites),
                    damage_watermark: *damage_watermark,
                });
            }
            // CR 4.6.7: the challenge is over; the active player can
            // choose their next turn action.
            None => self.stage = Stage::Main,
        }
        Ok(())
    }

    /// The event-log length to use as a resolver scan watermark: events
    /// committed after this point are scanned exactly once.
    fn watermark(&self) -> usize {
        self.state.events.log.len()
    }

    // ------------------------------------------------------------------
    // The driver loop
    // ------------------------------------------------------------------

    /// Drives the machine until it needs player input or the Main Phase is
    /// open for commands.
    fn drive(&mut self) -> TurnResult {
        loop {
            // A state-based result ended the game; surface it instead of
            // continuing the stage machine (CR 1.8.1, CR 2.3.3).
            if let Some(result) = self.state.result {
                return Ok(TurnOutcome::GameEnded { result });
            }
            if let Some(resolver) = self.resolution.as_mut() {
                match resolver.run(&mut self.state)? {
                    ResolutionOutcome::Completed => {
                        self.resolution = None;
                    }
                    ResolutionOutcome::AwaitingChoice(pending) => {
                        return Ok(TurnOutcome::AwaitingChoice(pending));
                    }
                    ResolutionOutcome::AwaitingPayment(pending) => {
                        return Ok(TurnOutcome::AwaitingPayment(pending));
                    }
                }
                continue;
            }

            // A challenge-damage replacement choice waits for the affected
            // player (CR 6.5.3): surface it instead of re-running the
            // damage proposal.
            if let Some(pending) = self.parked_challenge_choice() {
                return Ok(TurnOutcome::AwaitingChoice(pending));
            }

            match self.stage.clone() {
                Stage::Setup { .. } => {
                    return match self.awaiting_mulligan() {
                        Some(player) => Ok(TurnOutcome::AwaitingMulligan { player }),
                        // The setup stage always has undecided players;
                        // an empty decision queue is already committed.
                        None => Ok(TurnOutcome::AwaitingAction),
                    };
                }
                Stage::Main => return Ok(TurnOutcome::AwaitingAction),
                Stage::TurnFlow(flow) => match flow {
                    TurnFlow::StartOfTurn { step } => {
                        if let Some(next) = self.start_of_turn_step(step)? {
                            self.stage = Stage::TurnFlow(TurnFlow::StartOfTurn { step: next });
                        } else {
                            // CR 3.2.3.2: the Main Phase begins once the
                            // draw step completed and the bag is empty.
                            self.state.begin_main_phase()?;
                            self.stage = Stage::Main;
                        }
                    }
                    TurnFlow::EndOfTurn { step } => {
                        if let Some(next) = self.end_of_turn_step(step)? {
                            self.stage = Stage::TurnFlow(TurnFlow::EndOfTurn { step: next });
                        } else {
                            self.stage =
                                Stage::TurnFlow(TurnFlow::StartOfTurn { step: StartStep::Ready });
                        }
                    }
                    TurnFlow::Challenge {
                        challenger,
                        defender,
                        step,
                        mut pending_rewrites,
                        mut damage_watermark,
                    } => {
                        self.continue_challenge(
                            challenger,
                            defender,
                            step,
                            &mut pending_rewrites,
                            &mut damage_watermark,
                        )?;
                    }
                    TurnFlow::ActionResolution { card, watermark } => {
                        // CR 4.3.3.2: after the effect resolves, the action
                        // moves to its player's discard pile.
                        let owner = self
                            .state
                            .instances
                            .get(&card)
                            .map(|instance| instance.owner)
                            .ok_or(GameStateError::UnknownCard(card))?;
                        self.state.move_card_in_place(
                            card,
                            Zone::Discard,
                            owner,
                            Visibility::FaceUp,
                            None,
                        )?;
                        let origin = crate::state::ZoneLocation { zone: Zone::Play, owner };
                        self.state.record_event(
                            EventKind::CardLeftPlay,
                            None,
                            EventCause::Command,
                            owner,
                            vec![card],
                            Vec::new(),
                            Some(origin),
                            Some(crate::state::ZoneLocation { zone: Zone::Discard, owner }),
                            None,
                            None,
                            None,
                        )?;
                        // CR 4.3.4: triggers added to the bag resolve once
                        // the play process completed. The checkpoint scans
                        // from the play command's pre-commit watermark, so
                        // the play and its resolution are seen exactly once.
                        self.seed_checkpoints(watermark);
                        self.stage = Stage::Main;
                    }
                },
            }
        }
    }
}
