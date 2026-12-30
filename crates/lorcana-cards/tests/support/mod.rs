//! Shared support for catalog-backed behavior tests.

// The same support module is compiled into every integration-test binary; each
// binary exercises a different subset of the reusable harness.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_cards::scenario::{Act, Choice, Expect, Setup};
use lorcana_core::expression::ability::AbilityId;
use lorcana_core::resolution::{ChoiceRequest, OptionalAnswer, PendingChoice};
use lorcana_core::schema::{CardDefinitionId, SetDef};
use lorcana_core::state::{
    CardInstanceId, EffectInstanceId, ObjectInstanceId, Player, PlayerId, Visibility, Zone,
};
use lorcana_core::turn::{ActionRejection, TurnCommand, TurnError, TurnMachine};

pub(crate) fn cards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("cards")
        .canonicalize()
        .expect("cards directory")
}

/// The committed registry of one set: card files with a printing in that
/// set's printings file, built from its manifest and printings. Later sets
/// import as Pending placeholder data into the shared cards directory, so
/// each set's harness selects its own slice of it.
pub(crate) fn load_registry_for_set(set: u16) -> CardRegistry {
    load_registry_for_set_with(set, Strictness::Strict)
}

/// The lenient variant for an in-progress set: unencoded placeholders are
/// reported but tolerated, so behavior tests can run while encoding is
/// under way.
pub(crate) fn load_registry_for_set_lenient(set: u16) -> CardRegistry {
    load_registry_for_set_with(set, Strictness::Lenient)
}

fn load_registry_for_set_with(set: u16, strictness: Strictness) -> CardRegistry {
    let dir = cards_dir();
    let manifest_path = dir.join("sets").join(format!("set-{set}.ron"));
    let manifest: SetDef = loader::load_set_manifest(&manifest_path).expect("load manifest");
    let printings_path = dir.join("sets").join(format!("set-{set}-printings.ron"));
    let printings = loader::load_printings_file(&printings_path).expect("load printings");
    let printed: BTreeSet<String> =
        printings.printings.iter().map(|entry| entry.definition.to_string()).collect();
    let mut card_paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read cards")
        .collect::<Result<Vec<_>, _>>()
        .expect("card entries")
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    card_paths.sort();
    let files: Vec<_> = card_paths
        .into_iter()
        .map(|path| {
            let file = loader::load_card_file(&path).expect("load card");
            (path, file)
        })
        .filter(|(_, file)| printed.contains(file.definition.id.as_str()))
        .collect();
    CardRegistry::build_with(
        &files,
        &[(manifest_path, manifest)],
        &[(printings_path, printings)],
        strictness,
    )
    .expect("valid catalog")
}

pub(crate) fn load_registry() -> CardRegistry {
    load_registry_for_set(1)
}

pub(crate) fn machine_with_catalog(registry: &CardRegistry) -> TurnMachine {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    // An in-progress set still carries `Unencoded` placeholders, which the
    // machine setup refuses to seat (CR 2.1); leave those definitions out so
    // tests run against the encoded slice. Fully encoded sets are unaffected.
    let definitions: Vec<_> = registry
        .definitions()
        .filter(|definition| {
            definition.abilities.iter().all(|ability| {
                !matches!(ability, lorcana_core::expression::ability::AbilityExpr::Unencoded { .. })
            }) && definition.effects.iter().all(|effect| {
                !matches!(effect, lorcana_core::expression::effects::EffectExpr::Unencoded { .. })
            })
        })
        .cloned()
        .collect();
    let filler = deck_filler(&definitions);
    let decks = BTreeMap::from([(p1, vec![filler.clone(); 40]), (p2, vec![filler; 40])]);
    let mut machine =
        TurnMachine::setup(11, &[Player::new(p1), Player::new(p2)], definitions, &decks)
            .expect("setup");
    while machine.awaiting_mulligan().is_some() {
        let player = machine.awaiting_mulligan().expect("mulligan player");
        machine.submit(TurnCommand::Mulligan { player, cards: Vec::new() }).expect("keep hand");
    }
    machine
}

/// The deck filler definition: the set-1 fixture when the registry carries
/// it, otherwise the first inkable character in deterministic order.
fn deck_filler(definitions: &[lorcana_core::schema::CardDefinition]) -> CardDefinitionId {
    const SET_ONE_FILLER: &str = "abu-mischievous-monkey";
    if definitions.iter().any(|definition| definition.id.as_str() == SET_ONE_FILLER) {
        return SET_ONE_FILLER.parse().expect("filler id");
    }
    definitions
        .iter()
        .find(|definition| {
            definition.inkable
                && matches!(definition.kind, lorcana_core::schema::CardKind::Character { .. })
        })
        .map(|definition| definition.id.clone())
        .expect("an inkable character to seed the decks")
}

pub(crate) fn deal_to_hand(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinitionId,
) -> CardInstanceId {
    let card = machine.state_mut().create_instance(definition.clone(), player).expect("create");
    machine
        .state_mut()
        .place_card(card, Zone::Hand, player, Visibility::FaceDown, None)
        .expect("deal");
    card
}

