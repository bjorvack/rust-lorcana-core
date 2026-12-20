//! The wasm facade for the JS client: the deterministic engine, deck
//! legality, and the legal-action surface, exposed over JSON.
//!
//! Every method takes and returns JSON strings — the JS side never needs a
//! wasm-aware serializer, and the same payloads the arena records are the
//! payloads the client sees. One build serves node and browser
//! (`wasm-pack build --target nodejs` or `--target web`).

#![allow(clippy::wildcard_imports)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use lorcana_arena::{
    apply, enumerate as enumerate_actions, Agent, HeuristicAgent, Knowledge, LegalAction,
    RandomAgent,
};
use lorcana_core::resolution::ChoiceRequest;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Ink};
use lorcana_core::state::events::EventRecord;
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnMachine;

/// One seat specification: the player and its decklist.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SeatSpec {
    /// The player's numeric id.
    pub player: u64,
    /// The decklist, in definition IDs.
    pub deck: Vec<String>,
    /// The deck's declared inks, honored by deck validation. Game setup
    /// derives inks from the definitions themselves; callers that omit
    /// the declaration get the empty set (every non-exempt card then
    /// trips the ink-color diagnostic).
    #[serde(default)]
    pub inks: Vec<Ink>,
}

/// A live game session driven from JS.
#[wasm_bindgen]
pub struct Session {
    machine: TurnMachine,
    definitions: Vec<CardDefinition>,
    decks: BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    knowledge: Knowledge,
    agents: BTreeMap<u64, Box<dyn Agent>>,
    /// The last delivered trained-model weights, so `set_agent("trained")`
    /// can re-attach without the client re-fetching the model.
    trained_weights: Option<Vec<u8>>,
}

/// The events committed after a cursor, in commit order.
#[derive(Serialize)]
struct EventTail<'a> {
    /// The cursor to read from next: the last delivered event's identifier.
    cursor: u64,
    /// The committed events after the requested cursor.
    events: Vec<&'a EventRecord>,
}

/// One queued triggered effect in the public resolution bag (CR 7.1.2.1).
#[derive(Serialize)]
struct PendingBagEntryView {
    /// The queued work's effect instance.
    effect_id: u64,
    /// The player whose bag holds the entry.
    controller: u64,
    /// The object whose ability queued the work, when one exists.
    source: Option<u64>,
    /// The card that triggered the ability, when one exists.
    trigger_card: Option<u64>,
    /// The ability's name, when it carries one.
    name: Option<String>,
    /// `"ability"` for a triggered ability, `"effect"` for a bare effect.
    kind: &'static str,
}

/// The decision the machine waits on, for the client's choice panel.
#[derive(Serialize)]
struct PendingDecisionView {
    /// What is being decided.
    request: ChoiceRequest,
    /// Who decides.
    chooser: u64,
    /// The object whose ability or effect asked for the decision.
    source: Option<u64>,
}

/// The ordered public bag and the pending decision, if any.
#[derive(Serialize)]
struct PendingView {
    /// The pending triggered effects, in bag order.
    bag: Vec<PendingBagEntryView>,
    /// The pending decision, or `null` when the machine awaits a command.
    decision: Option<PendingDecisionView>,
}

fn parse<T: serde::de::DeserializeOwned>(json: &str, what: &str) -> Result<T, JsValue> {
    serde_json::from_str(json)
        .map_err(|error| JsValue::from_str(&format!("invalid {what}: {error}")))
}

fn into_js<T: Serialize>(value: &T) -> Result<String, JsValue> {
    serde_json::to_string(value)
        .map_err(|error| JsValue::from_str(&format!("serialize error: {error}")))
}

