//! Typed card schema: identity, names, inks, kinds, sets, and printings.
//!
//! These types are the serde-native data model shared by `lorcana-cards`
//! (which parses and validates RON) and the engine (which consumes an
//! already validated registry). Behavior comes from typed fields; printed
//! text is display and audit data only.
#![expect(
    clippy::module_name_repetitions,
    reason = "domain types such as `SchemaVersion` and `InkSet` intentionally repeat the `schema` module name"
)]

use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::expression::{AbilityExpr, EffectExpr, Keyword, PlayOption};

/// Version of the RON card-file and manifest schema.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SchemaVersion(u32);

impl SchemaVersion {
    /// The schema version understood by this loader generation. Version 2
    /// (simplify-card-expression-schema) names every ability, stores text
    /// per ability, uses one timed trigger condition, and derives the Sing
    /// option; `lorcana-cli migrate` rewrites version-1 files.
    pub const CURRENT: Self = Self(2);

    /// Builds a schema version, for tests and future migration gates.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Whether this version is the one the loader fully understands.
    #[must_use]
    pub const fn is_current(self) -> bool {
        self.0 == Self::CURRENT.0
    }

    /// The numeric version value.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl Default for SchemaVersion {
    fn default() -> Self {
        Self::CURRENT
    }
}

/// Stable gameplay identity of a card definition: the slug of its full name.
///
/// The ID is independent of printing; sets and collector numbers live on
/// printings. Mechanical errata create a new revision-suffixed ID instead of
/// reusing this one.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CardDefinitionId(String);

/// The reason a definition ID string is invalid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidDefinitionId {
    /// An alphabetic character with no slug mapping, when the ID failed
    /// while deriving a slug from a full name.
    pub unmapped: Option<char>,
}

impl fmt::Display for InvalidDefinitionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "definition ID must be lowercase alphanumeric with single interior hyphens, \
             without leading or trailing hyphens",
        )?;
        if let Some(ch) = self.unmapped {
            write!(f, "; no slug mapping for {ch:?}")?;
        }
        Ok(())
    }
}

impl std::error::Error for InvalidDefinitionId {}

impl CardDefinitionId {
    /// Builds the ID from a card's full printed name using the documented
    /// slug algorithm.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidDefinitionId`] when the name produces an empty slug
    /// or contains an alphabetic character with no slug mapping, which
    /// means the name itself is not usable as identity.
    pub fn from_full_name(full_name: &str) -> Result<Self, InvalidDefinitionId> {
        Self::from_str(&slug_from_full_name(full_name)?)
    }

    /// The ID as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for CardDefinitionId {
    type Err = InvalidDefinitionId;

    /// # Errors
    ///
    /// Returns [`InvalidDefinitionId`] when the string is empty, contains
    /// characters outside `a-z0-9-`, or starts, ends, or doubles hyphens.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if is_valid_slug_id(s) {
            Ok(Self(s.to_owned()))
        } else {
            Err(InvalidDefinitionId { unmapped: None })
        }
    }
}

