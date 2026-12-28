//! Diagnostics: stable machine-readable failure codes with source context.
//!
//! Every rejection in the catalog carries a stable code so tests and
//! tooling can assert failure classes without depending on prose, plus the
//! source file and, where the failure is textual, a line and column.

use std::fmt;
use std::path::{Path, PathBuf};

/// A stable machine-readable failure class.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DiagnosticCode {
    /// The text could not be parsed per the schema, including unknown
    /// fields and unknown variants.
    Parse,
    /// The file could not be read.
    Io,
    /// The filename stem does not match the file's contents: a definition
    /// file's stem must equal the definition ID, and a printings file's
    /// stem must be its set manifest's stem plus `-printings`.
    FilenameMismatch,
    /// The definition ID does not equal the slug of its full name.
    DefinitionIdMismatch,
    /// Two definitions in one corpus claim the same gameplay ID.
    DuplicateDefinitionId,
    /// Two printings share the set and collector-number combination.
    DuplicatePrinting,
    /// A printing references a definition ID that has no card file.
    DanglingDefinitionReference,
    /// A definition has no printing in any set printings file.
    MissingPrinting,
    /// The ink collection is empty or lists an ink twice.
    InvalidInkSet,
    /// The card kind exists in the schema but has no implemented runtime.
    UnsupportedCardKind,
    /// A printed numeric value is outside its sensible bounds.
    NumericBound,
    /// A required name is empty.
    EmptyName,
    /// A keyword carries a parameter outside its sensible range.
    InvalidKeywordParameter,
    /// A multi-keyword grant lists no keywords.
    EmptyKeywordGrant,
    /// The set code is not non-empty lowercase alphanumeric.
    InvalidSetCode,
    /// The set name is empty.
    EmptySetName,
    /// The release date is not a `YYYY-MM-DD` calendar-shaped date.
    InvalidReleaseDate,
    /// A character-only operation is used by an action or item definition.
    CharacterOnlyOperation,
    /// The Sing play option is used on a card that is not a song.
    SongOnlyPlayOption,
    /// A reference names a binding that no earlier effect step established.
    UnresolvedBinding,
    /// A printing references a set that has no manifest.
    UnknownSetReference,
    /// Two set manifests declare the same set number.
    DuplicateSetNumber,
    /// The file's schema version is not understood by this loader.
    UnsupportedSchemaVersion,
    /// A classification value is not in the allowed-value registry.
    InvalidClassification,
    /// A grant references an ability the definition does not carry.
    UnresolvedAbilityReference,
    /// A play option is not valid for the card kind or its cost shape.
    InvalidPlayOption,
    /// A cost set has no branches.
    EmptyCostSet,
    /// A fixed cost amount is negative.
    NegativeCostAmount,
    /// A cost selection draws from a zone the payment cannot act on.
    CostSelectionZone,
    /// One unordered cost set claims the same payment action twice.
    DuplicateCostObligation,
    /// A counter cost does not use an exact quantity.
    NonExactCounterQuantity,
    /// A trigger predicate uses a player scope that cannot be resolved
    /// when triggers match events, such as the iterated player.
    InvalidTriggerScope,
    /// A version-1 triggered ability sets both the `condition` field and
    /// the legacy `guard`/`resolution_condition` fields, so the migration
    /// cannot tell which timing was meant.
    MixedAbilityCondition,
    /// A version-1 triggered ability's legacy `guard` and
    /// `resolution_condition` carry different expressions, which the
    /// single-condition model cannot represent without review; the
    /// migration refuses the card.
    DivergentAbilityCondition,
    /// A current-version triggered ability still uses the legacy
    /// `guard`/`resolution_condition` fields instead of `condition`.
    LegacyAbilityCondition,
    /// A card-authored ability has no printed name.
    MissingAbilityName,
    /// A song lists the Sing play option, which its song kind already
    /// provides.
    RedundantPlayOption,
    /// A definition lists a Shift play option without carrying the Shift
    /// keyword that provides it.
    ShiftOptionWithoutKeyword,
    /// A non-action definition stores rules text outside its abilities.
    MisplacedCardText,
    /// The schema migration could not rewrite a card without changing its
    /// loaded semantics or its printed text.
    MigrationMismatch,
    /// A triggered ability lists the same trigger twice.
    DuplicateAbilityTrigger,
    /// A card-authored ability carries the engine-reserved `origin` field.
    ReservedAbilityOrigin,
    /// Two abilities of one definition print the same name.
    DuplicateAbilityName,
    /// A card carries an unencoded placeholder, reported with the card and
    /// ability name so a missing encoding is visible data.
    UnencodedAbility,
    /// A placeholder reached effect resolution; placeholders are rejected
    /// at game setup and can never resolve.
    UnencodedEffect,
    /// A proposed-event predicate or value appears outside a replacement
    /// evaluation, where no proposed event exists to read.
    ProposedEventOutsideReplacement,
    /// An any-of static target lists no alternative queries, so it can
    /// never match and the modifier is a silent no-op.
    EmptyAnyOfTarget,
    /// A player-referencing value names a player scope that cannot resolve
    /// to a single player, such as a multi-opponent or binding-derived
    /// scope in a player-lore value.
    InvalidValuePlayerScope,
    /// An enters-play-exerted static marker carries a condition or a
    /// duration other than while-source-in-play; the play paths honor only
    /// the unconditional form, so another shape would silently apply as
    /// unconditional.
    InvalidEntryMarker,
    /// A location-only operation is used by a definition that is not a
    /// location.
    LocationOnlyOperation,
    /// A player-selection effect is not resolvable: the selection is not
    /// the player form, it carries no ranking criterion so it has no
    /// candidate set, or the ranking query scopes its owner to a single
    /// player so the matches cannot group by each card's owner.
    InvalidPlayerSelection,
}

