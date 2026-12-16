//! Comment-scanning edges of the canonical formatter, driven through the
//! public `format_card_file_text` seam: `//` inside string literals and
//! escaped quotes must survive a round trip, and a lone `/` outside a
//! string is not a comment (it surfaces as a parse error instead).

use std::path::Path;

use lorcana_cards::format::format_card_file_text;

const ESCAPED_QUOTES_WITH_SLASHES: &str = "CardFile(schema_version: 2, definition: CardDefinition(id: \"fmt-escape\", name: CardName(name: \"Fmt Escape\", also_named: []), inks: [Steel], cost: 3, inkable: true, kind: Action(song: false), classifications: [], text: \"He said \\\"hi//there\\\" then left.\", effects: [], play_options: []))";

#[test]
fn slashes_and_escaped_quotes_inside_strings_are_not_comments() {
    let path = Path::new("cards/fmt-escape.ron");
    let formatted = format_card_file_text(path, ESCAPED_QUOTES_WITH_SLASHES).expect("formats");
    // The escaped quotes and the slashes survived the round trip intact:
    // the scanner tracked the escapes instead of ending the string early.
    assert!(formatted.contains("\\\"hi//there\\\""), "{formatted}");
}

#[test]
fn a_lone_slash_outside_strings_is_not_a_comment() {
    // The comment scan passes the input through; the RON parser then
    // rejects it, so the error is a parse failure, not a comment refusal.
    let error = format_card_file_text(Path::new("cards/stray-slash.ron"), "CardFile( / )")
        .expect_err("parses not");
    assert!(!error.contains("comments"), "{error}");
}
