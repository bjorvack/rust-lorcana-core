//! Declarative behavior scenarios: card verification expressed as data.
//!
//! A [`Scenario`] describes one card's expected behavior as setup steps,
//! scripted choices, actions, and assertions. A generic runner
//! (in the crate's integration tests) interprets a scenario against the
//! real [`lorcana_core::turn::TurnMachine`] through the shared behavior
//! harness, so a scenario is genuine behavioral evidence: it drives the
//! engine and asserts observable outcomes, never a restatement of the
//! encoding.
//!
//! The format is deliberately closed. Every operation is one of the
//! variants below; the runner refuses anything it does not recognize
//! rather than skipping it, so an unrepresentable behavior fails loudly
//! instead of passing vacuously.
//!
//! # Evidence discipline
//!
//! A scenario must assert behavior — a zone change, a characteristic, a
//! keyword, lore, an event, or a rejection. A scenario whose `expect` list
//! is empty proves nothing and is rejected at load time.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::{Characteristic, EventKind};
use lorcana_core::state::Zone;
use serde::{Deserialize, Serialize};

/// One declarative behavior scenario over a single card under test.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// The card whose behavior this scenario verifies. The runner requires
    /// this definition to be free of `Unencoded` placeholders.
    pub card: String,
    /// Arrangements applied before the behavior window opens.
    #[serde(default)]
    pub setup: Vec<Setup>,
    /// Choices scripted in offer order. An unscripted pending choice fails
    /// the run loudly.
    #[serde(default)]
    pub choices: Vec<Choice>,
    /// The actions that open and drive the behavior window. Empty for a
    /// static ability, whose effect is already live once its source is in
    /// play.
    #[serde(default)]
    pub act: Vec<Act>,
    /// Assertions checked after the actions resolve. Never empty.
    pub expect: Vec<Expect>,
}

/// One arrangement step applied before `begin_behavior`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum Setup {
    /// A card placed in a player's hand under a label.
    InHand {
        /// The label later steps and assertions refer to.
        label: String,
        /// The owning player, 1 or 2.
        player: u8,
        /// The definition id.
        card: String,
    },
    /// A card placed in play under a label.
    InPlay {
        /// The label later steps and assertions refer to.
        label: String,
        /// The controlling player, 1 or 2.
        player: u8,
        /// The definition id.
        card: String,
    },
    /// A location card placed in play under a label (CR 5.6). The placed
    /// location keeps its printed version, move cost, willpower, and lore;
    /// the arrangement refuses any definition that is not a location.
    LocationInPlay {
        /// The label later steps and assertions refer to.
        label: String,
        /// The controlling player, 1 or 2.
        player: u8,
        /// The definition id; must be a location.
        card: String,
    },
    /// A card placed in a player's discard under a label.
    InDiscard {
        /// The label later steps and assertions refer to.
        label: String,
        /// The owning player, 1 or 2.
        player: u8,
        /// The definition id.
        card: String,
    },
    /// A card placed on top of a player's deck under a label.
    InDeck {
        /// The label later steps and assertions refer to.
        label: String,
        /// The owning player, 1 or 2.
        player: u8,
        /// The definition id.
        card: String,
    },
    /// `count` copies of a card placed facedown and exerted in a player's
    /// inkwell, paying for the card under test.
    Inkwell {
        /// The inking player, 1 or 2.
        player: u8,
        /// The definition id inked.
        card: String,
        /// How many copies to ink.
        count: u32,
    },
    /// State imposed on an already-placed card.
    Arrangement {
        /// The label of the placed card.
        label: String,
        /// Whether the card ends up ready; omitted leaves the default.
        ready: Option<bool>,
        /// Whether the card ends up drying; omitted leaves the default.
        drying: Option<bool>,
        /// Damage counters on the card.
        damage: u32,
    },
    /// Sets the active player.
    ActivePlayer(u8),
    /// Sets a player's lore total.
    Lore {
        /// The player, 1 or 2.
        player: u8,
        /// The lore amount.
        amount: u32,
    },
}

/// One scripted answer to a pending choice, in offer order.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum Choice {
    /// Accept an optional effect.
    Accept,
    /// Decline an optional effect.
    Decline,
    /// Choose the labelled cards, in the given order.
    Cards(Vec<String>),
    /// Choose the numbered players, in the given order.
    Players(Vec<u8>),
    /// Order the labelled cards.
    Ordering(Vec<String>),
    /// Choose from the source's first bag entry.
    BagFromSource(String),
    /// Choose the numbered mode of a `ChooseOne` offer, zero-based, in
    /// printed mode order.
    Mode(usize),
}

/// One action that drives the behavior window.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum Act {
    /// Play the labelled card from hand.
    Play(String),
    /// Quest with the labelled character.
    Quest(String),
    /// Declare a challenge between two labelled characters.
    Challenge {
        /// The challenger's label.
        challenger: String,
        /// The defender's label.
        defender: String,
    },
    /// Activate the labelled card's named ability.
    Activate {
        /// The card's label.
        label: String,
        /// The ability's printed name.
        ability: String,
    },
    /// Move the labelled character to the labelled location through the
    /// real turn action (CR 4.7): the location's move cost is paid in
    /// full, the character's location relation is set, and the move
    /// event resolves before the expectations run.
    MoveToLocation {
        /// The character's label.
        character: String,
        /// The destination location's label.
        location: String,
    },
    /// End the given player's turn.
    EndTurn(u8),
}

