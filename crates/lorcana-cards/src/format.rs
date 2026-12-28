//! Canonical RON layout for card files.
//!
//! Formatting deserialises through the real schema types and re-serialises
//! with one pinned `PrettyConfig`, so the output is always schema-valid and
//! every writer (CLI `fmt`, `show`, and the sample renderer) emits the same
//! layout. A `ron` upgrade that changes the layout therefore surfaces as a
//! visible `fmt --check` reformat instead of silent drift.

use std::path::Path;

use crate::loader;

/// The single pinned RON layout used by every writer.
fn pretty_config() -> ron::ser::PrettyConfig {
    // `PrettyConfig` is `#[non_exhaustive]`, so the pinned fields are set by
    // mutation instead of a struct expression.
    let mut config = ron::ser::PrettyConfig::default();
    config.struct_names = true;
    config.indentor = "    ".into();
    // ron defaults to `\r\n` on Windows; the committed card files are LF, so
    // the canonical layout pins the newline on every platform.
    config.new_line = "\n".into();
    config
}

/// Serialises a value with the pinned canonical layout.
///
/// # Errors
///
/// Returns the `ron` error message when the value cannot be serialised.
pub fn to_canonical_ron<T: serde::Serialize>(value: &T) -> Result<String, String> {
    ron::ser::to_string_pretty(value, pretty_config()).map_err(|error| error.to_string())
}

/// Formats card-file RON text through the real types.
///
/// # Errors
///
/// Returns an error message when the text contains a comment — refused
/// because a round trip would silently drop it — or when the text does not
/// parse against the schema.
pub fn format_card_file_text(file: &Path, input: &str) -> Result<String, String> {
    if contains_comment(input) {
        return Err(format!(
            "{}: contains comments; formatting is refused because a round trip would drop them",
            file.display()
        ));
    }
    let card_file =
        loader::parse_card_file(file, input).map_err(|diagnostic| diagnostic.to_string())?;
    to_canonical_ron(&card_file)
}

/// Whether `input` carries a `//` comment outside string literals. RON
/// string literals may legally contain `//` (a URL in card text), so the
/// scan tracks quotes and backslash escapes.
fn contains_comment(input: &str) -> bool {
    let mut in_string = false;
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => in_string = !in_string,
            '\\' if in_string => {
                chars.next();
            }
            '/' if !in_string && chars.next() == Some('/') => return true,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorcana_core::schema::CardFile;

    const COMPACT_SAMPLE: &str = "CardFile(schema_version:1,definition:CardDefinition(id:\"fmt-sample\",name:CardName(name:\"Fmt Sample\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Action(song:false),classifications:[],text:\"Deal 3 damage to chosen character.\",effects:[DealDamage(target:Select(CardSelection(query:CardQuery(zone:Play,owner:Any,card_type:Character),quantity:Exactly(1))),amount:Exactly(Fixed(3)))]))";

    fn sample_path() -> &'static Path {
        Path::new("cards/fmt-sample.ron")
    }

    #[test]
    fn formatting_is_idempotent() {
        let once = format_card_file_text(sample_path(), COMPACT_SAMPLE).expect("formats");
        let twice = format_card_file_text(sample_path(), &once).expect("reformats");
        assert_eq!(once, twice);
    }

    #[test]
    fn formatting_changes_no_loaded_value() {
        let formatted = format_card_file_text(sample_path(), COMPACT_SAMPLE).expect("formats");
        let before: CardFile = ron::from_str(COMPACT_SAMPLE).expect("compact parses");
        let after: CardFile = ron::from_str(&formatted).expect("formatted parses");
        assert_eq!(before, after);
    }

    #[test]
    fn a_card_carrying_not_card_type_survives_the_fmt_round_trip() {
        // The file text is written as the formatter canonically emits it:
        // the serializer writes the query field as `Option<&KindFilter>`,
        // i.e. `Some(Item)`, so `card fmt` must parse its own emission back
        // instead of rewriting it into an unparseable file.
        let with_exclusion =
            COMPACT_SAMPLE.replace("card_type:Character", "card_type:Any,not_card_type:Some(Item)");
        let formatted = format_card_file_text(sample_path(), &with_exclusion)
            .expect("canonical emission parses and formats");
        assert!(formatted.contains("not_card_type: Some(Item)"), "{formatted}");
        let reformatted =
            format_card_file_text(sample_path(), &formatted).expect("formatted text reparses");
        assert_eq!(formatted, reformatted, "fmt is idempotent for the exclusion field");
    }

    #[test]
    fn files_with_comments_are_refused() {
        let commented = "// provenance\nCardFile()";
        let error = format_card_file_text(sample_path(), commented).expect_err("refused");
        assert!(error.contains("comments"), "{error}");
    }

    #[test]
    fn comment_detection_ignores_slashes_inside_strings() {
        assert!(!contains_comment("CardFile(... text: \"see https://example.com\" ...)"));
        assert!(contains_comment("CardFile() // tail comment"));
    }
}
