//! The turn machine: deterministic setup, turn phases, and core player
//! actions.
//!
//! Every action is an explicit process with official internal ordering
//! (CR 4.1–4.7): validate the complete action, commit it atomically, then
//! run the game-state check and bag barrier at the official points. A
//! rejected command changes nothing (CR 1.7.6); a committed action's
//! triggers resolve through the bag before the next command is accepted
//! (CR 4.1.2).

use std::collections::BTreeMap;
use std::collections::VecDeque;

use crate::expression::ability::AbilityId;
use crate::expression::cost::CostExpr;
use crate::expression::keyword::{is_support_trigger, KeywordKind};
use crate::expression::values::{Duration, EventKind, PaymentPurpose, UsagePolicy, Zone};
use crate::resolution::{
    OptionalAnswer, PendingChoice, ResolutionError, ResolutionOutcome, Resolver,
};
use crate::schema::{CardDefinition, CardDefinitionId, CardKind};
use crate::state::planner::{self, DeterministicChoices, PaymentContext, ResolvedPlayOption};
use crate::state::player::PlayerOrderError;
use crate::state::queue::EffectContext;
use crate::state::stack::Object;
use crate::state::{
    CardInstanceId, EventCause, GameEndReason, GameResult, GameState, GameStateError,
    ObjectInstanceId, Player, PlayerId, TurnPhase, Visibility, ZoneError,
};