impl fmt::Display for CardDefinitionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_valid_slug_id(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Derives a definition slug from a full printed name.
///
/// Lowercases; maps Latin-1 Supplement and Latin Extended-A letters to
/// their base letter or ligature spelling (`ā` -> `a`, `æ` -> `ae`,
/// `ß` -> `ss`, `ø` -> `o`); drops apostrophes (`Merlin's Wand` becomes
/// `merlins-wand`); drops `&` and joins the surrounding names; maps en/em
/// dashes to `-`; strips remaining non-alphanumeric characters; collapses
/// whitespace and hyphen runs to a single `-`. The result may be empty for
/// names without usable characters.
///
/// # Errors
///
/// Returns [`InvalidDefinitionId`] naming the character when the name
/// contains an alphabetic character outside ASCII and the mapping table,
/// so a printed name never loses a letter silently.
pub fn slug_from_full_name(full_name: &str) -> Result<String, InvalidDefinitionId> {
    let mut slug = String::with_capacity(full_name.len());
    let mut last_was_hyphen = false;
    for ch in full_name.chars() {
        if let Some(spelled) = ligature_spelling(ch) {
            push_slug_text(&mut slug, &mut last_was_hyphen, spelled);
            continue;
        }
        let mapped = match ch {
            'a'..='z' | '0'..='9' => Some(ch),
            'A'..='Z' => Some(ch.to_ascii_lowercase()),
            // Apostrophes are dropped entirely (Merlin's -> merlins);
            // ampersands are dropped and surrounding names are joined.
            '\u{0027}' | '\u{2019}' | '&' => None,
            '-' | '\u{2013}' | '\u{2014}' => Some('-'),
            _ if ch.is_whitespace() => Some('-'),
            // Latin-1 Supplement and Latin Extended-A letters map to their
            // base letter; uppercase forms lowercase together with them.
            'À'..='Å' | 'à'..='å' | 'Ā'..='ą' => Some('a'),
            'Ç' | 'ç' | 'Ć'..='č' => Some('c'),
            'Ð' | 'ð' | 'Ď'..='đ' => Some('d'),
            'È'..='Ë' | 'è'..='ë' | 'Ē'..='ě' => Some('e'),
            'Ĝ'..='ģ' => Some('g'),
            'Ĥ'..='ħ' => Some('h'),
            'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ'..='ı' => Some('i'),
            'Ĵ'..='ĵ' => Some('j'),
            'Ķ'..='ĸ' => Some('k'),
            'Ĺ'..='ł' => Some('l'),
            'Ñ' | 'ñ' | 'Ń'..='ŋ' => Some('n'),
            'Ò'..='Ö' | 'Ø' | 'ò'..='ö' | 'ø' | 'Ō'..='ő' => Some('o'),
            'Ŕ'..='ř' => Some('r'),
            'Ś'..='š' | 'ſ' => Some('s'),
            'Ţ'..='ŧ' => Some('t'),
            'Ù'..='Ü' | 'ù'..='ü' | 'Ũ'..='ų' => Some('u'),
            'Ŵ'..='ŵ' => Some('w'),
            'Ý' | 'ý' | 'ÿ' | 'Ŷ'..='Ÿ' => Some('y'),
            'Ź'..='ž' => Some('z'),
            // No silent loss: an unmapped letter is an error; non-alphabetic
            // symbols (`!`, `.`, `?`) keep today's behaviour and are dropped.
            _ if ch.is_alphabetic() => {
                return Err(InvalidDefinitionId { unmapped: Some(ch) });
            }
            _ => None,
        };
        match mapped {
            Some('-') if last_was_hyphen => {}
            Some(ch) => {
                last_was_hyphen = ch == '-';
                slug.push(ch);
            }
            // Dropped characters keep the separator state so " & " and
            // similar sequences collapse to a single hyphen.
            None => {}
        }
    }
    let start = slug.find(|c| c != '-').unwrap_or(slug.len());
    slug.drain(..start);
    while slug.ends_with('-') {
        slug.pop();
    }
    Ok(slug)
}

/// Ligature and special letters whose slug spelling is more than one base
/// character (`Æ` -> `ae`, `ß` -> `ss`, `Þ` -> `th`).
fn ligature_spelling(ch: char) -> Option<&'static str> {
    match ch {
        'Æ' | 'æ' => Some("ae"),
        'Ĳ' | 'ĳ' => Some("ij"),
        'Œ' | 'œ' => Some("oe"),
        'ß' => Some("ss"),
        'Þ' | 'þ' => Some("th"),
        _ => None,
    }
}

/// Pushes mapped text, keeping the hyphen-run collapse identical to the
/// single-character path.
fn push_slug_text(slug: &mut String, last_was_hyphen: &mut bool, text: &str) {
    for ch in text.chars() {
        match ch {
            '-' if *last_was_hyphen => {}
            _ => {
                *last_was_hyphen = ch == '-';
                slug.push(ch);
            }
        }
    }
}

/// A card's names: the main printed name plus additional matching names.
///
/// Dual-named characters list their component names in [`CardName::also_named`];
/// they remain one card, one target, and one stack.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct CardName {
    /// Main printed name.
    pub name: String,
    /// Additional names that participate in any-name matching.
    pub also_named: Vec<String>,
}

impl CardName {
    /// All names that participate in any-name matching: main name first,
    /// then the additional names in listed order.
    pub fn any_names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.also_named.iter().map(String::as_str))
    }

    /// Any-name matching: the candidate equals the main name or one of the
    /// additional names.
    #[must_use]
    pub fn matches_any_name(&self, candidate: &str) -> bool {
        self.any_names().any(|name| name == candidate)
    }

    /// Printed-name matching: the candidate equals the main printed name and
    /// ignores version distinctions and additional names.
    #[must_use]
    pub fn matches_printed_name(&self, candidate: &str) -> bool {
        self.name == candidate
    }

    /// Whether the any-name sets of both cards intersect, for
    /// reference-derived name matching.
    #[must_use]
    pub fn shares_any_name(&self, other: &Self) -> bool {
        other.any_names().any(|name| self.matches_any_name(name))
    }

    /// The generated reminder text for the additional names, for a dual
    /// name or multi-name character the source spells "This character
    /// counts as being named both X and Y."
    #[must_use]
    pub fn also_named_reminder_text(&self) -> String {
        match self.also_named.as_slice() {
            [first, second] => {
                format!("(This character counts as being named both {first} and {second}.)")
            }
            names => format!(
                "(This character counts as being named {}.)",
                names.iter().map(String::as_str).collect::<Vec<_>>().join(", ")
            ),
        }
    }
}