pub(crate) fn inkwell(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinitionId,
    count: usize,
) {
    for _ in 0..count {
        let card =
            machine.state_mut().create_instance(definition.clone(), player).expect("ink card");
        machine
            .state_mut()
            .place_card(card, Zone::Inkwell, player, Visibility::FaceDown, None)
            .expect("inkwell");
    }
}

pub(crate) fn pending_bag_entry(machine: &TurnMachine) -> EffectInstanceId {
    match machine.pending_choice() {
        Some(PendingChoice { request: ChoiceRequest::BagAbility { entries }, .. }) => {
            *entries.first().expect("bag entry")
        }
        other => panic!("expected a bag-ability choice, got {other:?}"),
    }
}

pub(crate) fn arrange_in_play(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinitionId,
) -> ObjectInstanceId {
    let card = machine.state_mut().create_instance(definition.clone(), player).expect("create");
    machine
        .state_mut()
        .place_card(card, Zone::Play, player, Visibility::FaceUp, Some(player))
        .expect("enter play");
    machine.state().object_for_instance(card).expect("object")
}

/// Leaves `player` a deck of exactly the kept cards by moving every other
/// deck card into their discard; a bespoke synthetic zone move the drivers
/// cannot express.
pub(crate) fn strip_deck_except(
    scenario: &mut BehaviorScenario,
    player: PlayerId,
    keep: &[CardInstanceId],
) {
    let deck = scenario
        .machine()
        .state()
        .zones
        .cards_in_zone(Zone::Deck, player)
        .expect("deck contents")
        .to_vec();
    for card in deck {
        if keep.contains(&card) {
            continue;
        }
        scenario
            .machine_mut()
            .state_mut()
            .move_card(card, Zone::Discard, player, Visibility::FaceUp, None)
            .expect("strip deck card");
    }
}

/// Moves every card of `player`'s deck into their discard, leaving the deck
/// empty for short-deck arrangements.
pub(crate) fn empty_deck(scenario: &mut BehaviorScenario, player: PlayerId) {
    strip_deck_except(scenario, player, &[]);
}

use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::{Characteristic, EventKind, PaymentPurpose};
use lorcana_core::state::events::ChallengeRole;
use lorcana_core::state::{EventCause, EventRecord};

/// Explicit arranged state for one in-play object.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ObjectArrangement {
    ready: Option<bool>,
    drying: Option<bool>,
    damage: Option<u32>,
}

impl ObjectArrangement {
    pub(crate) const fn new() -> Self {
        Self { ready: None, drying: None, damage: None }
    }

    pub(crate) const fn ready(mut self) -> Self {
        self.ready = Some(true);
        self
    }

    pub(crate) const fn exerted(mut self) -> Self {
        self.ready = Some(false);
        self
    }

    pub(crate) const fn dry(mut self) -> Self {
        self.drying = Some(false);
        self
    }

    pub(crate) const fn drying(mut self) -> Self {
        self.drying = Some(true);
        self
    }

    pub(crate) const fn damage(mut self, damage: u32) -> Self {
        self.damage = Some(damage);
        self
    }
}

/// A deterministic answer to a pending resolution choice.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ChoiceScript {
    Optional(bool),
    Cards(Vec<String>),
    AllCards,
    Players(Vec<PlayerId>),
    Mode(usize),
    Modes(Vec<usize>),
    CostBranch(usize),
    Ordering(Vec<String>),
    ReplacementFirst,
    BagFromSource(String),
    /// The first offered bag entry, for triggers whose source is a
    /// generated effect (an action's floating trigger) rather than an
    /// in-play object.
    FirstBag,
}

impl ChoiceScript {
    pub(crate) const fn accept() -> Self {
        Self::Optional(true)
    }

    pub(crate) const fn decline() -> Self {
        Self::Optional(false)
    }

    pub(crate) fn cards(labels: &[&str]) -> Self {
        Self::Cards(labels.iter().map(|label| (*label).to_owned()).collect())
    }

    pub(crate) fn ordering(labels: &[&str]) -> Self {
        Self::Ordering(labels.iter().map(|label| (*label).to_owned()).collect())
    }

    pub(crate) fn bag_from_source(label: &str) -> Self {
        Self::BagFromSource(label.to_owned())
    }
}

/// A semantic matcher over behavior events after the arrangement watermark.
#[derive(Clone, Debug, Default)]
pub(crate) struct EventExpectation {
    kind: Option<EventKind>,
    source_label: Option<String>,
    cause: Option<EventCause>,
    affected_labels: Vec<String>,
    affected_players: Vec<PlayerId>,
    payment: Option<PaymentPurpose>,
    banished_in_challenge: bool,
    banished_by: Option<String>,
    victim_role: Option<ChallengeRole>,
}

impl EventExpectation {
    pub(crate) const fn new() -> Self {
        Self {
            kind: None,
            source_label: None,
            cause: None,
            affected_labels: Vec::new(),
            affected_players: Vec::new(),
            payment: None,
            banished_in_challenge: false,
            banished_by: None,
            victim_role: None,
        }
    }