/// Creates a session: shuffles and deals both decks (CR 2.2.1) and waits
/// for the first mulligan decision.
///
/// # Errors
///
/// Returns an error string when any JSON payload is invalid, a definition
/// is missing, or setup fails (including unencoded placeholders).
#[wasm_bindgen]
pub fn new_game(seed: u64, seats_json: &str, definitions_json: &str) -> Result<Session, JsValue> {
    let seats: Vec<SeatSpec> = parse(seats_json, "seats")?;
    let definitions: Vec<CardDefinition> = parse(definitions_json, "definitions")?;
    let players: Vec<Player> =
        seats.iter().map(|seat| Player::new(PlayerId::new(seat.player))).collect();
    let mut decks: BTreeMap<PlayerId, Vec<CardDefinitionId>> = BTreeMap::new();
    for seat in &seats {
        let ids: Result<Vec<CardDefinitionId>, _> =
            seat.deck.iter().map(|slug| slug.parse::<CardDefinitionId>()).collect();
        decks.insert(
            PlayerId::new(seat.player),
            ids.map_err(|error| JsValue::from_str(&format!("invalid deck id: {error}")))?,
        );
    }
    let machine = TurnMachine::setup(seed, &players, definitions.iter().cloned(), &decks)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let knowledge = Knowledge::from_definitions(machine.state().definitions.values());
    Ok(Session {
        machine,
        definitions,
        decks,
        knowledge,
        agents: BTreeMap::new(),
        trained_weights: None,
    })
}

#[wasm_bindgen]
impl Session {
    /// The seat the machine waits on, or `null` when the game has ended.
    #[must_use]
    pub fn awaiting(&self) -> Option<u64> {
        if let Some(player) = self.machine.awaiting_mulligan() {
            return Some(player.get());
        }
        if let Some(pending) = self.machine.pending_choice() {
            return Some(pending.chooser.get());
        }
        if self.machine.state().result.is_some() {
            None
        } else {
            Some(self.machine.state().players.active().get())
        }
    }

    /// The redacted view for one seat, as JSON.
    ///
    /// # Errors
    ///
    /// Returns an error string for an unknown player or a serialization
    /// failure.
    #[wasm_bindgen(js_name = viewFor)]
    pub fn view_for(&self, player: u64) -> Result<String, JsValue> {
        self.machine
            .state()
            .view_for(PlayerId::new(player))
            .map_err(|error| JsValue::from_str(&error.to_string()))
            .and_then(|view| into_js(&view))
    }

    /// The legal actions for the awaiting seat, as JSON.
    ///
    /// # Errors
    ///
    /// Returns an error string on a serialization failure.
    #[wasm_bindgen]
    pub fn enumerate(&self) -> Result<String, JsValue> {
        into_js(&enumerate_actions(&self.machine))
    }