/// One of the six official ink colors.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum Ink {
    /// Amber ink.
    Amber,
    /// Amethyst ink.
    Amethyst,
    /// Emerald ink.
    Emerald,
    /// Ruby ink.
    Ruby,
    /// Sapphire ink.
    Sapphire,
    /// Steel ink.
    Steel,
}

/// A non-empty collection of inks without duplicates.
///
/// Set 1 cards carry exactly one ink; the collection shape future-proofs
/// dual-ink cards.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct InkSet(Vec<Ink>);

/// The reason an ink collection is invalid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InkSetError {
    /// The collection was empty; every card needs at least one ink.
    Empty,
    /// The same ink was listed more than once.
    DuplicateInk(Ink),
}

impl fmt::Display for InkSetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("ink collection must not be empty"),
            Self::DuplicateInk(ink) => write!(f, "ink collection lists {ink:?} more than once"),
        }
    }
}

impl std::error::Error for InkSetError {}

impl InkSet {
    /// Builds an ink set, rejecting empty and duplicate-ink collections.
    ///
    /// # Errors
    ///
    /// Returns [`InkSetError::Empty`] for an empty collection and
    /// [`InkSetError::DuplicateInk`] naming the repeated ink otherwise.
    pub fn from_vec(inks: Vec<Ink>) -> Result<Self, InkSetError> {
        if inks.is_empty() {
            return Err(InkSetError::Empty);
        }
        for (index, ink) in inks.iter().enumerate() {
            if inks[..index].contains(ink) {
                return Err(InkSetError::DuplicateInk(*ink));
            }
        }
        Ok(Self(inks))
    }

    /// The inks in listed order.
    #[must_use]
    pub fn as_slice(&self) -> &[Ink] {
        &self.0
    }

    /// Whether the set contains the ink.
    #[must_use]
    pub fn contains(&self, ink: Ink) -> bool {
        self.0.contains(&ink)
    }

    /// Whether every ink of this set is also in `other`, for deck checks
    /// that require every card ink to belong to the deck's selected inks.
    #[must_use]
    pub fn is_subset_of(&self, other: &Self) -> bool {
        self.0.iter().all(|ink| other.contains(*ink))
    }
}

impl IntoIterator for InkSet {
    type Item = Ink;
    type IntoIter = std::vec::IntoIter<Ink>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// A card's kind with its kind-specific required statistics.
///
/// `Location` carries its printed move cost, willpower, and lore value
/// (CR 5.6).
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum CardKind {
    /// A character with its version and printed statistics.
    Character {
        /// Version distinguishing same-name characters.
        version: String,
        /// Printed strength; raw signed value, clamped only at gameplay time.
        strength: i32,
        /// Printed willpower.
        willpower: i32,
        /// Printed lore.
        lore: i32,
    },
    /// An action card.
    Action {
        /// Whether the action is a song.
        song: bool,
    },
    /// An item card.
    Item,
    /// A location with its version and printed statistics (CR 5.6).
    Location {
        /// Version distinguishing same-name locations.
        version: String,
        /// Ink cost to move a character here.
        move_cost: i32,
        /// Printed willpower of the location.
        willpower: i32,
        /// Lore gained by its controller at the start of their turn (CR 3.2.2.2).
        lore: i32,
    },
}

impl CardKind {
    /// The card's version, when the kind is a character or location.
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Character { version, .. } | Self::Location { version, .. } => Some(version),
            Self::Action { .. } | Self::Item => None,
        }
    }
}

/// A story classification such as Hero, Villain, or Floodborn.
///
/// Official classifications grow over time, so values are checked against
/// an allowed-value registry instead of a closed Rust enum. The registry
/// covers the implemented set and grows additively with later sets.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Classification(String);