    pub(crate) const fn kind(mut self, kind: EventKind) -> Self {
        self.kind = Some(kind);
        self
    }

    pub(crate) fn source(mut self, label: &str) -> Self {
        self.source_label = Some(label.to_owned());
        self
    }

    pub(crate) const fn cause(mut self, cause: EventCause) -> Self {
        self.cause = Some(cause);
        self
    }

    pub(crate) fn affected(mut self, labels: &[&str]) -> Self {
        self.affected_labels = labels.iter().map(|label| (*label).to_owned()).collect();
        self
    }

    pub(crate) fn affecting_players(mut self, players: &[PlayerId]) -> Self {
        self.affected_players = players.to_vec();
        self
    }

    pub(crate) const fn paid_for(mut self, purpose: PaymentPurpose) -> Self {
        self.payment = Some(purpose);
        self
    }

    pub(crate) const fn banished_in_challenge(mut self) -> Self {
        self.banished_in_challenge = true;
        self
    }

    pub(crate) fn banished_by(mut self, label: &str) -> Self {
        self.banished_in_challenge = true;
        self.banished_by = Some(label.to_owned());
        self
    }

    pub(crate) fn with_victim_role(mut self, role: ChallengeRole) -> Self {
        self.banished_in_challenge = true;
        self.victim_role = Some(role);
        self
    }
}

/// Catalog-backed scenario harness for behavior tests.
pub(crate) struct BehaviorScenario {
    machine: TurnMachine,
    card_labels: BTreeMap<String, CardInstanceId>,
    object_labels: BTreeMap<String, ObjectInstanceId>,
    choice_scripts: VecDeque<ChoiceScript>,
    behavior_event_start: usize,
    /// Set by [`run_act`]: the declarative runners script every choice up
    /// front, including offers that only come in later acts, so the pump
    /// tolerates an unconsumed script tail between acts. [`check_expect`]
    /// still fails loudly on entries left at scenario end. Hand-written
    /// tests never go through `run_act`, so they keep the strict per-pump
    /// check.
    defer_unused_scripts: bool,
}

impl BehaviorScenario {
    /// A scenario over one set's registry; set 1 while its tests dominate.
    pub(crate) fn new() -> Self {
        Self::for_set(1)
    }

    /// A scenario over an in-progress set: the lenient registry tolerates
    /// the placeholders of cards this set's tests have not encoded yet.
    pub(crate) fn for_set(set: u16) -> Self {
        Self::for_registry(&load_registry_for_set_lenient(set))
    }

    fn for_registry(registry: &CardRegistry) -> Self {
        let mut machine = machine_with_catalog(registry);
        for player in [PlayerId::new(1), PlayerId::new(2)] {
            let opening: Vec<_> = machine
                .state()
                .zones
                .cards_in_zone(Zone::Hand, player)
                .expect("opening hand")
                .to_vec();
            for card in opening {
                machine
                    .state_mut()
                    .move_card(card, Zone::Deck, player, Visibility::FaceDown, None)
                    .expect("normalize opening hand");
            }
        }
        let behavior_event_start = machine.state().events.log.len();
        Self {
            machine,
            card_labels: BTreeMap::new(),
            object_labels: BTreeMap::new(),
            choice_scripts: VecDeque::new(),
            behavior_event_start,
            defer_unused_scripts: false,
        }
    }

    pub(crate) fn machine(&self) -> &TurnMachine {
        &self.machine
    }

    pub(crate) fn machine_mut(&mut self) -> &mut TurnMachine {
        &mut self.machine
    }

    pub(crate) fn begin_behavior(&mut self) -> &mut Self {
        self.behavior_event_start = self.machine.state().events.log.len();
        self
    }

    pub(crate) fn active_player(&mut self, player: PlayerId) -> &mut Self {
        assert!(
            self.machine.state().players.contains(player),
            "invalid arrangement: unknown active player {player:?}"
        );
        while self.machine.state().players.active() != player {
            self.machine.state_mut().players.advance();
        }
        self.machine.state_mut().turn.active_player = player;
        self.machine.state_mut().turn.phase = lorcana_core::state::TurnPhase::Main;
        self
    }

    pub(crate) fn lore(&mut self, player: PlayerId, amount: u32) -> &mut Self {
        assert!(
            self.machine.state().players.contains(player),
            "invalid arrangement: unknown lore player {player:?}"
        );
        self.machine.state_mut().gain_lore(player, amount).expect("arrange lore");
        self
    }

    pub(crate) fn card_in_hand(
        &mut self,
        label: &str,
        player: PlayerId,
        definition: &str,
    ) -> &mut Self {
        self.place_labeled_card(label, player, definition, Zone::Hand, player);
        self
    }

    pub(crate) fn card_in_deck(
        &mut self,
        label: &str,
        player: PlayerId,
        definition: &str,
    ) -> &mut Self {
        self.place_labeled_card(label, player, definition, Zone::Deck, player);
        self
    }

