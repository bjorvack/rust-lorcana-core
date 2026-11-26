//! RON loading for card files and set manifests.
//!
//! The loader owns filesystem access and converts RON text into typed
//! definitions, reporting failures as diagnostics with stable codes and
//! source locations. Structural and semantic validation happen after
//! parsing; this module only proves the text is well-formed per the
//! schema, including unknown-field rejection via `deny_unknown_fields`.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use lorcana_core::schema::{CardFile, SetDef};

/// A stable machine-readable failure class.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DiagnosticCode {
    /// The text could not be parsed per the schema, including unknown
    /// fields and unknown variants.
    Parse,
    /// The file could not be read.
    Io,
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse => f.write_str("parse"),
            Self::Io => f.write_str("io"),
        }
    }
}

/// A load failure with a stable code, source location, and human-readable
/// message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The stable failure class.
    pub code: DiagnosticCode,
    /// The source file the failure came from.
    pub file: PathBuf,
    /// The one-based line, when known.
    pub line: Option<usize>,
    /// The one-based column, when known.
    pub column: Option<usize>,
    /// The human-readable detail.
    pub message: String,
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

fn parse_ron<T: DeserializeOwned>(file: &Path, input: &str) -> Result<T, Diagnostic> {
    ron::from_str(input).map_err(|error| Diagnostic {
        code: DiagnosticCode::Parse,
        file: file.to_path_buf(),
        line: Some(error.span.start.line),
        column: Some(error.span.start.col),
        message: error.code.to_string(),
    })
}

fn read_file(path: &Path) -> Result<String, Diagnostic> {
    std::fs::read_to_string(path).map_err(|error| Diagnostic {
        code: DiagnosticCode::Io,
        file: path.to_path_buf(),
        line: None,
        column: None,
        message: error.to_string(),
    })
}

/// Parses a card file from RON text without touching the filesystem.
///
/// # Errors
///
/// Returns a [`Diagnostic`] with code [`DiagnosticCode::Parse`] when the
/// text is malformed, uses unknown fields, or contains unknown variants.
pub fn parse_card_file(file: &Path, input: &str) -> Result<CardFile, Diagnostic> {
    parse_ron(file, input)
}

/// Loads and parses a card file from disk.
///
/// # Errors
///
/// Returns a [`Diagnostic`] with code [`DiagnosticCode::Io`] when the file
/// cannot be read and [`DiagnosticCode::Parse`] when it cannot be parsed.
pub fn load_card_file(path: &Path) -> Result<CardFile, Diagnostic> {
    let input = read_file(path)?;
    parse_ron(path, &input)
}

/// Parses a set manifest from RON text without touching the filesystem.
///
/// # Errors
///
/// Returns a [`Diagnostic`] with code [`DiagnosticCode::Parse`] when the
/// text is malformed, uses unknown fields, or contains unknown variants.
pub fn parse_set_manifest(file: &Path, input: &str) -> Result<SetDef, Diagnostic> {
    parse_ron(file, input)
}

/// Loads and parses a set manifest from disk.
///
/// # Errors
///
/// Returns a [`Diagnostic`] with code [`DiagnosticCode::Io`] when the file
/// cannot be read and [`DiagnosticCode::Parse`] when it cannot be parsed.
pub fn load_set_manifest(path: &Path) -> Result<SetDef, Diagnostic> {
    let input = read_file(path)?;
    parse_ron(path, &input)
}