/// One assertion checked after the actions resolve.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum Expect {
    /// The labelled card is in a zone, owned by a player.
    InZone {
        /// The label.
        label: String,
        /// The expected zone.
        zone: Zone,
        /// The owning player, 1 or 2.
        owner: u8,
    },
    /// The labelled card is in play under a controller.
    InPlay {
        /// The label.
        label: String,
        /// The controlling player, 1 or 2.
        controller: u8,
    },
    /// The labelled character is at the labelled location (CR 4.7.4):
    /// the runner checks the engine's effective location membership,
    /// not a restatement of the scenario's intent.
    AtLocation {
        /// The character's label.
        label: String,
        /// The location's label.
        location: String,
    },
    /// The labelled card's ready / drying / damage state.
    ObjectState {
        /// The label.
        label: String,
        /// Whether the card is ready.
        ready: bool,
        /// Whether the card is drying.
        drying: bool,
        /// The damage counters.
        damage: u32,
    },
    /// A player's lore total.
    Lore {
        /// The player, 1 or 2.
        player: u8,
        /// The expected lore.
        amount: u32,
    },
    /// The labelled location's effective lore value (CR 5.6.5): the stat
    /// its controller gains at the Set step (CR 3.2.2.2). The label must
    /// identify a location; a non-location refuses the assertion.
    LocationLore {
        /// The location's label.
        label: String,
        /// The expected lore.
        amount: u32,
    },
    /// Whether the labelled card has a keyword.
    Keyword {
        /// The label.
        label: String,
        /// The keyword.
        kind: KeywordKind,
        /// Whether the keyword is present.
        present: bool,
    },
    /// A labelled card's effective characteristic value.
    Characteristic {
        /// The label.
        label: String,
        /// The characteristic.
        which: Characteristic,
        /// The expected value.
        value: i32,
    },
    /// A behavior event matching the expectation.
    Event(EventExpectation),
}

/// A semantic matcher over recorded behavior events.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EventExpectation {
    /// The expected event kind.
    pub kind: EventKind,
    /// The label of the event's source, when it matters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The labels of the affected cards, when it matters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected: Vec<String>,
}

impl Scenario {
    /// Rejects a scenario that asserts nothing: a scenario without an
    /// expectation is bookkeeping, not evidence.
    ///
    /// # Errors
    ///
    /// Returns a message when the scenario has no expectations.
    pub fn validate(&self) -> Result<(), String> {
        if self.expect.is_empty() {
            return Err(format!(
                "scenario for {} asserts nothing; every scenario must carry at least one expectation",
                self.card
            ));
        }
        Ok(())
    }
}

/// The on-disk shape of one set's scenario catalog
/// (`cards/sets/set-N-behavior.ron`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioFile {
    /// Every scenario in the file, in order.
    pub scenarios: Vec<Scenario>,
}

/// The coverage-matrix evidence key for the scenario verifying `card`.
///
/// Scenario tests are constructed from `cards/sets/*-behavior.ron`, so a
/// coverage entry references one by this name rather than a Rust
/// `module::function`.
#[must_use]
pub fn scenario_test_name(card: &str) -> String {
    format!("scenario::{card}")
}

/// Loads every `cards/sets/set-N-behavior.ron` under `cards_dir` and returns
/// one synthesized test body per scenario, keyed by [`scenario_test_name`].
///
/// The body quotes only the card under test, so a card that merely appears in
/// another scenario's setup gains no evidence: each scenario's evidence is the
/// behavior of the card in its `card` field.
///
/// # Errors
///
/// Returns a message when the sets directory cannot be read, when a behavior
/// file name is not `set-N-behavior.ron`, when a scenario file cannot be
/// parsed, when a scenario asserts nothing, or when two scenarios verify the
/// same card.
pub fn scenario_test_bodies(cards_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let sets_dir = cards_dir.join("sets");
    let entries = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?;
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.ends_with("-behavior.ron") {
            continue;
        }
        let recognized = name
            .strip_prefix("set-")
            .and_then(|rest| rest.strip_suffix("-behavior.ron"))
            .is_some_and(|number| number.parse::<u32>().is_ok());
        if !recognized {
            return Err(format!("{}: unrecognized scenario file name", path.display()));
        }
        files.push(path);
    }
    files.sort();
    let mut bodies = BTreeMap::new();
    for path in files {
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let file: ScenarioFile =
            ron::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        for scenario in file.scenarios {
            scenario.validate().map_err(|error| format!("{}: {error}", path.display()))?;
            let key = scenario_test_name(&scenario.card);
            let body = format!(
                "scenario for \"{}\": {} setup steps, {} scripted choices, {} actions, {} expectations",
                scenario.card,
                scenario.setup.len(),
                scenario.choices.len(),
                scenario.act.len(),
                scenario.expect.len(),
            );
            if bodies.insert(key.clone(), body).is_some() {
                return Err(format!("duplicate scenario test {key}: {}", path.display()));
            }
        }
    }
    Ok(bodies)
}
