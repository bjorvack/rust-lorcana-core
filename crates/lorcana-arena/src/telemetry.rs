//! Recorded-game telemetry: the versioned shard format the training repo
//! consumes.
//!
//! One shard holds many complete games. Each game records its header
//! (seeds, decklists, engine and snapshot versions), one record per
//! decision point (the redacted view, the legal-action enumeration, and
//! the chosen index), and the final result. Features are derived at
//! training time from the recorded raw views, so the schema can evolve
//! without re-recording corpora.
//!
//! The file envelope is bincode (magic, schema version, compressed
//! payload); the payload is zstd-compressed bincode. A shard whose schema
//! version the reader does not understand fails loudly, naming the
//! version.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use lorcana_core::schema::CardDefinitionId;
use lorcana_core::state::events::GameView;
use lorcana_core::state::game::GameResult;
use lorcana_core::state::id::PlayerId;

use crate::action::LegalAction;
use crate::agent::Agent;

/// The current shard schema version. Bump on any record-shape change; old
/// readers refuse newer shards and vice versa. Version 2 added the public
/// per-player lore map to `GameView` (decision records embed views).
/// Version 3 added `EventRecord::subject_at_location` to the footer's
/// event log.
pub const SHARD_SCHEMA_VERSION: u32 = 3;

/// The shard file magic.
const SHARD_MAGIC: [u8; 4] = *b"LCS1";

/// The provenance one recorded game carries.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct ShardHeader {
    /// The shard schema version the game was recorded under.
    pub schema_version: u32,
    /// The engine version that ran the game.
    pub engine_version: String,
    /// The format name the game was played under.
    pub format: String,
    /// The legality snapshot hash the game was played under.
    pub legality_snapshot_sha256: String,
    /// The policy weights hash; `"none"` until trained agents exist.
    pub agent_weights_sha256: String,
    /// The game seed.
    pub seed: u64,
    /// Each player's decklist.
    pub decks: BTreeMap<PlayerId, Vec<CardDefinitionId>>,
    /// The agent names, in seat order.
    pub agents: Vec<String>,
}

/// One decision point: the acting seat, what it saw, what it could do, and
/// what it chose.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct DecisionRecord {
    /// The turn the decision happened on.
    pub turn: u32,
    /// The acting player.
    pub player: PlayerId,
    /// The redacted view the agent decided from.
    pub view: GameView,
    /// The legal-action enumeration at the decision point; the chosen
    /// index addresses this list.
    pub legal: Vec<LegalAction>,
    /// The chosen index into `legal`.
    pub chosen: usize,
    /// The deciding agent's name.
    pub agent: String,
}

/// The outcome footer of one recorded game.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct GameFooter {
    /// The final game result.
    pub result: GameResult,
    /// How many actions were applied.
    pub steps: usize,
    /// The final event log.
    pub events: lorcana_core::state::game::EventLog,
}

/// One complete recorded game.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct GameTranscript {
    /// The game's provenance.
    pub header: ShardHeader,
    /// One record per decision point, in order.
    pub decisions: Vec<DecisionRecord>,
    /// The outcome.
    pub footer: GameFooter,
}

/// A shard of recorded games.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct Shard {
    /// The recorded games.
    pub games: Vec<GameTranscript>,
}

/// The on-disk envelope: magic, schema version, compressed payload.
#[derive(Serialize, Deserialize)]
struct ShardFile {
    magic: [u8; 4],
    schema_version: u32,
    payload: Vec<u8>,
}

/// Writes `shard` to `path` in the versioned envelope.
///
/// # Errors
///
/// Returns an error message when serialization, compression, or the file
/// write fails.
pub fn write_shard(path: &Path, shard: &Shard) -> Result<(), String> {
    let payload = bincode::serde::encode_to_vec(shard, bincode::config::standard())
        .map_err(|error| format!("cannot serialize shard: {error}"))?;
    let compressed = zstd::stream::encode_all(payload.as_slice(), 3)
        .map_err(|error| format!("cannot compress shard: {error}"))?;
    let file =
        ShardFile { magic: SHARD_MAGIC, schema_version: SHARD_SCHEMA_VERSION, payload: compressed };
    let bytes = bincode::serde::encode_to_vec(&file, bincode::config::standard())
        .map_err(|error| format!("cannot serialize shard envelope: {error}"))?;
    std::fs::write(path, bytes).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Reads and integrity-gates a shard from `path`.
///
/// # Errors
///
/// Returns an error message when the file cannot be read or parsed, the
/// magic does not match, the schema version is unknown (the error names
/// the encountered version), or decompression fails.
pub fn read_shard(path: &Path) -> Result<Shard, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let (file, _): (ShardFile, usize) =
        bincode::serde::decode_from_slice(&bytes, bincode::config::standard())
            .map_err(|error| format!("{}: invalid shard envelope: {error}", path.display()))?;
    if file.magic != SHARD_MAGIC {
        return Err(format!("{}: not a lorcana shard (bad magic)", path.display()));
    }
    if file.schema_version != SHARD_SCHEMA_VERSION {
        return Err(format!(
            "{}: unsupported shard schema version {} (this reader understands {})",
            path.display(),
            file.schema_version,
            SHARD_SCHEMA_VERSION
        ));
    }
    let payload = zstd::stream::decode_all(file.payload.as_slice())
        .map_err(|error| format!("{}: cannot decompress shard: {error}", path.display()))?;
    let (shard, _): (Shard, usize) =
        bincode::serde::decode_from_slice(&payload, bincode::config::standard())
            .map_err(|error| format!("{}: invalid shard payload: {error}", path.display()))?;
    Ok(shard)
}

/// Records the decision surface for one step.
pub(crate) fn decision_record(
    turn: u32,
    player: PlayerId,
    view: &GameView,
    legal: &[LegalAction],
    chosen: usize,
    agent: &str,
) -> DecisionRecord {
    DecisionRecord {
        turn,
        player,
        view: view.clone(),
        legal: legal.to_vec(),
        chosen,
        agent: agent.to_owned(),
    }
}

/// Replays a recorded game's decision log with a scripted agent.
///
/// A [`ReplayAgent`] consumes a transcript's chosen
/// indices in order, so a fresh episode under the same seed and decklists
/// reproduces the recorded result.
#[derive(Debug)]
pub struct ReplayAgent {
    name: String,
    chosen: std::collections::VecDeque<usize>,
}

impl ReplayAgent {
    /// Builds a replay agent from the recorded chosen indices of one
    /// player's decisions.
    #[must_use]
    pub fn new(player: PlayerId, decisions: &[DecisionRecord]) -> Self {
        let chosen = decisions
            .iter()
            .filter(|record| record.player == player)
            .map(|record| record.chosen)
            .collect();
        Self { name: "replay".to_owned(), chosen }
    }
}

impl Agent for ReplayAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn decide(
        &mut self,
        _view: &GameView,
        _own_deck: &[CardDefinitionId],
        _knowledge: &crate::agent::Knowledge,
        _legal: &[LegalAction],
    ) -> usize {
        self.chosen.pop_front().unwrap_or(0)
    }
}