use super::command::{ActionRejection, RejectionKind, TurnCommand, TurnOutcome, UnsupportedAction};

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
            TurnCommand::MoveCharacterToLocation { .. } => {
                Err(RejectionKind::Unsupported { action: UnsupportedAction::CharacterMovement }
                    .into())
            }
        }
    }

    /// The pending resolution decision, if any.
    #[must_use]
    pub fn pending_choice(&self) -> Option<PendingChoice> {
        self.resolution.as_ref().and_then(Resolver::pending_choice)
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

    // ------------------------------------------------------------------
    // Shared guards
    // ------------------------------------------------------------------

    /// Verifies the machine is idle in the Main Phase and `player` acts.
    fn ensure_actionable(&self, player: Option<PlayerId>) -> Result<(), ActionRejection> {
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

    /// Seeds the checkpoint work that follows a committed action: a
    /// game-state check followed by the bag barrier where queued triggers
    /// resolve (CR 1.8.1, CR 4.1.5).
    fn seed_checkpoints(&mut self, watermark: usize) {
        self.resolution = Some(Resolver::for_turn_checkpoints(watermark));
    }

    /// The event-log length to use as a resolver scan watermark: events
    /// committed after this point are scanned exactly once.
    fn watermark(&self) -> usize {
        self.state.event_log.len()
    }

    // ------------------------------------------------------------------
    // Ink a card (CR 4.2)
    // ------------------------------------------------------------------

    fn ink(&mut self, card: CardInstanceId) -> TurnResult {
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
        if !definition.inkable {
            return Err(RejectionKind::NotInkable.into());
        }
        // CR 4.2.3: the ink action is limited to once per turn. The action
        // count reads the event log, so rollback and replay stay honest.
        let used = self
            .state
            .event_log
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

    fn play_card(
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
        match &definition.kind {
            // CR 5.6: locations have no implemented play process in this
            // milestone; playing one must fail loudly instead of entering
            // play without behavior.
            CardKind::Location { .. } => {
                return Err(RejectionKind::Unsupported {
                    action: UnsupportedAction::CardPlay { kind: "location" },
                }
                .into());
            }
            CardKind::Character { .. } | CardKind::Action { .. } | CardKind::Item => {}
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
        if declaration.enter_exerted {
            // CR 8.3.2: Bodyguard's optional entry is an enter-play state,
            // not a separate exert action. Apply it after Shift inheritance
            // and before PlayedCard makes the completed entry observable.
            let object = source.ok_or(GameStateError::InvalidMove(
                "a Bodyguard play did not create an in-play object",
            ))?;
            candidate.set_object_ready_in_place(object, false)?;
        }
        candidate.record_event(
            EventKind::PlayedCard,
            source,
            EventCause::Command,
            player,
            vec![card],
            Vec::new(),
            Some(played_from),
            Some(crate::state::ZoneLocation { zone: Zone::Play, owner: player }),
            None,
            None,
            None,
        )?;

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

    fn activate_ability(&mut self, object: ObjectInstanceId, ability: AbilityId) -> TurnResult {
        let player = self.state.players.active();
        self.ensure_actionable(Some(player))?;
        self.object_top_of(object, Some(player), "not an object you control in play")?;

        let definition = self.definition_of_object(object)?;
        let activated = definition.abilities.iter().find_map(|expression| match expression {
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
        let Some(activated) = activated else {
            return Err(RejectionKind::AbilityUnknown { ability }.into());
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

        let context = EffectContext {
            source: Some(object),
            controller: player,
            triggering_card: None,
            triggering_player: Some(player),
            generation_event: None,
            iterated_player: None,
            usage_key: Some(usage_key),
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

    fn quest(&mut self, object: ObjectInstanceId) -> TurnResult {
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
            candidate.generated_effects.retain(|_, effect| {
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
    // Challenge (CR 4.6)
    // ------------------------------------------------------------------

    /// Validates the challenged target (CR 4.6.4.2): an exerted opposing
    /// character. Locations have no runtime in this milestone and are
    /// rejected; the returned pair is the target's top card and controller.
    fn validate_defender(
        &self,
        player: PlayerId,
        defender: ObjectInstanceId,
    ) -> Result<(CardInstanceId, PlayerId), ActionRejection> {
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
        if !matches!(definition.kind, CardKind::Character { .. }) {
            return Err(RejectionKind::IllegalTarget {
                reason: "challenging a location is not implemented",
            }
            .into());
        }
        if object.ready {
            return Err(RejectionKind::IllegalTarget {
                reason: "the challenged character must be exerted",
            }
            .into());
        }
        Ok((defender_top, object.controller))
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
        let Some(defender_object) = self.state.objects.get(&defender) else {
            return Ok(false);
        };
        let challenged_player = defender_object.controller;
        for (&object_id, object) in &self.state.objects {
            if object_id == defender
                || object.controller != challenged_player
                || object.controller == player
                || !object.is_in_play()
                || object.ready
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
    fn ready_reckless_with_target(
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

    fn challenge(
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
        let (defender_top, defender_controller) = self.validate_defender(player, defender)?;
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
        // challenged player if one is able to be challenged.
        if !self.state.has_keyword(defender, KeywordKind::Bodyguard)?
            && self.other_bodyguard_available(player, challenger, defender)?
        {
            return Err(RejectionKind::IllegalTarget {
                reason: "a Bodyguard character must be challenged if able",
            }
            .into());
        }

        let mut candidate = self.state.clone();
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
        });
        self.seed_checkpoints(watermark);
        self.drive()
    }

    /// Runs one challenge step after its checkpoint completed
    /// (CR 4.6.6, CR 4.6.7, CR 4.6.9).
    fn challenge_step(
        &mut self,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
        step: ChallengeStep,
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
                // CR 4.6.6.1: calculate each character's damage; negative
                // strength counts as zero. CR 8.5.1: the challenging
                // character gains its Challenger bonus while challenging;
                // the challenged character never does (CR 8.5.2). The bonus
                // is computed only here, so it ends with the challenge
                // (CR 4.6.7).
                let challenger_damage = {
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
                let defender_damage = strength_of(&self.state, defender)?;
                // CR 4.6.6.2: all damage is dealt simultaneously. The
                // victim carries a mark of the challenge damage so the
                // following game state check can attribute a banishment
                // to the challenge (CR 1.8.1.4).
                let mut candidate = self.state.clone();
                for (attacker, victim, amount, victim_role) in [
                    (
                        challenger,
                        defender,
                        challenger_damage,
                        crate::state::events::ChallengeRole::Defender,
                    ),
                    (
                        defender,
                        challenger,
                        defender_damage,
                        crate::state::events::ChallengeRole::Challenger,
                    ),
                ] {
                    if amount == 0 {
                        continue;
                    }
                    if let Some(victim_object) = candidate.objects.get_mut(&victim) {
                        victim_object.damage = victim_object.damage.saturating_add(amount);
                        victim_object.challenge_damage =
                            Some(crate::state::events::ChallengeDamageMark {
                                banisher: attacker,
                                victim_role,
                            });
                    }
                }
                for (attacker, victim, amount) in [
                    (challenger, defender, challenger_damage),
                    (defender, challenger, defender_damage),
                ] {
                    if amount == 0 {
                        continue;
                    }
                    let victim_top = candidate.objects.get(&victim).and_then(Object::top_instance);
                    let controller = candidate
                        .objects
                        .get(&attacker)
                        .map_or_else(|| candidate.players.active(), |object| object.controller);
                    candidate.record_event(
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
                    )?;
                }
                // CR 4.6.6.3: a game-state check occurs, then the bag
                // drains before the challenge ends. The scan watermark
                // precedes the damage events so the check sees them.
                let watermark = self.watermark();
                self.state = candidate;
                self.seed_checkpoints(watermark);
                Ok(Some(ChallengeStep::End))
            }
            ChallengeStep::End => Ok(None),
        }
    }

    // ------------------------------------------------------------------
    // End of turn (CR 3.3.2, CR 3.4)
    // ------------------------------------------------------------------

    fn end_turn(&mut self, player: PlayerId) -> TurnResult {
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
        state.modifiers.retain(|_, modifier| modifier.duration != Duration::ThisTurn);
        state.generated_effects.retain(|_, effect| effect.duration != Duration::ThisTurn);
        state.replacements.retain(|_, replacement| replacement.duration != Duration::ThisTurn);
    }

    /// Runs one End-of-Turn step after its checkpoint completed
    /// (CR 3.4.1.1–CR 3.4.2).
    fn end_of_turn_step(&mut self, step: EndStep) -> Result<Option<EndStep>, TurnError> {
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
    fn start_of_turn_step(&mut self, step: StartStep) -> Result<Option<StartStep>, TurnError> {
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
                let exerted: Vec<CardInstanceId> = self.state.exerted_ink.iter().copied().collect();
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
                // CR 3.2.2.2: locations with a Lore value gain lore for
                // their controller. Locations have no runtime in this
                // milestone; the step is the extension point.
                // CR 3.2.2.3: triggers queued during Ready and Set resolve
                // now, through the checkpoint's check and bag pass.
                let watermark = self.watermark();
                self.seed_checkpoints(watermark);
                Ok(Some(StartStep::Draw))
            }
            StartStep::Draw => {
                // CR 3.2.3.1: the starting player skips the draw on the
                // first turn of the game.
                if self.state.turn.number > 1 {
                    Self::draw_one(&mut self.state, active)?;
                }
                let watermark = self.watermark();
                self.seed_checkpoints(watermark);
                Ok(None)
            }
        }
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
                    TurnFlow::Challenge { challenger, defender, step } => {
                        match self.challenge_step(challenger, defender, step)? {
                            Some(next) => {
                                self.stage = Stage::TurnFlow(TurnFlow::Challenge {
                                    challenger,
                                    defender,
                                    step: next,
                                });
                            }
                            // CR 4.6.7: the challenge is over; the active
                            // player can choose their next turn action.
                            None => self.stage = Stage::Main,
                        }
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