/// The classification values known to the catalog, sorted. Derived from
/// the official First Chapter card corpus (verified against the Lorcast
/// Set 1 data and the official card gallery); later sets extend it
/// additively. Hunny, Madrigal, Puppy, and Racer are provisional entries
/// for later sets, to be reconciled against pinned snapshots by the
/// all-sets dry-run import.
const KNOWN_CLASSIFICATIONS: &[&str] = &[
    "Alien",
    "Ally",
    "Broom",
    "Captain",
    "Deity",
    "Detective",
    "Dinosaur",
    "Dragon",
    "Dreamborn",
    "Fairy",
    "Floodborn",
    "Gargoyle",
    "Ghost",
    "Giant",
    "Hero",
    "Hunny",
    "Hyena",
    "Hyperia City",
    "Illusion",
    "Inventor",
    "King",
    "Knight",
    "Madrigal",
    "Mentor",
    "Monster",
    "Musketeer",
    "Pirate",
    "Prince",
    "Princess",
    "Puppy",
    "Queen",
    "Racer",
    "Red Panda",
    "Robot",
    "Seven Dwarfs",
    "Sorcerer",
    "Storyborn",
    "Super",
    "Team",
    "Tigger",
    "Titan",
    "Toy",
    "Villain",
    "Vineling",
    "Whisper",
];

impl Classification {
    /// Creates a classification without consulting the allowed-value
    /// registry; validation rejects unknown values.
    #[must_use]
    pub fn from_unchecked(value: String) -> Self {
        Self(value)
    }

    /// The registered classification whose value equals `value` ignoring
    /// ASCII case, so prose-sourced wording resolves the registry's printed
    /// casing ("seven dwarfs" -> `Seven Dwarfs`).
    #[must_use]
    pub fn from_case_insensitive(value: &str) -> Option<Self> {
        KNOWN_CLASSIFICATIONS
            .iter()
            .find(|known| known.eq_ignore_ascii_case(value))
            .map(|known| Self((*known).to_owned()))
    }

    /// The classification as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the value is in the allowed-value registry.
    #[must_use]
    pub fn is_known(&self) -> bool {
        KNOWN_CLASSIFICATIONS.binary_search(&self.0.as_str()).is_ok()
    }
}

/// Official set number, one-based.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SetNumber(NonZeroU16);

/// The reason a set number is invalid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidSetNumber;

impl fmt::Display for InvalidSetNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("set number must be at least one")
    }
}

impl std::error::Error for InvalidSetNumber {}

impl SetNumber {
    /// Builds a set number, rejecting zero.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidSetNumber`] when `number` is zero.
    pub fn new(number: u16) -> Result<Self, InvalidSetNumber> {
        NonZeroU16::new(number).map(Self).ok_or(InvalidSetNumber)
    }

    /// The numeric set number.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0.get()
    }
}

/// Optional short display code for a set, such as `tfc`.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SetCode(String);

/// The reason a set code is invalid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidSetCode;

impl fmt::Display for InvalidSetCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("set code must be non-empty lowercase alphanumeric characters")
    }
}

impl std::error::Error for InvalidSetCode {}

impl SetCode {
    /// Builds a set code, rejecting anything but non-empty lowercase
    /// alphanumeric strings.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidSetCode`] when the string is empty or contains
    /// characters outside `a-z0-9`.
    pub fn new(code: &str) -> Result<Self, InvalidSetCode> {
        if !code.is_empty() && code.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
            Ok(Self(code.to_owned()))
        } else {
            Err(InvalidSetCode)
        }
    }

    /// The code as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Official printing rarity.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum Rarity {
    /// Common printing.
    Common,
    /// Uncommon printing.
    Uncommon,
    /// Rare printing.
    Rare,
    /// Super rare printing.
    SuperRare,
    /// Legendary printing.
    Legendary,
    /// Enchanted alternate-art printing.
    Enchanted,
    /// Epic printing.
    Epic,
    /// Iconic printing.
    Iconic,
}

/// Physical printing metadata, separate from gameplay mechanics.
///
/// Two printings sharing gameplay mechanics but differing in set, collector
/// number, language, or rarity remain one definition and stay distinct as
/// printings. A file authors a printing as a [`PrintingEntry`] in its set's
/// printings file; this type is the joined view where the set number comes
/// from that file's set manifest.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Printing {
    /// Set the printing belongs to.
    pub set: SetNumber,
    /// Collector number within the set.
    pub collector_number: String,
    /// Printing rarity.
    pub rarity: Rarity,
    /// Printing language code, such as `en`.
    pub language: String,
}

/// One entry of a per-set printings file: a physical printing of an
/// existing definition. The set number is not authored here — it comes from
/// the set manifest the printings file belongs to.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintingEntry {
    /// The definition this printing is of.
    pub definition: CardDefinitionId,
    /// Collector number within the set.
    pub collector_number: String,
    /// Printing rarity.
    pub rarity: Rarity,
    /// Printing language code, such as `en`.
    pub language: String,
}