impl DiagnosticCode {
    /// The stable code string used by tests and tooling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Parse => "parse",
            Self::Io => "io",
            Self::FilenameMismatch => "filename-mismatch",
            Self::DefinitionIdMismatch => "definition-id-mismatch",
            Self::DuplicateDefinitionId => "duplicate-definition-id",
            Self::DuplicatePrinting => "duplicate-printing",
            Self::DanglingDefinitionReference => "dangling-definition-reference",
            Self::MissingPrinting => "missing-printing",
            Self::InvalidInkSet => "invalid-ink-set",
            Self::UnsupportedCardKind => "unsupported-card-kind",
            Self::NumericBound => "numeric-bound",
            Self::EmptyName => "empty-name",
            Self::InvalidKeywordParameter => "invalid-keyword-parameter",
            Self::EmptyKeywordGrant => "empty-keyword-grant",
            Self::InvalidSetCode => "invalid-set-code",
            Self::EmptySetName => "empty-set-name",
            Self::InvalidReleaseDate => "invalid-release-date",
            Self::CharacterOnlyOperation => "character-only-operation",
            Self::SongOnlyPlayOption => "song-only-play-option",
            Self::UnresolvedBinding => "unresolved-binding",
            Self::UnknownSetReference => "unknown-set-reference",
            Self::DuplicateSetNumber => "duplicate-set-number",
            Self::UnsupportedSchemaVersion => "unsupported-schema-version",
            Self::InvalidClassification => "invalid-classification",
            Self::UnresolvedAbilityReference => "unresolved-ability-reference",
            Self::InvalidPlayOption => "invalid-play-option",
            Self::EmptyCostSet => "empty-cost-set",
            Self::NegativeCostAmount => "negative-cost-amount",
            Self::CostSelectionZone => "cost-selection-zone",
            Self::DuplicateCostObligation => "duplicate-cost-obligation",
            Self::NonExactCounterQuantity => "non-exact-counter-quantity",
            Self::InvalidTriggerScope => "invalid-trigger-scope",
            Self::MixedAbilityCondition => "mixed-ability-condition",
            Self::DivergentAbilityCondition => "divergent-ability-condition",
            Self::LegacyAbilityCondition => "legacy-ability-condition",
            Self::MissingAbilityName => "missing-ability-name",
            Self::RedundantPlayOption => "redundant-play-option",
            Self::ShiftOptionWithoutKeyword => "shift-option-without-keyword",
            Self::MisplacedCardText => "misplaced-card-text",
            Self::MigrationMismatch => "migration-mismatch",
            Self::DuplicateAbilityTrigger => "duplicate-ability-trigger",
            Self::ReservedAbilityOrigin => "reserved-ability-origin",
            Self::DuplicateAbilityName => "duplicate-ability-name",
            Self::UnencodedAbility => "unencoded-ability",
            Self::InvalidPlayerSelection => "invalid-player-selection",
            Self::UnencodedEffect => "unencoded-effect",
            Self::ProposedEventOutsideReplacement => "proposed-event-outside-replacement",
            Self::EmptyAnyOfTarget => "empty-any-of-target",
            Self::InvalidValuePlayerScope => "invalid-value-player-scope",
            Self::InvalidEntryMarker => "invalid-entry-marker",
            Self::LocationOnlyOperation => "location-only-operation",
        }
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A load or validation failure with a stable code, source location, and
/// human-readable message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The stable failure class.
    pub code: DiagnosticCode,
    /// The source file the failure came from.
    pub file: PathBuf,
    /// The one-based line, when the failure is textual.
    pub line: Option<usize>,
    /// The one-based column, when the failure is textual.
    pub column: Option<usize>,
    /// The human-readable detail.
    pub message: String,
}

impl Diagnostic {
    /// Builds a file-level diagnostic without a textual position.
    #[must_use]
    pub fn at_file(code: DiagnosticCode, file: &Path, message: impl Into<String>) -> Self {
        Self { code, file: file.to_path_buf(), line: None, column: None, message: message.into() }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)?;
        if let Some(line) = self.line {
            write!(f, " at line {line}")?;
            if let Some(column) = self.column {
                write!(f, ", column {column}")?;
            }
        }
        write!(f, " in {}", self.file.display())
    }
}

impl std::error::Error for Diagnostic {}