    /// Submits one enumerated action.
    ///
    /// # Errors
    ///
    /// Returns an error string when the JSON is invalid or the engine
    /// rejects the action (CR 1.7.6: nothing changed).
    #[wasm_bindgen]
    pub fn submit(&mut self, action_json: &str) -> Result<(), JsValue> {
        let action: LegalAction = parse(action_json, "action")?;
        apply(&mut self.machine, &action)
            .map(|_| ())
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// The recorded game result, or `null` while the game runs.
    ///
    /// # Errors
    ///
    /// Returns an error string on a serialization failure.
    #[wasm_bindgen]
    pub fn result(&self) -> Result<Option<String>, JsValue> {
        self.machine.state().result.map(|result| into_js(&result)).transpose()
    }

    /// The public card knowledge for UI hints, as JSON.
    ///
    /// # Errors
    ///
    /// Returns an error string on a serialization failure.
    #[wasm_bindgen]
    pub fn knowledge(&self) -> Result<String, JsValue> {
        into_js(&self.knowledge)
    }

    /// The loaded definitions, as JSON.
    ///
    /// # Errors
    ///
    /// Returns an error string on a serialization failure.
    #[wasm_bindgen]
    pub fn definitions(&self) -> Result<String, JsValue> {
        into_js(&self.definitions)
    }

    /// The seat decklists, as JSON.
    ///
    /// # Errors
    ///
    /// Returns an error string on a serialization failure.
    #[wasm_bindgen]
    pub fn decks(&self) -> Result<String, JsValue> {
        into_js(&self.decks)
    }

    /// The turn number and active player, as JSON.
    ///
    /// # Errors
    ///
    /// Returns an error string on a serialization failure.
    #[wasm_bindgen]
    pub fn turn_state(&self) -> Result<String, JsValue> {
        into_js(&self.machine.state().turn)
    }

    /// The events committed after `cursor`, as JSON:
    /// `{ "cursor": u64, "events": [EventRecord...] }`. The returned cursor
    /// is the last delivered event's identifier; the next read continues
    /// from it. The event log is append-only and event identifiers are
    /// monotonic, so a cursor beyond the log is a broken client: the call
    /// fails with a diagnostic instead of returning an empty or fabricated
    /// batch.
    ///
    /// # Errors
    ///
    /// Returns an error string for a cursor beyond the log or a
    /// serialization failure.
    #[wasm_bindgen(js_name = eventsSince)]
    pub fn events_since(&self, cursor: u64) -> Result<String, JsValue> {
        let log = &self.machine.state().events.log;
        let last = log.last().map_or(0, |event| event.id.get());
        if cursor > last {
            return Err(JsValue::from_str(&format!(
                "unknown event cursor {cursor}: the log ends at {last}"
            )));
        }
        let events: Vec<&EventRecord> =
            log.iter().filter(|event| event.id.get() > cursor).collect();
        let tail =
            EventTail { cursor: events.last().map_or(cursor, |event| event.id.get()), events };
        into_js(&tail)
    }

    /// The ordered public bag and the pending decision, as JSON:
    /// `{ "bag": [...], "decision": {...} | null }`. The bag lists the
    /// pending triggered effects in bag order — each player's entries in
    /// insertion order, players in turn order from the active player — with
    /// their source references (CR 7.1.2.1), identically for every viewer.
    /// The decision describes what is being decided (kind, chooser, source)
    /// and is `null` when the machine awaits a command, not an answer.
    ///
    /// # Errors
    ///
    /// Returns an error string when a bag or decision read fails or a
    /// serialization failure.
    #[wasm_bindgen(js_name = pendingView)]
    pub fn pending_view(&self) -> Result<String, JsValue> {
        let state = self.machine.state();
        let order = state.players.all();
        let active = state.players.active();
        let start = order.iter().position(|player| *player == active).unwrap_or(0);
        let mut bag = Vec::new();
        for offset in 0..order.len() {
            let player = order[(start + offset) % order.len()];
            let entries =
                state.zones.bag(player).map_err(|error| JsValue::from_str(&error.to_string()))?;
            for entry in entries {
                let (name, kind) = match &entry.payload {
                    lorcana_core::state::QueuedPayload::Ability(ability) => {
                        (ability.name.clone(), "ability")
                    }
                    lorcana_core::state::QueuedPayload::Effect(_) => (None, "effect"),
                };
                bag.push(PendingBagEntryView {
                    effect_id: entry.effect_id.get(),
                    controller: entry.context.controller.get(),
                    source: entry.context.source.map(lorcana_core::state::ObjectInstanceId::get),
                    trigger_card: entry
                        .context
                        .triggering_card
                        .map(lorcana_core::state::CardInstanceId::get),
                    name,
                    kind,
                });
            }
        }
        let decision = self
            .machine
            .pending_decision()
            .map_err(|error| JsValue::from_str(&error.to_string()))?
            .map(|decision| PendingDecisionView {
                request: decision.request,
                chooser: decision.chooser.get(),
                source: decision.source.map(lorcana_core::state::ObjectInstanceId::get),
            });
        into_js(&PendingView { bag, decision })
    }

    /// Attaches a registered arena agent to a seat. The registered agents
    /// are `"random"` (seeded per seat from the game seed) and
    /// `"heuristic"`. Re-attaching replaces the seat's agent.
    ///
    /// # Errors
    ///
    /// Returns an error string for an unknown player or an unknown agent
    /// name, listing the registered agents.
    #[wasm_bindgen]
    pub fn set_agent(&mut self, player: u64, agent: &str) -> Result<(), JsValue> {
        let player_id = PlayerId::new(player);
        let state = self.machine.state();
        if !state.players.contains(player_id) {
            return Err(JsValue::from_str(&format!("unknown player {player}")));
        }
        let seat = state.players.all().iter().position(|id| *id == player_id).unwrap_or(0);
        let seed = state.seed;
        let built: Box<dyn Agent> = match agent {
            "random" => Box::new(RandomAgent::new(seed, seat)),
            "heuristic" => Box::new(HeuristicAgent::new()),
            "trained" => {
                let Some(weights) = &self.trained_weights else {
                    return Err(JsValue::from_str(
                        "the trained agent needs its model weights; deliver them with setAgentModel",
                    ));
                };
                Box::new(self.build_trained_agent(player, weights)?)
            }
            other => {
                return Err(JsValue::from_str(&format!(
                    "unknown agent `{other}`; registered agents: trained, heuristic, random"
                )));
            }
        };
        self.agents.insert(player, built);
        Ok(())
    }

    /// Delivers trained-model weights and attaches the trained agent to
    /// `player`. The bytes are the committed burnpack artifact
    /// (`crates/lorcana-nn/assets/trained/model.bpk`); their embedded
    /// vocabulary and feature-schema bindings are verified against this
    /// game's definitions before any decision is made.
    ///
    /// # Errors
    ///
    /// Returns an error string for an unknown player or when the model
    /// bytes fail the binding verification.
    #[wasm_bindgen]
    pub fn set_agent_model(&mut self, player: u64, weights: &[u8]) -> Result<(), JsValue> {
        let player_id = PlayerId::new(player);
        let state = self.machine.state();
        if !state.players.contains(player_id) {
            return Err(JsValue::from_str(&format!("unknown player {player}")));
        }
        let built = self.build_trained_agent(player, weights)?;
        self.trained_weights = Some(weights.to_vec());
        self.agents.insert(player, Box::new(built));
        Ok(())
    }

    fn build_trained_agent(
        &self,
        player: u64,
        weights: &[u8],
    ) -> Result<lorcana_nn::TrainedAgent, JsValue> {
        let definitions: BTreeMap<CardDefinitionId, CardDefinition> = self
            .definitions
            .iter()
            .map(|definition| (definition.id.clone(), definition.clone()))
            .collect();
        lorcana_nn::TrainedAgent::load_from_bytes(weights, &definitions)
            .map_err(|error| JsValue::from_str(&format!("seat {player}: {error}")))
    }

    /// Applies exactly one decision for the awaiting agent-controlled seat
    /// and returns the seat that acted. A seat without an agent — a human
    /// seat, or any seat before `set_agent` — fails loudly.
    ///
    /// # Errors
    ///
    /// Returns an error string when the game has ended, the awaiting seat
    /// has no agent, the seat has no legal actions, or the engine rejects
    /// the agent's action.
    #[wasm_bindgen]
    pub fn auto_step(&mut self) -> Result<u64, JsValue> {
        if self.machine.state().result.is_some() {
            return Err(JsValue::from_str("the game has ended"));
        }
        let Some(actor) = self.awaiting() else {
            return Err(JsValue::from_str("the game has ended"));
        };
        if !self.agents.contains_key(&actor) {
            return Err(JsValue::from_str(&format!(
                "seat {actor} has no agent; attach one with setAgent"
            )));
        }
        let legal = enumerate_actions(&self.machine);
        if legal.is_empty() {
            return Err(JsValue::from_str(&format!("seat {actor} has no legal actions")));
        }
        let actor_id = PlayerId::new(actor);
        let chosen = {
            let agent = self
                .agents
                .get_mut(&actor)
                .ok_or_else(|| JsValue::from_str(&format!("seat {actor} has no agent")))?;
            let view = self
                .machine
                .state()
                .view_for(actor_id)
                .map_err(|error| JsValue::from_str(&error.to_string()))?;
            let own_deck = self.decks.get(&actor_id).cloned().unwrap_or_default();
            agent.decide(&view, &own_deck, &self.knowledge, &legal)
        };
        let Some(action) = legal.get(chosen) else {
            return Err(JsValue::from_str(&format!(
                "agent chose index {chosen} beyond {} legal actions",
                legal.len()
            )));
        };
        apply(&mut self.machine, action).map_err(|error| JsValue::from_str(&error.to_string()))?;
        Ok(actor)
    }
}

/// Validates decklists against a format snapshot, entirely in the client.
///
/// The snapshot is the committed `fixtures/formats/<format>.ron` content;
/// its recorded hash is verified before use, so a tampered asset fails.
/// Each seat's declared inks (`SeatSpec::inks`) are honored, so the
/// diagnostics match native validation of the same deck and declaration.
///
/// This is the native core shared by the wasm wrapper; exposed so the
/// native parity tests can assert the exact diagnostics.
///
/// # Errors
///
/// Returns the legality diagnostics, one per line, when a deck is
/// illegal; an error string when inputs cannot be parsed.
pub fn validate_decks(
    seats: &[SeatSpec],
    definitions: &[CardDefinition],
    snapshot_ron: &str,
) -> Result<(), String> {
    let snapshot = lorcana_cards::legality::FormatSnapshot::from_ron_text(snapshot_ron)?;
    // The registry is rebuilt from the payload definitions; the client
    // carries the catalog it plays with, so validation matches the game.
    let registry =
        lorcana_cards::registry::CardRegistry::build_from_definitions(definitions.to_vec())
            .map_err(|diagnostics| {
                diagnostics.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
            })?;
    let rules = lorcana_cards::legality::FormatRules::standard();
    let mut failures = Vec::new();
    for seat in seats {
        let ids: Result<Vec<CardDefinitionId>, _> =
            seat.deck.iter().map(|slug| slug.parse::<CardDefinitionId>()).collect();
        let ids = ids.map_err(|error| format!("invalid deck id: {error}"))?;
        // The per-entry counts collapse: the entries list repeats IDs.
        let mut counts: BTreeMap<CardDefinitionId, u32> = BTreeMap::new();
        for id in ids {
            *counts.entry(id).or_default() += 1;
        }
        let deck = lorcana_cards::legality::DeckList {
            inks: seat.inks.clone(),
            entries: counts
                .into_iter()
                .map(|(definition, copies)| lorcana_cards::legality::DeckEntry {
                    definition,
                    copies,
                })
                .collect(),
        };
        if let Err(diagnostics) = rules.validate(&snapshot, &registry, &deck) {
            for diagnostic in diagnostics {
                failures.push(format!("{}: {}", seat.player, diagnostic));
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

/// Validates a decklist against a format snapshot, entirely in the client.
///
/// The snapshot is the committed `fixtures/formats/<format>.ron` content;
/// its recorded hash is verified before use, so a tampered asset fails.
///
/// # Errors
///
/// Returns the legality diagnostics, one per line, when the deck is
/// illegal; an error string when inputs cannot be parsed.
#[wasm_bindgen]
pub fn validate_deck(
    seats_json: &str,
    definitions_json: &str,
    snapshot_ron: &str,
) -> Result<(), JsValue> {
    let seats: Vec<SeatSpec> = parse(seats_json, "seats")?;
    let definitions: Vec<CardDefinition> = parse(definitions_json, "definitions")?;
    validate_decks(&seats, &definitions, snapshot_ron).map_err(|error| JsValue::from_str(&error))
}