    pub(crate) fn card_in_discard(
        &mut self,
        label: &str,
        player: PlayerId,
        definition: &str,
    ) -> &mut Self {
        self.place_labeled_card(label, player, definition, Zone::Discard, player);
        self
    }

    pub(crate) fn cards_in_inkwell(
        &mut self,
        player: PlayerId,
        definition: &str,
        count: usize,
    ) -> &mut Self {
        let definition = self.definition(definition);
        for _ in 0..count {
            inkwell(&mut self.machine, player, &definition, 1);
        }
        self
    }

    pub(crate) fn labeled_ink(
        &mut self,
        label: &str,
        player: PlayerId,
        definition: &str,
    ) -> &mut Self {
        self.place_labeled_card(label, player, definition, Zone::Inkwell, player);
        self
    }

    pub(crate) fn card_in_play(
        &mut self,
        label: &str,
        player: PlayerId,
        definition: &str,
    ) -> &mut Self {
        self.place_labeled_card(label, player, definition, Zone::Play, player);
        let card = self.card(label);
        let object = self.machine.state().object_for_instance(card).expect("arranged object");
        self.object_labels.insert(label.to_owned(), object);
        self
    }

    /// Places a location card in play under a label (CR 5.6), preserving
    /// its printed version, move cost, willpower, and lore. A definition
    /// that is not a location refuses the arrangement: the operation
    /// means "a location enters play", and a non-location would only
    /// fail confusingly at the first move or lore read.
    pub(crate) fn location_in_play(
        &mut self,
        label: &str,
        player: PlayerId,
        definition: &str,
    ) -> &mut Self {
        let id = self.definition(definition);
        let is_location =
            self.machine.state().definitions.get(&id).is_some_and(|def| {
                matches!(def.kind, lorcana_core::schema::CardKind::Location { .. })
            });
        assert!(
            is_location,
            "invalid arrangement: {definition} is not a location and cannot be placed as one"
        );
        self.card_in_play(label, player, definition)
    }

    pub(crate) fn arrange_object(
        &mut self,
        label: &str,
        arrangement: ObjectArrangement,
    ) -> &mut Self {
        let object = self.object(label);
        let object_state =
            self.machine.state_mut().objects.get_mut(&object).expect("arranged object state");
        if let Some(ready) = arrangement.ready {
            object_state.ready = ready;
        }
        if let Some(drying) = arrangement.drying {
            object_state.drying = drying;
        }
        if let Some(damage) = arrangement.damage {
            object_state.damage = damage;
        }
        self
    }

    pub(crate) fn script(&mut self, choices: impl IntoIterator<Item = ChoiceScript>) -> &mut Self {
        self.choice_scripts.extend(choices);
        self
    }

    pub(crate) fn play_card(&mut self, label: &str) -> &mut Self {
        self.play_card_with(label, None, None)
    }

    pub(crate) fn play_card_with(
        &mut self,
        label: &str,
        option: Option<usize>,
        shift_target: Option<ObjectInstanceId>,
    ) -> &mut Self {
        let card = self.card(label);
        self.machine
            .submit(TurnCommand::PlayCard { card, option, shift_target, enter_exerted: false })
            .expect("scenario card play should be legal");
        self.pump().expect("card play resolution");
        self
    }

    pub(crate) fn activate_ability(&mut self, label: &str, ability: &str) -> &mut Self {
        let object = self.object(label);
        let ability = AbilityId::new(ability).expect("ability id syntax");
        self.machine
            .submit(TurnCommand::ActivateAbility { object, ability })
            .expect("scenario ability activation should be legal");
        self.pump().expect("ability resolution");
        self
    }

    pub(crate) fn quest(&mut self, label: &str) -> &mut Self {
        let object = self.object(label);
        self.machine.submit(TurnCommand::Quest { object }).expect("scenario quest should be legal");
        self.pump().expect("quest resolution");
        self
    }

    pub(crate) fn challenge(&mut self, challenger: &str, defender: &str) -> &mut Self {
        let challenger = self.object(challenger);
        let defender = self.object(defender);
        self.machine
            .submit(TurnCommand::Challenge { challenger, defender })
            .expect("scenario challenge should be legal");
        self.pump().expect("challenge resolution");
        self
    }

    /// Moves the labelled character to the labelled location through the
    /// real turn action (CR 4.7.1–4.7.5): the location's move cost is
    /// paid from ready ink, the location relation is set, and the move
    /// event (with any arrival triggers it queues) resolves before this
    /// returns.
    pub(crate) fn move_to_location(&mut self, character: &str, location: &str) -> &mut Self {
        let character = self.object(character);
        let location = self.object(location);
        self.machine
            .submit(TurnCommand::MoveCharacterToLocation { character, location })
            .expect("scenario move should be legal");
        self.pump().expect("move resolution");
        self
    }

    pub(crate) fn end_turn(&mut self, player: PlayerId) -> &mut Self {
        self.machine
            .submit(TurnCommand::EndTurn { player })
            .expect("scenario end turn should be legal");
        self.pump().expect("end-turn resolution");
        self
    }