/// One per-set printings file. Entries reference definitions by ID and are
/// kept sorted by collector number.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintingsFile {
    /// File schema version.
    pub schema_version: SchemaVersion,
    /// Printings of one set, ordered by collector number.
    pub printings: Vec<PrintingEntry>,
}

/// Manifest declaring an official set.
///
/// Membership in the set is derived from printing data, never stored here;
/// the manifest only declares what sets exist.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDef {
    /// Manifest schema version.
    pub schema_version: SchemaVersion,
    /// Official set number.
    pub number: SetNumber,
    /// Optional display shorthand code for documentation and matrices.
    pub code: Option<SetCode>,
    /// Official set name.
    pub name: String,
    /// Release date in `YYYY-MM-DD` form.
    pub release_date: String,
    /// Expected number of base gameplay cards; informational, enforced by
    /// content completion tests rather than the loader.
    pub expected_gameplay_cards: Option<u32>,
}

/// Gameplay mechanics of one card, independent of printing.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardDefinition {
    /// Stable gameplay identity: the full-name slug.
    pub id: CardDefinitionId,
    /// Card names and matching modes.
    pub name: CardName,
    /// Ink requirements.
    pub inks: InkSet,
    /// Ink cost to play the card.
    pub cost: u8,
    /// Whether the card can be used as ink.
    pub inkable: bool,
    /// Kind with its kind-specific statistics.
    pub kind: CardKind,
    /// Story classifications.
    pub classifications: Vec<Classification>,
    /// Printed rules text owned by no ability: an action's effect text.
    /// Ability text lives on each ability, and keyword and song reminder
    /// text is generated, so [`CardDefinition::rules_text`] assembles the
    /// full printed text. Display and audit data only, never parsed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Keyword instances configured on the card.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<Keyword>,
    /// Triggered, activated, static, and replacement abilities.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<AbilityExpr>,
    /// Effects resolved when the card's action resolves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<EffectExpr>,
    /// Alternate ways to play the card, such as Shift or singing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub play_options: Vec<PlayOption>,
    /// The deck-construction copy limit this definition declares for
    /// itself, overriding the format's default ("You may have up to 99
    /// copies of this card in your deck", CR 1.10.1.3). Absent means the
    /// format default applies. Deck legality enforces the limit per full
    /// printed name, so errata siblings sharing the name share the
    /// declared allowance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deck_copy_limit: Option<u32>,
}

impl CardDefinition {
    /// Full printed name: main name plus the character or location version
    /// where the kind has one, joined by an en dash.
    #[must_use]
    pub fn full_name(&self) -> String {
        match &self.kind {
            CardKind::Character { version, .. } | CardKind::Location { version, .. } => {
                format!("{} \u{2013} {}", self.name.name, version)
            }
            CardKind::Action { .. } | CardKind::Item => self.name.name.clone(),
        }
    }

    /// The full printed rules text, one line per printed block: the song
    /// reminder, each keyword with its generated reminder, each ability's
    /// name and text, then the action's effect text.
    #[must_use]
    pub fn rules_text(&self) -> String {
        let mut lines = Vec::new();
        // A Sing Together song prints only the Sing Together reminder, not
        // the ordinary single-singer reminder as well (CR 8.12.1).
        let sing_together =
            self.keywords.iter().any(|keyword| matches!(keyword, Keyword::SingTogether(_)));
        if matches!(self.kind, CardKind::Action { song: true }) && !sing_together {
            lines.push(crate::expression::song_reminder_text(self.cost));
        }
        for keyword in &self.keywords {
            lines.push(crate::expression::keyword_reminder_text(keyword, &self.name.name));
        }
        if !self.name.also_named.is_empty() {
            lines.push(self.name.also_named_reminder_text());
        }
        lines.extend(self.abilities.iter().filter_map(AbilityExpr::printed_line));
        if !self.text.is_empty() {
            lines.push(self.text.clone());
        }
        lines.join("\n")
    }

    /// The ID this definition must carry given its full name; a mismatch
    /// with the authored `id` or the filename is a validation error.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidDefinitionId`] when the full name yields an empty
    /// slug or an unmapped letter.
    pub fn expected_id(&self) -> Result<CardDefinitionId, InvalidDefinitionId> {
        CardDefinitionId::from_full_name(&self.full_name())
    }

    /// Whether the card's printed static abilities mark it to enter play
    /// exerted — an enter-play state the play paths apply when the played
    /// card enters play (CR 4.3.3), like Bodyguard's optional exerted
    /// entry. Only the canonical marker shape counts; validation rejects
    /// every other form so a conditional or time-limited marker can never
    /// silently apply as unconditional.
    #[must_use]
    pub fn enters_play_exerted(&self) -> bool {
        use crate::expression::ability::StaticModifier;
        use crate::expression::values::Duration;
        self.abilities.iter().any(|ability| {
            matches!(ability, AbilityExpr::Static(static_ability)
                if static_ability.condition.is_none()
                    && static_ability.duration == Duration::IndefiniteWhileSourceInPlay
                    && matches!(static_ability.modifier, StaticModifier::EntersPlayExerted))
        })
    }
}

