//! The trained policy as an owned agent: the wasm facade and any native
//! driver can hold it, deliver the model weights to it, and step it like
//! any other seat agent.

use std::collections::BTreeMap;

use burn::prelude::*;
use lorcana_arena::Agent;
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_encoding::{CardVocabulary, Encoder};

use crate::environment::EpisodeObservation;
use crate::policy::PolicyDriver;
use crate::{artifact, card_table::CardTable};

/// The trained play policy as a `'static` agent (name `trained`).
///
/// Decisions are deterministic argmax over the policy head, mirroring
/// [`crate::eval::PolicyAgent`] without borrowing its driver — the agent
/// owns its model, card table, and encoder, so it can be stored in the
/// facade's agent map and stepped inside wasm.
pub struct TrainedAgent {
    driver: PolicyDriver,
    encoder: Encoder,
}

/// A construction failure: the artifact binding (vocabulary hash or
/// feature schema) did not match the game, the bytes were malformed, or a
/// definition lacks the features the vocabulary promises.
#[derive(Debug)]
pub struct TrainedAgentError(pub String);

impl std::fmt::Display for TrainedAgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TrainedAgentError {}

impl TrainedAgent {
    /// Loads the committed trained weights and binds them to the game's
    /// definitions through the crate's vocabulary.
    ///
    /// # Errors
    ///
    /// Returns [`TrainedAgentError`] when the artifact's vocabulary or
    /// feature-schema binding does not match, or when a definition lacks
    /// the features the vocabulary promises.
    pub fn load_embedded(
        definitions: &BTreeMap<CardDefinitionId, CardDefinition>,
    ) -> Result<Self, TrainedAgentError> {
        let vocabulary = embedded_vocabulary()?;
        Self::build(&vocabulary, definitions, &|vocabulary, device| {
            Ok(artifact::load_embedded(device, vocabulary))
        })
    }

    /// Loads the trained weights from in-memory burnpack bytes (the
    /// wasm path: the client delivers the model it fetched) and binds
    /// them to the game's definitions.
    ///
    /// # Errors
    ///
    /// Returns [`TrainedAgentError`] under the same conditions as
    /// [`Self::load_embedded`], plus parse failures for malformed bytes.
    pub fn load_from_bytes(
        weights: &[u8],
        definitions: &BTreeMap<CardDefinitionId, CardDefinition>,
    ) -> Result<Self, TrainedAgentError> {
        let vocabulary = embedded_vocabulary()?;
        Self::build(&vocabulary, definitions, &|vocabulary, device| {
            artifact::load_from_bytes(weights.to_vec(), device, vocabulary)
                .map_err(|error| error.to_string())
        })
    }

    fn build(
        vocabulary: &CardVocabulary,
        definitions: &BTreeMap<CardDefinitionId, CardDefinition>,
        load: &dyn Fn(&CardVocabulary, &Device) -> Result<crate::model::PlayPolicy, String>,
    ) -> Result<Self, TrainedAgentError> {
        let encoder = Encoder::new(vocabulary.clone(), definitions)
            .map_err(|error| TrainedAgentError(format!("encoder: {error}")))?;
        let mut cards = BTreeMap::new();
        for id in definitions.keys() {
            let features = encoder
                .card_features(id)
                .ok_or_else(|| {
                    TrainedAgentError(format!("definition {id} is not in the vocabulary"))
                })?
                .clone();
            cards.insert(id.clone(), features);
        }
        let table = CardTable::new(vocabulary, &cards);
        let device = Device::flex();
        let policy = load(vocabulary, &device).map_err(TrainedAgentError)?;
        Ok(Self { driver: PolicyDriver::new(policy, table, &device), encoder })
    }
}

/// The crate's committed vocabulary, embedded at compile time.
fn embedded_vocabulary() -> Result<CardVocabulary, TrainedAgentError> {
    let raw = include_str!("../../../fixtures/vocab/card-vocab.ron");
    let vocabulary: CardVocabulary = ron::from_str(raw)
        .map_err(|error| TrainedAgentError(format!("cannot parse vocabulary: {error}")))?;
    vocabulary.verify().map_err(|error| TrainedAgentError(format!("vocabulary: {error}")))?;
    Ok(vocabulary)
}

impl Agent for TrainedAgent {
    fn name(&self) -> &'static str {
        "trained"
    }

    fn decide(
        &mut self,
        view: &lorcana_core::state::events::GameView,
        _own_deck: &[CardDefinitionId],
        _knowledge: &lorcana_arena::Knowledge,
        legal: &[lorcana_arena::LegalAction],
    ) -> usize {
        let observation = EpisodeObservation {
            view: view.clone(),
            legal: legal.to_vec(),
            actor: view.players.active(),
            turn: view.turn.number,
        };
        // Argmax: the seed and step only matter for the sampled path.
        self.driver.decide(&self.encoder, &observation, 0, 0, true).index
    }
}