    pub(crate) fn expect_command_rejected(&mut self, command: TurnCommand) -> ActionRejection {
        let before = self.machine.state().clone();
        let error = self.machine.submit(command).expect_err("command should be rejected");
        assert_eq!(*self.machine.state(), before, "rejected command changed game state");
        match error {
            TurnError::Rejected(rejection) => rejection,
            other => panic!("expected a validation rejection, got {other:?}"),
        }
    }

    pub(crate) fn pump(&mut self) -> Result<(), String> {
        for _ in 0..100 {
            let Some(pending) = self.machine.pending_choice() else {
                if self.choice_scripts.is_empty() || self.defer_unused_scripts {
                    return Ok(());
                }
                return Err(format!("unused choice scripts: {:?}", self.choice_scripts));
            };
            let script = self
                .choice_scripts
                .pop_front()
                .ok_or_else(|| format!("unscripted pending choice: {:?}", pending.request))?;
            self.apply_choice(&pending.request, &script)?;
        }
        Err("resolution pump exceeded 100 pending choices".to_owned())
    }

    pub(crate) fn expect_in_zone(&self, label: &str, zone: Zone, owner: PlayerId) -> &Self {
        let card = self.card(label);
        let cards = self.machine.state().zones.cards_in_zone(zone, owner).expect("zone contents");
        assert!(cards.contains(&card), "expected {label} ({card:?}) in {zone:?} for {owner:?}");
        self
    }

    pub(crate) fn expect_in_play(&self, label: &str, controller: PlayerId) -> &Self {
        let object = self.object(label);
        let state = self.machine.state().objects.get(&object).expect("object in play");
        assert_eq!(state.controller, controller, "unexpected controller for {label}");
        self
    }

    /// Asserts the engine's effective location membership (CR 4.7.4): the
    /// labelled character's recorded location is exactly the labelled
    /// location. A label that identifies a non-location can never satisfy
    /// the relation, so the membership check itself fails loudly.
    pub(crate) fn expect_at_location(&self, label: &str, location: &str) -> &Self {
        let character = self.object(label);
        let destination = self.object(location);
        let state =
            self.machine.state().objects.get(&character).unwrap_or_else(|| {
                panic!("label {label} does not identify a current in-play object")
            });
        assert_eq!(
            state.at_location,
            Some(destination),
            "expected {label} to be at {location} ({destination:?})"
        );
        self
    }

    pub(crate) fn expect_not_in_zone(&self, label: &str, zone: Zone, owner: PlayerId) -> &Self {
        let card = self.card(label);
        let cards = self.machine.state().zones.cards_in_zone(zone, owner).expect("zone contents");
        assert!(
            !cards.contains(&card),
            "expected {label} ({card:?}) outside {zone:?} for {owner:?}"
        );
        self
    }

    pub(crate) fn expect_zone_count(&self, zone: Zone, owner: PlayerId, count: usize) -> &Self {
        let cards = self.machine.state().zones.cards_in_zone(zone, owner).expect("zone contents");
        assert_eq!(cards.len(), count, "unexpected {zone:?} count for {owner:?}: {cards:?}");
        self
    }

    pub(crate) fn expect_object_state(
        &self,
        label: &str,
        ready: bool,
        drying: bool,
        damage: u32,
    ) -> &Self {
        let object = self.object(label);
        let state =
            self.machine.state().objects.get(&object).unwrap_or_else(|| {
                panic!("label {label} does not identify a current in-play object")
            });
        assert_eq!(
            (state.ready, state.drying, state.damage),
            (ready, drying, damage),
            "unexpected object state for {label}"
        );
        self
    }

    pub(crate) fn expect_lore(&self, player: PlayerId, lore: u32) -> &Self {
        assert_eq!(self.machine.state().lore_of(player).expect("lore"), lore);
        self
    }

    /// Asserts the labelled location's effective lore value (CR 5.6.5).
    /// The label must identify a location: a non-location label would
    /// read some other kind's lore and could pass vacuously, so the
    /// arrangement kind is checked first.
    pub(crate) fn expect_location_lore(&self, label: &str, amount: u32) -> &Self {
        let object = self.object(label);
        let definition =
            self.machine.state().definition_of_object(object).unwrap_or_else(|| {
                panic!("label {label} does not identify a current in-play object")
            });
        assert!(
            matches!(definition.kind, lorcana_core::schema::CardKind::Location { .. }),
            "invalid expectation: {label} is not a location and carries no location lore"
        );
        let lore = self
            .machine
            .state()
            .effective_characteristic(object, Characteristic::Lore)
            .expect("location lore");
        let expected = i32::try_from(amount).expect("lore amount fits the signed read");
        assert_eq!(lore, expected, "unexpected lore for {label}");
        self
    }

    pub(crate) fn expect_characteristic(
        &self,
        label: &str,
        characteristic: Characteristic,
        value: i32,
    ) -> &Self {
        let object = self.object(label);
        assert_eq!(
            self.machine
                .state()
                .effective_characteristic(object, characteristic)
                .expect("characteristic"),
            value,
            "unexpected {characteristic:?} for {label}"
        );
        self
    }