/// One card file: a single gameplay definition.
///
/// Printings live in their set's printings file ([`PrintingsFile`]) and
/// reference the definition by ID, so reprints never edit this file; only
/// mechanical errata creates a new revision-suffixed definition file.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardFile {
    /// File schema version.
    pub schema_version: SchemaVersion,
    /// Gameplay definition.
    pub definition: CardDefinition,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_of_full_name_matches_documented_examples() {
        let cases = [
            ("Ariel \u{2013} Spectacular Singer", "ariel-spectacular-singer"),
            ("Merlin's Wand", "merlins-wand"),
            ("Merlin\u{2019}s Wand", "merlins-wand"),
            ("Sulley & Boo \u{2013} Scare Buddies", "sulley-boo-scare-buddies"),
            ("A Whole New World", "a-whole-new-world"),
            ("I2I", "i2i"),
        ];
        for (full_name, expected) in cases {
            assert_eq!(
                slug_from_full_name(full_name),
                Ok(expected.to_owned()),
                "for {full_name:?}"
            );
        }
    }

    #[test]
    fn slug_of_symbol_only_name_is_empty() {
        assert_eq!(slug_from_full_name("\u{2603} \u{2603}"), Ok(String::new()));
    }

    #[test]
    fn slug_fails_loudly_on_letters_without_a_mapping() {
        // A letter outside ASCII and the Latin table fails with the
        // character instead of being dropped from identity.
        assert_eq!(
            slug_from_full_name("Te \u{0416}"),
            Err(InvalidDefinitionId { unmapped: Some('\u{0416}') })
        );
        assert!(matches!(
            CardDefinitionId::from_full_name("Te \u{0416}"),
            Err(InvalidDefinitionId { unmapped: Some('\u{0416}') })
        ));
    }

    #[test]
    fn definition_id_rejects_invalid_shapes() {
        for invalid in ["", "TFC", "tfc_x", "-tfc", "tfc-", "tf--c", "tfc 1"] {
            let parsed = CardDefinitionId::from_str(invalid);
            assert_eq!(parsed, Err(InvalidDefinitionId { unmapped: None }), "for {invalid:?}");
        }
    }

    #[test]
    fn definition_id_accepts_valid_slug() {
        assert_eq!(
            CardDefinitionId::from_str("ariel-spectacular-singer"),
            Ok(CardDefinitionId("ariel-spectacular-singer".to_owned()))
        );
    }

    #[test]
    fn definition_id_from_full_name_derives_the_slug() {
        assert_eq!(
            CardDefinitionId::from_full_name("Ariel \u{2013} Spectacular Singer"),
            Ok(CardDefinitionId("ariel-spectacular-singer".to_owned()))
        );
        assert_eq!(
            CardDefinitionId::from_full_name("\u{2603}"),
            Err(InvalidDefinitionId { unmapped: None })
        );
    }

    #[test]
    fn any_name_matching_includes_main_and_additional_names() {
        let name = CardName {
            name: "Sulley & Boo".to_owned(),
            also_named: vec!["Sulley".to_owned(), "Boo".to_owned()],
        };
        assert!(name.matches_any_name("Sulley & Boo"));
        assert!(name.matches_any_name("Sulley"));
        assert!(name.matches_any_name("Boo"));
        assert!(!name.matches_any_name("Randall"));
    }

    #[test]
    fn printed_name_matching_ignores_additional_names() {
        let name = CardName {
            name: "Sulley & Boo".to_owned(),
            also_named: vec!["Sulley".to_owned(), "Boo".to_owned()],
        };
        assert!(name.matches_printed_name("Sulley & Boo"));
        assert!(!name.matches_printed_name("Sulley"));
    }

    #[test]
    fn dual_named_cards_share_any_name() {
        let sulley_boo = CardName {
            name: "Sulley & Boo".to_owned(),
            also_named: vec!["Sulley".to_owned(), "Boo".to_owned()],
        };
        let merlin = CardName { name: "Merlin's Wand".to_owned(), also_named: vec![] };
        assert!(sulley_boo.shares_any_name(&sulley_boo));
        assert!(!sulley_boo.shares_any_name(&merlin));
    }

    #[test]
    fn dual_named_reminder_text_spells_the_additional_names() {
        // The Set 4 Flotsam & Jetsam print: two names generate the
        // parenthetical "counts as being named both X and Y" reminder.
        let eels = CardName {
            name: "Flotsam & Jetsam".to_owned(),
            also_named: vec!["Flotsam".to_owned(), "Jetsam".to_owned()],
        };
        assert_eq!(
            eels.also_named_reminder_text(),
            "(This character counts as being named both Flotsam and Jetsam.)"
        );
        let single = CardName { name: "Merlin".to_owned(), also_named: vec!["Merlin".to_owned()] };
        assert_eq!(
            single.also_named_reminder_text(),
            "(This character counts as being named Merlin.)"
        );
        let triple = CardName {
            name: "A B C".to_owned(),
            also_named: vec!["A".to_owned(), "B".to_owned(), "C".to_owned()],
        };
        assert_eq!(
            triple.also_named_reminder_text(),
            "(This character counts as being named A, B, C.)"
        );
    }

    #[test]
    fn dual_named_card_rules_text_carries_the_name_reminder() {
        let mut definition = CardDefinition {
            id: CardDefinitionId::from_str("flotsam-jetsam-entangling-eels").expect("valid id"),
            name: CardName {
                name: "Flotsam & Jetsam".to_owned(),
                also_named: vec!["Flotsam".to_owned(), "Jetsam".to_owned()],
            },
            inks: InkSet::from_vec(vec![Ink::Amethyst]).expect("inks"),
            cost: 6,
            inkable: true,
            kind: CardKind::Character {
                version: "Entangling Eels".to_owned(),
                strength: 5,
                willpower: 5,
                lore: 2,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        assert_eq!(
            definition.rules_text(),
            "(This character counts as being named both Flotsam and Jetsam.)"
        );
        definition.name.also_named.clear();
        assert_eq!(definition.rules_text(), "");
    }

    #[test]
    fn ink_set_rejects_empty_collection() {
        assert_eq!(InkSet::from_vec(vec![]), Err(InkSetError::Empty));
    }

    #[test]
    fn set_two_classifications_are_known_and_unknown_values_are_not() {
        for value in ["Knight", "Seven Dwarfs"] {
            assert!(Classification::from_unchecked(value.to_owned()).is_known(), "{value}");
        }
        assert!(!Classification::from_unchecked("Made-Up".to_owned()).is_known());
    }

    #[test]
    fn later_set_classifications_are_known_and_the_registry_stays_sorted() {
        for value in ["Hunny", "Madrigal", "Puppy", "Racer"] {
            assert!(Classification::from_unchecked(value.to_owned()).is_known(), "{value}");
        }
        assert!(KNOWN_CLASSIFICATIONS.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn case_insensitive_lookup_resolves_the_registered_casing() {
        assert_eq!(
            Classification::from_case_insensitive("dragon").as_ref().map(Classification::as_str),
            Some("Dragon")
        );
        assert_eq!(
            Classification::from_case_insensitive("seven dwarfs")
                .as_ref()
                .map(Classification::as_str),
            Some("Seven Dwarfs")
        );
        assert_eq!(Classification::from_case_insensitive("made-up"), None);
    }

    #[test]
    fn ink_set_rejects_duplicate_ink() {
        assert_eq!(
            InkSet::from_vec(vec![Ink::Ruby, Ink::Ruby]),
            Err(InkSetError::DuplicateInk(Ink::Ruby))
        );
    }

    #[test]
    fn ink_set_accepts_single_and_multi_ink_collections() {
        let single = InkSet::from_vec(vec![Ink::Steel]).expect("single ink");
        let dual = InkSet::from_vec(vec![Ink::Amber, Ink::Ruby]).expect("dual ink");
        assert_eq!(single.as_slice(), &[Ink::Steel]);
        assert!(dual.contains(Ink::Amber) && dual.contains(Ink::Ruby));
    }

    #[test]
    fn ink_set_is_subset_of_detects_missing_ink() {
        let deck = InkSet::from_vec(vec![Ink::Amber, Ink::Ruby]).expect("deck inks");
        let card = InkSet::from_vec(vec![Ink::Amber]).expect("card ink");
        let foreign = InkSet::from_vec(vec![Ink::Steel]).expect("card ink");
        assert!(card.is_subset_of(&deck));
        assert!(!foreign.is_subset_of(&deck));
    }

    #[test]
    fn character_kind_exposes_version_and_other_kinds_do_not() {
        let character = CardKind::Character {
            version: "Spectacular Singer".to_owned(),
            strength: 2,
            willpower: 3,
            lore: 1,
        };
        assert_eq!(character.version(), Some("Spectacular Singer"));
        assert_eq!(CardKind::Item.version(), None);
    }

    #[test]
    fn character_full_name_appends_version_with_en_dash() {
        let definition = CardDefinition {
            id: CardDefinitionId::from_full_name("Ariel \u{2013} Spectacular Singer")
                .expect("valid id"),
            name: CardName { name: "Ariel".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amethyst]).expect("inks"),
            cost: 3,
            inkable: true,
            kind: CardKind::Character {
                version: "Spectacular Singer".to_owned(),
                strength: 2,
                willpower: 3,
                lore: 1,
            },
            classifications: vec![Classification::from_unchecked("Dreamborn".to_owned())],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        assert_eq!(definition.full_name(), "Ariel \u{2013} Spectacular Singer");
        assert_eq!(
            definition.expected_id(),
            Ok(CardDefinitionId("ariel-spectacular-singer".to_owned()))
        );
    }

    #[test]
    fn rules_text_assembles_generated_reminders_and_ability_lines() {
        let character = CardDefinition {
            id: CardDefinitionId::from_str("jasmine-queen-of-agrabah").expect("valid id"),
            name: CardName { name: "Jasmine".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Sapphire]).expect("inks"),
            cost: 5,
            inkable: true,
            kind: CardKind::Character {
                version: "Queen of Agrabah".to_owned(),
                strength: 2,
                willpower: 5,
                lore: 2,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![Keyword::Shift {
                cost: Box::new(crate::expression::CostExpr::Ink(
                    crate::expression::ValueExpr::Fixed(3),
                )),
                target_requirement: crate::expression::ShiftTargetRequirement::SameName,
            }],
            abilities: vec![AbilityExpr::Unencoded {
                name: "CARETAKER".to_owned(),
                kind: crate::expression::UnencodedAbilityKind::Triggered,
                text: "When you play this character and whenever she quests, you may remove up to 2 damage from each of your characters.".to_owned(),
            }],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        assert_eq!(
            character.rules_text(),
            "Shift 3 (You may pay 3 {I} to play this on top of one of your characters named Jasmine.)\n\
             CARETAKER When you play this character and whenever she quests, you may remove up to 2 damage from each of your characters."
        );

        let song = CardDefinition {
            id: CardDefinitionId::from_str("be-prepared").expect("valid id"),
            name: CardName { name: "Be Prepared".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Ruby]).expect("inks"),
            cost: 7,
            inkable: false,
            kind: CardKind::Action { song: true },
            classifications: vec![],
            text: "Banish all characters.".to_owned(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        assert_eq!(
            song.rules_text(),
            "(A character with cost 7 or more can {E} to sing this song for free.)\nBanish all characters."
        );

        // CR 8.12.1: a Sing Together song prints only the Sing Together
        // reminder, not the ordinary single-singer reminder as well.
        let mut sing_together = song;
        sing_together.keywords = vec![Keyword::SingTogether(7)];
        assert_eq!(
            sing_together.rules_text(),
            "Sing Together 7 (Any number of your or your teammates' characters with total cost 7 \
             or more may {E} to sing this song for free.)\nBanish all characters."
        );
    }

    #[test]
    fn action_full_name_is_the_plain_name() {
        let definition = CardDefinition {
            id: CardDefinitionId::from_str("smash").expect("valid id"),
            name: CardName { name: "Smash".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Steel]).expect("inks"),
            cost: 3,
            inkable: true,
            kind: CardKind::Action { song: false },
            classifications: vec![],
            text: "Deal 3 damage to chosen character.".to_owned(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        };
        assert_eq!(definition.full_name(), "Smash");
        assert_eq!(definition.expected_id(), Ok(definition.id.clone()));
    }

    #[test]
    fn set_number_rejects_zero() {
        assert!(SetNumber::new(0).is_err());
        assert_eq!(SetNumber::new(1).expect("valid set"), SetNumber::new(1).expect("valid set"));
    }

    #[test]
    fn set_code_rejects_invalid_characters() {
        assert!(SetCode::new("TFC").is_err());
        assert!(SetCode::new("t-c").is_err());
        assert_eq!(SetCode::new("tfc").expect("valid code").as_str(), "tfc");
    }

    #[test]
    fn schema_version_current_is_version_two() {
        assert!(SchemaVersion::CURRENT.is_current());
        assert_eq!(SchemaVersion::CURRENT.get(), 2);
        assert_eq!(SchemaVersion::default(), SchemaVersion::CURRENT);
        assert!(!SchemaVersion(1).is_current(), "version 1 needs the migration");
        assert!(!SchemaVersion(3).is_current());
    }
}
