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

use lorcana_arena::{apply, enumerate as enumerate_actions, Knowledge, LegalAction};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Ink};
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
    Ok(Session { machine, definitions, decks, knowledge })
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