    pub(crate) fn expect_keyword(&self, label: &str, kind: KeywordKind, present: bool) -> &Self {
        let object = self.object(label);
        assert_eq!(
            self.machine.state().has_keyword(object, kind).expect("keyword"),
            present,
            "unexpected keyword {kind:?} presence for {label}"
        );
        self
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "builders are consumed into semantic matchers"
    )]
    pub(crate) fn expect_behavior_event(&self, expectation: EventExpectation) -> &Self {
        assert!(
            self.behavior_events().iter().any(|event| self.event_matches(event, &expectation)),
            "missing behavior event matching {expectation:?}; events: {:?}",
            self.behavior_events()
        );
        self
    }

    pub(crate) fn expect_event_order(&self, kinds: &[EventKind]) -> &Self {
        let mut events = self.behavior_events().iter().map(|event| event.kind);
        for expected in kinds {
            assert!(
                events.any(|kind| kind == *expected),
                "missing {expected:?} in behavior event order; events: {:?}",
                self.behavior_events().iter().map(|event| event.kind).collect::<Vec<_>>()
            );
        }
        self
    }

    pub(crate) fn behavior_events(&self) -> &[EventRecord] {
        &self.machine.state().events.log[self.behavior_event_start..]
    }

    fn definition(&self, definition: &str) -> CardDefinitionId {
        let id: CardDefinitionId = definition.parse().expect("card definition id syntax");
        assert!(
            self.machine.state().definitions.contains_key(&id),
            "invalid arrangement: unknown card definition {definition}"
        );
        id
    }

    fn place_labeled_card(
        &mut self,
        label: &str,
        player: PlayerId,
        definition: &str,
        zone: Zone,
        zone_owner: PlayerId,
    ) {
        assert!(!self.card_labels.contains_key(label), "duplicate arrangement label {label}");
        assert!(
            self.machine.state().players.contains(player),
            "invalid arrangement: unknown player {player:?} for {label}"
        );
        assert!(
            self.machine.state().players.contains(zone_owner),
            "invalid arrangement: unknown zone owner {zone_owner:?} for {label}"
        );
        let definition = self.definition(definition);
        let visibility = match zone {
            Zone::Play | Zone::Discard => Visibility::FaceUp,
            Zone::Hand | Zone::Deck | Zone::Inkwell => Visibility::FaceDown,
            Zone::Bag => panic!("invalid arrangement: cards cannot be arranged in the bag"),
        };
        let controller = (zone == Zone::Play).then_some(player);
        let card = self
            .machine
            .state_mut()
            .create_instance(definition, player)
            .expect("create arranged card");
        self.machine
            .state_mut()
            .place_card(card, zone, zone_owner, visibility, controller)
            .unwrap_or_else(|error| panic!("invalid arrangement for {label}: {error:?}"));
        self.card_labels.insert(label.to_owned(), card);
    }

    pub(crate) fn card(&self, label: &str) -> CardInstanceId {
        *self.card_labels.get(label).unwrap_or_else(|| panic!("unknown card label {label}"))
    }

    pub(crate) fn object(&self, label: &str) -> ObjectInstanceId {
        if let Some(object) = self.object_labels.get(label) {
            return *object;
        }
        let card = self.card(label);
        self.machine
            .state()
            .object_for_instance(card)
            .unwrap_or_else(|| panic!("label {label} does not identify an in-play object"))
    }

    fn object_label(&self, object: ObjectInstanceId) -> Option<&str> {
        self.object_labels
            .iter()
            .find_map(|(label, candidate)| (*candidate == object).then_some(label.as_str()))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the dispatcher is exhaustive over every choice kind"
    )]
    fn apply_choice(
        &mut self,
        request: &ChoiceRequest,
        script: &ChoiceScript,
    ) -> Result<(), String> {
        match (request, script) {
            (ChoiceRequest::Optional, ChoiceScript::Optional(answer)) => {
                let answer =
                    if *answer { OptionalAnswer::Accepted } else { OptionalAnswer::Declined };
                self.machine
                    .submit_optional(answer)
                    .map_err(|error| format!("optional answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::Cards { candidates, .. }, ChoiceScript::Cards(labels)) => {
                let cards = labels
                    .iter()
                    .map(|label| self.labeled_candidate(label, candidates))
                    .collect::<Result<Vec<_>, _>>()?;
                self.machine
                    .submit_cards(&cards)
                    .map_err(|error| format!("card answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::Cards { candidates, .. }, ChoiceScript::AllCards) => self
                .machine
                .submit_cards(candidates)
                .map_err(|error| format!("all-card answer rejected: {error:?}"))
                .map(|_| ()),
            (ChoiceRequest::Players { candidates, .. }, ChoiceScript::Players(players)) => {
                for player in players {
                    if !candidates.contains(player) {
                        return Err(format!(
                            "player {player:?} is not a candidate in {candidates:?}"
                        ));
                    }
                }
                self.machine
                    .submit_players(players)
                    .map_err(|error| format!("player answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::Mode { mode_count }, ChoiceScript::Mode(index)) => {
                if index >= mode_count {
                    return Err(format!("mode index {index} outside {mode_count} modes"));
                }
                self.machine
                    .submit_mode(*index)
                    .map_err(|error| format!("mode answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::Modes { mode_count, .. }, ChoiceScript::Modes(indices)) => {
                if indices.iter().any(|index| index >= mode_count) {
                    return Err(format!("mode indices {indices:?} outside {mode_count} modes"));
                }
                self.machine
                    .submit_modes(indices)
                    .map_err(|error| format!("modes answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::CostBranch { branch_count }, ChoiceScript::CostBranch(index)) => {
                if index >= branch_count {
                    return Err(format!("cost branch {index} outside {branch_count} branches"));
                }
                self.machine
                    .submit_cost_branch(*index)
                    .map_err(|error| format!("cost-branch answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::Ordering { cards }, ChoiceScript::Ordering(labels)) => {
                let ordered = labels
                    .iter()
                    .map(|label| self.labeled_candidate(label, cards))
                    .collect::<Result<Vec<_>, _>>()?;
                self.machine
                    .submit_ordering(&ordered)
                    .map_err(|error| format!("ordering answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::Replacement { options }, ChoiceScript::ReplacementFirst) => {
                let replacement = *options
                    .first()
                    .ok_or_else(|| "replacement choice had no options".to_owned())?;
                self.machine
                    .submit_replacement(replacement)
                    .map_err(|error| format!("replacement answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::BagAbility { entries }, ChoiceScript::FirstBag) => {
                let entry = *entries
                    .first()
                    .ok_or_else(|| format!("the bag choice offered no entries: {entries:?}"))?;
                self.machine
                    .submit_bag_ability(entry)
                    .map_err(|error| format!("bag answer rejected: {error:?}"))
                    .map(|_| ())
            }
            (ChoiceRequest::BagAbility { entries }, ChoiceScript::BagFromSource(label)) => {
                let object = self.object(label);
                let matching: Vec<_> = entries
                    .iter()
                    .copied()
                    .filter(|entry| {
                        self.machine.state().players.all().iter().any(|player| {
                            self.machine
                                .state()
                                .zones
                                .bag(*player)
                                .ok()
                                .and_then(|entries| {
                                    entries.iter().find(|bag| bag.effect_id == *entry)
                                })
                                .is_some_and(|bag| bag.context.source == Some(object))
                        })
                    })
                    .collect();
                let [entry] = matching.as_slice() else {
                    let source = self.object_label(object).unwrap_or(label);
                    return Err(format!(
                        "bag source {source} matched {} entries among {entries:?}",
                        matching.len()
                    ));
                };
                self.machine
                    .submit_bag_ability(*entry)
                    .map_err(|error| format!("bag answer rejected: {error:?}"))
                    .map(|_| ())
            }
            _ => Err(format!("choice script {script:?} does not match pending choice {request:?}")),
        }
    }

    fn labeled_candidate(
        &self,
        label: &str,
        candidates: &[CardInstanceId],
    ) -> Result<CardInstanceId, String> {
        let card = self.card(label);
        if candidates.contains(&card) {
            return Ok(card);
        }
        Err(format!("label {label} ({card:?}) is not a candidate in {candidates:?}"))
    }

    fn event_matches(&self, event: &EventRecord, expectation: &EventExpectation) -> bool {
        if expectation.kind.is_some_and(|kind| event.kind != kind) {
            return false;
        }
        if expectation.cause.is_some_and(|cause| event.cause != cause) {
            return false;
        }
        if let Some(label) = &expectation.source_label {
            if event.source != Some(self.object(label)) {
                return false;
            }
        }
        if !expectation
            .affected_players
            .iter()
            .all(|player| event.affected_players.contains(player))
        {
            return false;
        }
        if let Some(purpose) = expectation.payment {
            if event.payment.map(|payment| payment.purpose) != Some(purpose) {
                return false;
            }
        }
        if expectation.banished_in_challenge && event.challenge.is_none() {
            return false;
        }
        if let Some(label) = &expectation.banished_by {
            if event.challenge.map(|mark| mark.banisher) != Some(self.object(label)) {
                return false;
            }
        }
        if let Some(role) = expectation.victim_role {
            if event.challenge.map(|mark| mark.victim_role) != Some(role) {
                return false;
            }
        }
        expectation
            .affected_labels
            .iter()
            .all(|label| event.affected_cards.contains(&self.card(label)))
    }
}

/// The shared declarative-scenario interpreter.
///
/// The scenario runner (`behavior_scenarios.rs`) and the family runner
/// (`scenario_families.rs`) drive scenarios through these functions, so a
/// scenario — bespoke or family-instantiated — plays through exactly one
/// interpretation of the closed `Setup`/`Choice`/`Act`/`Expect` vocabulary.
pub(crate) fn pid(id: u8) -> PlayerId {
    PlayerId::new(u64::from(id))
}

pub(crate) fn choice_script(choice: &Choice) -> ChoiceScript {
    match choice {
        Choice::Accept => ChoiceScript::accept(),
        Choice::Decline => ChoiceScript::decline(),
        Choice::Cards(labels) => {
            ChoiceScript::cards(&labels.iter().map(String::as_str).collect::<Vec<_>>())
        }
        Choice::Players(players) => {
            ChoiceScript::Players(players.iter().map(|player| pid(*player)).collect())
        }
        Choice::Ordering(labels) => {
            ChoiceScript::ordering(&labels.iter().map(String::as_str).collect::<Vec<_>>())
        }
        Choice::BagFromSource(label) => ChoiceScript::bag_from_source(label),
        Choice::Mode(index) => ChoiceScript::Mode(*index),
    }
}

pub(crate) fn apply_setup(scenario: &mut BehaviorScenario, setup: &Setup) {
    match setup {
        Setup::InHand { label, player, card } => {
            scenario.card_in_hand(label, pid(*player), card);
        }
        Setup::InPlay { label, player, card } => {
            scenario.card_in_play(label, pid(*player), card);
        }
        Setup::LocationInPlay { label, player, card } => {
            scenario.location_in_play(label, pid(*player), card);
        }
        Setup::InDiscard { label, player, card } => {
            scenario.card_in_discard(label, pid(*player), card);
        }
        Setup::InDeck { label, player, card } => {
            scenario.card_in_deck(label, pid(*player), card);
        }
        Setup::Inkwell { player, card, count } => {
            scenario.cards_in_inkwell(pid(*player), card, usize::try_from(*count).expect("count"));
        }
        Setup::Arrangement { label, ready, drying, damage } => {
            let mut arrangement = ObjectArrangement::new().damage(*damage);
            if let Some(ready) = ready {
                arrangement = if *ready { arrangement.ready() } else { arrangement.exerted() };
            }
            if let Some(drying) = drying {
                arrangement = if *drying { arrangement.drying() } else { arrangement.dry() };
            }
            scenario.arrange_object(label, arrangement);
        }
        Setup::ActivePlayer(id) => {
            scenario.active_player(pid(*id));
        }
        Setup::Lore { player, amount } => {
            scenario.lore(pid(*player), *amount);
        }
    }
}

pub(crate) fn run_act(scenario: &mut BehaviorScenario, act: &Act) {
    // Declarative scenarios script every choice up front, including offers
    // that only come in later acts, so the pump tolerates an unconsumed
    // script tail between acts; [`check_expect`] fails loudly on entries
    // left at scenario end. Handwritten tests never go through `run_act`,
    // so they keep the strict per-pump check.
    scenario.defer_unused_scripts = true;
    match act {
        Act::Play(label) => {
            scenario.play_card(label);
        }
        Act::Quest(label) => {
            scenario.quest(label);
        }
        Act::Challenge { challenger, defender } => {
            scenario.challenge(challenger, defender);
        }
        Act::Activate { label, ability } => {
            scenario.activate_ability(label, ability);
        }
        Act::MoveToLocation { character, location } => {
            scenario.move_to_location(character, location);
        }
        Act::EndTurn(id) => {
            scenario.end_turn(pid(*id));
        }
    }
}

pub(crate) fn check_expect(scenario: &BehaviorScenario, expect: &Expect) {
    // The declarative runners reach this after every act, so a choice script
    // left unconsumed here was never offered by the engine: a real mismatch,
    // reported as loudly as the per-pump check is for handwritten runs.
    assert!(
        scenario.choice_scripts.is_empty(),
        "unused choice scripts: {:?}",
        scenario.choice_scripts
    );
    match expect {
        Expect::InZone { label, zone, owner } => {
            scenario.expect_in_zone(label, *zone, pid(*owner));
        }
        Expect::InPlay { label, controller } => {
            scenario.expect_in_play(label, pid(*controller));
        }
        Expect::AtLocation { label, location } => {
            scenario.expect_at_location(label, location);
        }
        Expect::ObjectState { label, ready, drying, damage } => {
            scenario.expect_object_state(label, *ready, *drying, *damage);
        }
        Expect::Lore { player, amount } => {
            scenario.expect_lore(pid(*player), *amount);
        }
        Expect::LocationLore { label, amount } => {
            scenario.expect_location_lore(label, *amount);
        }
        Expect::Keyword { label, kind, present } => {
            scenario.expect_keyword(label, *kind, *present);
        }
        Expect::Characteristic { label, which, value } => {
            scenario.expect_characteristic(label, *which, *value);
        }
        Expect::Event(event) => {
            let expectation = EventExpectation::new()
                .kind(event.kind)
                .affected(&event.affected.iter().map(String::as_str).collect::<Vec<_>>());
            let expectation = match &event.source {
                Some(label) => expectation.source(label),
                None => expectation,
            };
            scenario.expect_behavior_event(expectation);
        }
    }
}
