//! Process-seam integration tests for the `lorcana-cli` binary.
//!
//! The binary is spawned through `std::process::Command` (via
//! `CARGO_BIN_EXE_lorcana-cli`) and tests assert observable behavior:
//! exit codes, report lines, and file effects. Mutating commands (`fmt`
//! write mode, `migrate`, `import-set --write`) only ever run against
//! throwaway directories under the system temp dir, never against the
//! repository's own `cards/` tree; read-only commands also run against the
//! real catalog to prove the default cards-directory resolution.
//!
//! Covered command families: dispatch and argument errors, the read-only
//! catalog commands, `fmt` idempotence, `migrate` splitting and refusal,
//! `import-set` dry-run/write/check arms against the pinned research
//! snapshot, and `draft` suggestion output.
//!
//! Missed-branch lines closed (coverage scan of 2026-12-16): `main.rs` 200,
//! 275, 595, 654; `import_set.rs` 62, 305, 448, 960, 972, 1021, 1031;
//! `draft.rs` 76, 159, 168, 245.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use lorcana_cards::format::to_canonical_ron;
use lorcana_cards::loader;
use lorcana_core::expression::{
    AbilityExpr, Duration, EffectExpr, Keyword, PlayerRef, StaticAbility, StaticModifier,
    StaticTarget, UnencodedAbilityKind, ValueExpr,
};
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardFile, CardKind, CardName, Ink, InkSet, SchemaVersion,
};

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

/// One binary invocation's observable outcome.
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run(args: &[&str]) -> Run {
    run_in(&std::env::temp_dir(), args)
}

fn run_in(dir: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_lorcana-cli"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("spawn lorcana-cli");
    Run {
        code: output.status.code().expect("exit code"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn assert_exit(run: &Run, expected: i32) {
    assert_eq!(run.code, expected, "stdout:\n{}\nstderr:\n{}", run.stdout, run.stderr);
}

/// A unique temporary directory, removed on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir()
            .join(format!("lorcana-cli-e2e-{}-{label}-{unique}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        TempDir { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The repository's real `cards/` directory; read-only commands may use it.
fn repo_cards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

/// Every file under `dir`, recursively, as a comparable set.
fn directory_listing(dir: &Path) -> BTreeSet<PathBuf> {
    let mut paths = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current).expect("read dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                paths.insert(path);
            }
        }
    }
    paths
}

// ---------------------------------------------------------------------------
// Static fixtures
// ---------------------------------------------------------------------------

/// A compact (non-canonical) action card, the input shape `fmt` rewrites.
const COMPACT_CARD: &str = "CardFile(schema_version:2,definition:CardDefinition(id:\"fmt-sample\",name:CardName(name:\"Fmt Sample\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Action(song:false),classifications:[],text:\"Deal 3 damage to chosen character.\",effects:[DealDamage(target:Select(CardSelection(query:CardQuery(zone:Play,owner:Any,card_type:Character),quantity:Exactly(1))),amount:Exactly(Fixed(3)))]))";

const MANIFEST: &str = "SetDef(schema_version:2,number:1,code:Some(\"tfc\"),name:\"The First Chapter\",release_date:\"2023-08-18\",expected_gameplay_cards:Some(1))";

const PRINTINGS: &str = "PrintingsFile(schema_version:2,printings:[PrintingEntry(definition:\"fmt-sample\",collector_number:\"099\",rarity:Uncommon,language:\"en\")])";

const V1_MANIFEST_MULTILINE: &str = "SetDef(\n    schema_version: 1,\n    number: 1,\n    code: Some(\"tfc\"),\n    name: \"The First Chapter\",\n    release_date: \"2023-08-18\",\n    expected_gameplay_cards: Some(1),\n)\n";

/// A version-1 manifest whose version line is not the exact
/// `schema_version: 1,` text `migrate` rewrites.
const V1_MANIFEST_COMPACT: &str = "SetDef(schema_version:1,number:1,code:Some(\"tfc\"),name:\"The First Chapter\",release_date:\"2023-08-18\",expected_gameplay_cards:Some(1))";

const DRAFT_MANIFEST: &str = "SetDef(schema_version:2,number:1,code:Some(\"tfc\"),name:\"The First Chapter\",release_date:\"2023-08-18\",expected_gameplay_cards:Some(2))";

const DRAFT_PRINTINGS: &str = "PrintingsFile(schema_version:2,printings:[PrintingEntry(definition:\"draft-sample-hero\",collector_number:\"001\",rarity:Common,language:\"en\"),PrintingEntry(definition:\"draft-sample-verse\",collector_number:\"002\",rarity:Common,language:\"en\")])";

/// A committed printings file for the copied Mickey card with three drift
/// shapes: a changed rarity (#051), a changed language (#208), and a
/// collector number the snapshot does not know (#999).
const MICKEY_DRIFT_PRINTINGS: &str = r#"PrintingsFile(
    schema_version: 2,
    printings: [
        PrintingEntry(
            definition: "mickey-mouse-wayward-sorcerer",
            collector_number: "051",
            rarity: Common,
            language: "en",
        ),
        PrintingEntry(
            definition: "mickey-mouse-wayward-sorcerer",
            collector_number: "208",
            rarity: Enchanted,
            language: "fr",
        ),
        PrintingEntry(
            definition: "mickey-mouse-wayward-sorcerer",
            collector_number: "999",
            rarity: Legendary,
            language: "en",
        ),
    ],
)
"#;

/// Writes the one-card corpus (definition, manifest, printings) a catalog
/// command needs to load.
fn write_minimal_corpus(dir: &Path, card_text: &str) {
    std::fs::write(dir.join("fmt-sample.ron"), card_text).expect("write card");
    std::fs::create_dir_all(dir.join("sets")).expect("create sets dir");
    std::fs::write(dir.join("sets/set-1.ron"), MANIFEST).expect("write manifest");
    std::fs::write(dir.join("sets/set-1-printings.ron"), PRINTINGS).expect("write printings");
}

/// The compact sample re-expressed in the pre-split version-1 layout with
/// embedded printings, the input shape `migrate` splits.
fn v1_card() -> String {
    let mut sample = COMPACT_CARD.replacen("schema_version:2", "schema_version:1", 1);
    sample.pop(); // the closing ')' of CardFile
    sample.push_str(
        ",printings:[Printing(set:1,collector_number:\"099\",rarity:Uncommon,language:\"en\")])",
    );
    sample
}

/// A temp cards dir holding one real committed definition copied from the
/// repository catalog, so `import-set` compares it against the pinned
/// snapshot without touching the repository.
fn temp_with_committed_card(label: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new(label);
    let dest = dir.path().join("mickey-mouse-wayward-sorcerer.ron");
    std::fs::copy(repo_cards_dir().join("mickey-mouse-wayward-sorcerer.ron"), &dest)
        .expect("copy committed card");
    (dir, dest)
}

fn unencoded_ability(name: &str, kind: UnencodedAbilityKind, text: &str) -> AbilityExpr {
    AbilityExpr::Unencoded { name: name.to_owned(), kind, text: text.to_owned() }
}

/// Writes a two-card corpus for `draft`: a character carrying one encoded
/// static plus six `Unencoded` ability placeholders covering the draft
/// patterns and pattern misses, and an action with one encoded effect plus
/// one `Unencoded` effect placeholder.
fn write_draft_corpus(dir: &Path) {
    let hero = CardDefinition {
        id: "draft-sample-hero".parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: "Draft Sample".to_owned(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
        cost: 3,
        inkable: true,
        kind: CardKind::Character {
            version: "Hero".to_owned(),
            strength: 1,
            willpower: 2,
            lore: 1,
        },
        classifications: vec![],
        text: String::new(),
        keywords: vec![],
        abilities: vec![
            AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: Some("ENCODED GRANT".to_owned()),
                text: Some("This character gains Rush.".to_owned()),
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::GrantKeyword {
                    target: StaticTarget::Source,
                    keyword: Keyword::Rush,
                },
            })),
            unencoded_ability(
                "GETS STRONGER",
                UnencodedAbilityKind::Static,
                "gets +2 {S} this turn",
            ),
            unencoded_ability("GETS WEAKER", UnencodedAbilityKind::Static, "gets -1 {W}"),
            unencoded_ability("SWIFT", UnencodedAbilityKind::Static, "gains Ward"),
            // A sign with no digits and an unbraced stat word match no
            // modifier pattern.
            unencoded_ability("VAGUE BOOST", UnencodedAbilityKind::Static, "gets + {S}"),
            unencoded_ability("WORDY", UnencodedAbilityKind::Static, "gets +2 willpower"),
            // "every" is outside the sweep vocabulary ("all"/"each"/
            // "chosen"), so this banish wording matches no pattern.
            unencoded_ability(
                "BANISHER",
                UnencodedAbilityKind::Triggered,
                "banish every opposing character",
            ),
        ],
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    };
    let verse = CardDefinition {
        id: "draft-sample-verse".parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: "Draft Sample Verse".to_owned(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Steel]).expect("valid inks"),
        cost: 2,
        inkable: true,
        kind: CardKind::Action { song: false },
        classifications: vec![],
        text: "Gain 1 lore.".to_owned(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            EffectExpr::Unencoded { text: "chosen character gets +1 {W} this turn".to_owned() },
        ],
        play_options: vec![],
        deck_copy_limit: None,
    };
    for (name, definition) in [("draft-sample-hero", hero), ("draft-sample-verse", verse)] {
        let file = CardFile { schema_version: SchemaVersion::CURRENT, definition };
        std::fs::write(dir.join(format!("{name}.ron")), to_canonical_ron(&file).expect("renders"))
            .expect("write card");
    }
    std::fs::create_dir_all(dir.join("sets")).expect("create sets dir");
    std::fs::write(dir.join("sets/set-1.ron"), DRAFT_MANIFEST).expect("write manifest");
    std::fs::write(dir.join("sets/set-1-printings.ron"), DRAFT_PRINTINGS).expect("write printings");
}

// ---------------------------------------------------------------------------
// Dispatch and argument errors
// ---------------------------------------------------------------------------

#[test]
fn no_arguments_print_the_usage_and_exit_two() {
    let run = run(&[]);
    assert_exit(&run, 2);
    assert!(run.stderr.starts_with("error: usage: lorcana-cli"), "{}", run.stderr);
    assert!(run.stdout.is_empty(), "{}", run.stdout);
}

#[test]
fn help_flags_print_the_usage_and_exit_zero() {
    for flag in ["--help", "-h", "help"] {
        let run = run(&[flag]);
        assert_exit(&run, 0);
        assert!(run.stdout.starts_with("usage: lorcana-cli"), "{}", run.stdout);
        assert!(run.stdout.contains("primitives"), "{}", run.stdout);
    }
}

#[test]
fn unknown_command_exits_two_naming_the_command() {
    let run = run(&["frobnicate"]);
    assert_exit(&run, 2);
    assert!(run.stderr.contains("unknown command \"frobnicate\""), "{}", run.stderr);
    assert!(run.stderr.contains("usage: lorcana-cli"), "the usage follows the error");
}

#[test]
fn missing_cards_value_is_rejected() {
    let run = run(&["--cards"]);
    assert_exit(&run, 2);
    assert!(run.stderr.contains("--cards requires a path"), "{}", run.stderr);
}

#[test]
fn show_id_arguments_are_validated() {
    let missing = run(&["show"]);
    assert_exit(&missing, 2);
    assert!(missing.stderr.contains("show requires a card id"), "{}", missing.stderr);

    let invalid = run(&["show", "NOT VALID!"]);
    assert_exit(&invalid, 2);
    assert!(invalid.stderr.contains("invalid card id"), "{}", invalid.stderr);

    let unknown = run(&["show", "no-such-card"]);
    assert_exit(&unknown, 2);
    assert!(unknown.stderr.contains("unknown card id"), "{}", unknown.stderr);
}

#[test]
fn triage_filters_are_validated() {
    let status = run(&["triage", "--status", "Bogus"]);
    assert_exit(&status, 2);
    assert!(status.stderr.contains("unknown status"), "{}", status.stderr);

    let no_value = run(&["triage", "--status"]);
    assert_exit(&no_value, 2);
    assert!(no_value.stderr.contains("--status requires a value"), "{}", no_value.stderr);

    let option = run(&["triage", "--frobnicate"]);
    assert_exit(&option, 2);
    assert!(option.stderr.contains("unknown triage option"), "{}", option.stderr);
}

#[test]
fn import_set_flags_are_validated_before_any_snapshot_access() {
    let no_set = run(&["import-set"]);
    assert_exit(&no_set, 2);
    assert!(no_set.stderr.contains("import-set requires --set N"), "{}", no_set.stderr);

    let bad_set = run(&["import-set", "--set", "bogus"]);
    assert_exit(&bad_set, 2);
    assert!(bad_set.stderr.contains("--set expects a number"), "{}", bad_set.stderr);

    let bad_flag = run(&["import-set", "--set", "1", "--bogus"]);
    assert_exit(&bad_flag, 2);
    assert!(bad_flag.stderr.contains("unknown import-set flag"), "{}", bad_flag.stderr);

    // import_set.rs:62 — the mutually-exclusive guard.
    let exclusive = run(&["import-set", "--set", "1", "--write", "--check"]);
    assert_exit(&exclusive, 2);
    assert!(
        exclusive.stderr.contains("--write and --check are mutually exclusive"),
        "{}",
        exclusive.stderr
    );
}

#[test]
fn draft_id_arguments_are_validated() {
    let missing = run(&["draft"]);
    assert_exit(&missing, 2);
    assert!(missing.stderr.contains("draft requires a card id"), "{}", missing.stderr);

    let invalid = run(&["draft", "NOT VALID!"]);
    assert_exit(&invalid, 2);
    assert!(invalid.stderr.contains("invalid card id"), "{}", invalid.stderr);

    let unknown = run(&["draft", "no-such-card"]);
    assert_exit(&unknown, 2);
    assert!(unknown.stderr.contains("unknown card id"), "{}", unknown.stderr);
}

// ---------------------------------------------------------------------------
// Read-only commands against the repository's real catalog
// ---------------------------------------------------------------------------

#[test]
fn show_prints_a_keyworded_card_with_its_printings() {
    // main.rs:275 — the keywords-present branch of the summary renderer.
    let run = run(&["show", "aladdin-heroic-outlaw"]);
    assert_exit(&run, 0);
    assert!(run.stdout.contains("keywords:"), "{}", run.stdout);
    assert!(run.stdout.contains("- Shift"), "{}", run.stdout);
    assert!(run.stdout.contains("printings:"), "{}", run.stdout);
    assert!(run.stdout.contains("collector_number:"), "{}", run.stdout);
}

#[test]
fn show_ignores_non_file_entries_in_the_sets_dir() {
    // main.rs:200 — corpus loading skips directory entries under sets/.
    let dir = TempDir::new("sets-subdir");
    write_minimal_corpus(dir.path(), COMPACT_CARD);
    std::fs::create_dir_all(dir.path().join("sets/notes")).expect("create sets subdir");
    let run = run(&["show", "fmt-sample", "--cards", dir.path().to_str().expect("temp path")]);
    assert_exit(&run, 0);
    assert!(run.stdout.contains("Fmt Sample"), "{}", run.stdout);
    assert!(run.stdout.contains("printings:"), "{}", run.stdout);
}

#[test]
fn triage_lists_and_filters_the_real_matrix() {
    let all = run(&["triage"]);
    assert_exit(&all, 0);
    assert!(all.stdout.contains("Vanilla ("), "{}", all.stdout);
    assert!(all.stdout.contains("entries shown of 204 total"), "{}", all.stdout);

    let verified = run(&["triage", "--status", "Verified"]);
    assert_exit(&verified, 0);
    assert!(verified.stdout.contains("[Verified]"), "{}", verified.stdout);

    let damage = run(&["triage", "--family", "Damage"]);
    assert_exit(&damage, 0);
    assert!(damage.stdout.contains("entries shown of 204 total"), "{}", damage.stdout);
}

#[test]
fn gaps_reports_a_completed_set_in_strict_and_lenient_mode() {
    let lenient = run(&["gaps"]);
    assert_exit(&lenient, 0);
    assert!(lenient.stdout.contains("0 Pending"), "{}", lenient.stdout);
    assert!(lenient.stdout.contains("0 Encoded"), "{}", lenient.stdout);

    // The completion gate: zero gaps exit zero even with --strict.
    let strict = run(&["gaps", "--strict"]);
    assert_exit(&strict, 0);
}

#[test]
fn validate_reports_no_placeholders_in_strict_and_lenient_mode() {
    let lenient = run(&["validate"]);
    assert_exit(&lenient, 0);
    assert!(lenient.stdout.contains("no unencoded placeholders"), "{}", lenient.stdout);

    let strict = run(&["validate", "--strict"]);
    assert_exit(&strict, 0);
    assert!(strict.stdout.contains("no unencoded placeholders"), "{}", strict.stdout);
}

#[test]
fn fmt_check_passes_on_the_canonical_repo() {
    let run = run(&["fmt", "--check"]);
    assert_exit(&run, 0);
    assert!(run.stdout.is_empty(), "a formatted repo reports nothing: {}", run.stdout);
}

#[test]
fn primitives_print_the_authoring_vocabulary() {
    let run = run(&["primitives"]);
    assert_exit(&run, 0);
    for section in [
        "// EffectExpr::Sequence",
        "// AbilityExpr::Triggered",
        "// CostExpr::OneOf",
        "// PlayOption (normal play)",
        "// TriggerExpr::ThisCardPlayed",
        "// Duration::ThisTurn",
        "// Quantity::Exactly",
    ] {
        assert!(run.stdout.contains(section), "missing {section} in:\n{}", run.stdout);
    }
}

// ---------------------------------------------------------------------------
// fmt: canonical rewriting in a temp dir
// ---------------------------------------------------------------------------

#[test]
fn fmt_write_is_idempotent_and_check_mode_follows_suit() {
    // main.rs:595 — the already-formatted branch of the write loop.
    let dir = TempDir::new("fmt-idempotent");
    let cards = dir.path().to_str().expect("temp path");
    let card = dir.path().join("fmt-sample.ron");
    write_minimal_corpus(dir.path(), COMPACT_CARD);

    let check = run(&["fmt", "--check", "--cards", cards]);
    assert_exit(&check, 1);
    assert!(check.stdout.contains("not canonically formatted"), "{}", check.stdout);
    assert_eq!(std::fs::read_to_string(&card).expect("read"), COMPACT_CARD, "check never writes");

    let write = run(&["fmt", "--cards", cards]);
    assert_exit(&write, 0);
    let formatted = std::fs::read_to_string(&card).expect("read");
    assert_ne!(formatted, COMPACT_CARD, "write mode rewrote the compact card");

    let again = run(&["fmt", "--cards", cards]);
    assert_exit(&again, 0);
    assert_eq!(
        std::fs::read_to_string(&card).expect("read"),
        formatted,
        "a second write rewrites nothing"
    );

    let check = run(&["fmt", "--check", "--cards", cards]);
    assert_exit(&check, 0);
}

// ---------------------------------------------------------------------------
// migrate: version-1 splitting in a temp dir
// ---------------------------------------------------------------------------

#[test]
fn migrate_splits_a_version_one_corpus_in_a_temp_dir() {
    let dir = TempDir::new("migrate-ok");
    std::fs::write(dir.path().join("fmt-sample.ron"), v1_card()).expect("write v1 card");
    std::fs::create_dir_all(dir.path().join("sets")).expect("create sets dir");
    std::fs::write(dir.path().join("sets/set-1.ron"), V1_MANIFEST_MULTILINE)
        .expect("write manifest");
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["migrate", "--cards", cards]);
    assert_exit(&run, 0);
    assert!(
        run.stdout
            .contains("migrated 1 card files to schema version 2 and wrote 1 printings file(s)"),
        "{}",
        run.stdout
    );
    let card = std::fs::read_to_string(dir.path().join("fmt-sample.ron")).expect("read");
    assert!(card.contains("schema_version: 2"), "{card}");
    assert!(!card.contains("printings:"), "embedded printings are split out: {card}");
    assert!(dir.path().join("sets/set-1-printings.ron").exists(), "printings file written");
    let manifest = std::fs::read_to_string(dir.path().join("sets/set-1.ron")).expect("read");
    assert!(manifest.contains("schema_version: 2,"), "{manifest}");
}

#[test]
fn migrate_refuses_a_manifest_version_line_it_cannot_rewrite() {
    // main.rs:654 — a manifest the `schema_version: 1,` replacement misses
    // fails the equality gate before anything is written.
    let dir = TempDir::new("migrate-refused");
    std::fs::write(dir.path().join("fmt-sample.ron"), v1_card()).expect("write v1 card");
    std::fs::create_dir_all(dir.path().join("sets")).expect("create sets dir");
    std::fs::write(dir.path().join("sets/set-1.ron"), V1_MANIFEST_COMPACT).expect("write manifest");
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["migrate", "--cards", cards]);
    assert_exit(&run, 2);
    assert!(
        run.stderr.contains("the manifest version line is not `schema_version: 1,`"),
        "{}",
        run.stderr
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("fmt-sample.ron")).expect("read"),
        v1_card(),
        "a refused migration writes no card file"
    );
    assert!(
        !dir.path().join("sets/set-1-printings.ron").exists(),
        "a refused migration writes no printings file"
    );
}

// ---------------------------------------------------------------------------
// import-set against the pinned research snapshot
// ---------------------------------------------------------------------------

#[test]
fn import_set_dry_run_reports_the_pinned_snapshot_and_writes_nothing() {
    let dir = TempDir::new("import-dry-run");
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["import-set", "--set", "1", "--cards", cards]);
    assert_exit(&run, 0);
    assert!(run.stdout.contains("hashes verified"), "{}", run.stdout);
    assert!(run.stdout.contains("new definitions: 204 (0 committed)"), "{}", run.stdout);
    assert!(run.stdout.contains("new printings: 216 (0 committed)"), "{}", run.stdout);
    assert!(run.stdout.contains("new matrix entries: 204"), "{}", run.stdout);
    assert!(run.stdout.contains("drift findings: 0"), "{}", run.stdout);
    assert!(run.stdout.contains("missing abilities: 0"), "{}", run.stdout);
    assert!(run.stdout.contains("unknown abilities: 0"), "{}", run.stdout);
    assert!(
        run.stdout.contains("dry run: no files written (pass --write to apply)"),
        "{}",
        run.stdout
    );
    assert!(
        std::fs::read_dir(dir.path()).expect("read temp dir").next().is_none(),
        "a dry run creates nothing"
    );
}

#[test]
fn import_set_write_creates_the_catalog_in_a_temp_dir() {
    // import_set.rs:1021 — a Shift-only keyword produces no behavior
    // family, so the entry is Unclassified rather than Vanilla.
    let dir = TempDir::new("import-write");
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["import-set", "--set", "1", "--cards", cards, "--write"]);
    assert_exit(&run, 0);
    assert!(run.stdout.contains("new definitions: 204 (0 committed)"), "{}", run.stdout);
    assert!(run.stdout.contains("new printings: 216 (0 committed)"), "{}", run.stdout);
    assert!(
        run.stdout.contains(
            "applied: wrote 204 card files, added 216 printings entries, added 204 matrix entries"
        ),
        "{}",
        run.stdout
    );
    assert!(dir.path().join("aladdin-heroic-outlaw.ron").exists(), "card files created");
    assert!(dir.path().join("sets/set-1-printings.ron").exists(), "printings file created");
    let matrix =
        std::fs::read_to_string(dir.path().join("sets/set-1-coverage.ron")).expect("matrix");
    assert!(matrix.contains("id: \"aladdin-heroic-outlaw\""), "{matrix}");
    assert!(matrix.contains("Unclassified"), "Shift-only cards are Unclassified: {matrix}");
}

#[test]
fn import_set_write_recreates_a_deleted_coverage_matrix() {
    // import_set.rs:305 — a committed catalog without a matrix file takes
    // the matrix-is-absent branch even with zero new entries.
    let dir = TempDir::new("import-matrix-rewrite");
    let cards = dir.path().to_str().expect("temp path");
    let matrix = dir.path().join("sets/set-1-coverage.ron");

    let first = run(&["import-set", "--set", "1", "--cards", cards, "--write"]);
    assert_exit(&first, 0);
    assert!(matrix.exists(), "the first write creates the matrix");
    std::fs::remove_file(&matrix).expect("remove matrix");

    let second = run(&["import-set", "--set", "1", "--cards", cards, "--write"]);
    assert_exit(&second, 0);
    assert!(second.stdout.contains("new definitions: 0 (204 committed)"), "{}", second.stdout);
    assert!(second.stdout.contains("new matrix entries: 0"), "{}", second.stdout);
    assert!(
        second.stdout.contains(
            "applied: wrote 0 card files, added 0 printings entries, added 0 matrix entries"
        ),
        "{}",
        second.stdout
    );
    let recreated = std::fs::read_to_string(&matrix).expect("matrix recreated");
    assert!(
        recreated.contains("written by `lorcana-cli import-set`"),
        "the fresh matrix carries the generated header: {recreated}"
    );
}

#[test]
fn import_set_reports_statistic_drift_without_modifying_the_file() {
    let (dir, card) = temp_with_committed_card("import-stat-drift");
    let mut file = loader::load_card_file(&card).expect("card loads");
    file.definition.cost += 1;
    let authored = to_canonical_ron(&file).expect("renders");
    std::fs::write(&card, &authored).expect("write edited card");
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["import-set", "--set", "1", "--cards", cards]);
    assert_exit(&run, 0);
    assert!(run.stdout.contains("new definitions: 203 (1 committed)"), "{}", run.stdout);
    assert!(run.stdout.contains("drift findings: 1"), "{}", run.stdout);
    assert!(
        run.stdout.contains("~ mickey-mouse-wayward-sorcerer: cost (snapshot 4, committed 5)"),
        "{}",
        run.stdout
    );
    assert_eq!(
        std::fs::read_to_string(&card).expect("read"),
        authored,
        "drift is reported, never applied"
    );
}

#[test]
fn import_set_check_fails_naming_two_missing_abilities() {
    // import_set.rs:448 — two findings render the plural outcome line, and
    // check mode writes nothing.
    let (dir, card) = temp_with_committed_card("import-check-missing");
    let mut file = loader::load_card_file(&card).expect("card loads");
    file.definition.abilities.retain(|ability| {
        let name = ability.name();
        name != Some("ANIMATE BROOM") && name != Some("CEASELESS WORKER")
    });
    std::fs::write(&card, to_canonical_ron(&file).expect("renders")).expect("write edited card");
    let cards = dir.path().to_str().expect("temp path");
    let before = directory_listing(dir.path());

    let run = run(&["import-set", "--set", "1", "--cards", cards, "--check"]);
    assert_exit(&run, 1);
    assert!(run.stdout.contains("check failed: 2 missing-ability findings"), "{}", run.stdout);
    assert!(run.stdout.contains("missing abilities: 2"), "{}", run.stdout);
    assert!(
        run.stdout.contains("! mickey-mouse-wayward-sorcerer: ANIMATE BROOM"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("! mickey-mouse-wayward-sorcerer: CEASELESS WORKER"),
        "{}",
        run.stdout
    );
    assert_eq!(directory_listing(dir.path()), before, "--check writes nothing");
}

#[test]
fn import_set_reports_printing_drift_for_rarity_language_and_absent_numbers() {
    // import_set.rs:960 (rarity and language drift) and :972 (a committed
    // printing the snapshot does not know).
    let (dir, _card) = temp_with_committed_card("import-printing-drift");
    std::fs::create_dir_all(dir.path().join("sets")).expect("create sets dir");
    std::fs::write(dir.path().join("sets/set-1-printings.ron"), MICKEY_DRIFT_PRINTINGS)
        .expect("write printings");
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["import-set", "--set", "1", "--cards", cards]);
    assert_exit(&run, 0);
    assert!(run.stdout.contains("drift findings: 3"), "{}", run.stdout);
    assert!(
        run.stdout
            .contains("~ mickey-mouse-wayward-sorcerer: printing (snapshot #051 SuperRare en, committed #051 Common en)"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout
            .contains("~ mickey-mouse-wayward-sorcerer: printing (snapshot #208 Enchanted en, committed #208 Enchanted fr)"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout
            .contains("~ mickey-mouse-wayward-sorcerer: printing (snapshot <absent>, committed #999 Legendary en)"),
        "{}",
        run.stdout
    );
}

#[test]
fn import_set_write_refuses_to_overwrite_an_existing_path() {
    // import_set.rs:1031 — any existing path at a destination file name
    // blocks the write, even one load_committed never saw as a card file.
    let dir = TempDir::new("import-overwrite-guard");
    std::fs::create_dir_all(dir.path().join("a-whole-new-world.ron")).expect("create blocker");
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["import-set", "--set", "1", "--cards", cards, "--write"]);
    assert_exit(&run, 2);
    assert!(run.stderr.contains("refusing to overwrite an existing card file"), "{}", run.stderr);
    assert!(
        dir.path().join("a-whole-new-world.ron").is_dir(),
        "the existing path was not replaced"
    );
}

// ---------------------------------------------------------------------------
// draft: suggestion output
// ---------------------------------------------------------------------------

#[test]
fn draft_suggests_clauses_for_crafted_placeholders() {
    // draft.rs:159 (sign with no digits) and :168 (an unbraced stat word)
    // fall through to "no suggestion"; the matching wordings render typed
    // clauses.
    let dir = TempDir::new("draft-crafted");
    write_draft_corpus(dir.path());
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["draft", "draft-sample-hero", "--cards", cards]);
    assert_exit(&run, 0);
    assert!(run.stdout.contains("draft-sample-hero"), "{}", run.stdout);
    // The encoded static produces no block; only the six placeholders do.
    assert!(!run.stdout.contains("ENCODED GRANT"), "{}", run.stdout);
    assert_eq!(run.stdout.matches("printed text:").count(), 6, "{}", run.stdout);
    assert_eq!(
        run.stdout.matches("suggested clause (canonical RON):").count(),
        3,
        "{}",
        run.stdout
    );
    assert_eq!(
        run.stdout.matches("no suggestion: the printed text matches no draft pattern").count(),
        3,
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("ability GETS STRONGER (declared kind: Static)"), "{}", run.stdout);
    assert!(run.stdout.contains("characteristic: Strength"), "{}", run.stdout);
    assert!(run.stdout.contains("operation: Add"), "{}", run.stdout);
    assert!(run.stdout.contains("operation: Subtract"), "{}", run.stdout);
    assert!(run.stdout.contains("characteristic: Willpower"), "{}", run.stdout);
    assert!(run.stdout.contains("GrantKeyword"), "{}", run.stdout);
    assert!(run.stdout.contains("Ward"), "{}", run.stdout);
    assert!(run.stdout.contains("duration: ThisTurn"), "{}", run.stdout);
    assert!(run.stdout.contains("ability VAGUE BOOST"), "{}", run.stdout);
    assert!(run.stdout.contains("ability WORDY"), "{}", run.stdout);
    assert!(run.stdout.contains("ability BANISHER (declared kind: Triggered)"), "{}", run.stdout);
    assert!(
        run.stdout.contains("drafts are suggestions only; nothing is written under cards/"),
        "{}",
        run.stdout
    );
    assert!(dir.path().join("sets").exists(), "drafting writes nothing it did not read");
}

#[test]
fn draft_suggests_a_chosen_character_clause_for_an_action_effect() {
    let dir = TempDir::new("draft-action");
    write_draft_corpus(dir.path());
    let cards = dir.path().to_str().expect("temp path");

    let run = run(&["draft", "draft-sample-verse", "--cards", cards]);
    assert_exit(&run, 0);
    // The encoded effect produces no block; the placeholder does.
    assert_eq!(run.stdout.matches("action effect").count(), 1, "{}", run.stdout);
    assert!(
        run.stdout.contains("printed text: chosen character gets +1 {W} this turn"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("ApplyModifier("), "{}", run.stdout);
    // One-shot object effects target an inline selection, the committed
    // corpus's shape — no separate binding step.
    assert!(run.stdout.contains("target: Select(CardSelection("), "{}", run.stdout);
    assert!(run.stdout.contains("characteristic: Willpower"), "{}", run.stdout);
}

#[test]
fn draft_reports_no_suggestions_for_a_fully_encoded_card() {
    // draft.rs:76 — encoded effects are scanned and skipped; draft.rs:245 —
    // an empty suggestion list prints the no-placeholder line.
    let run = run(&["draft", "a-whole-new-world"]);
    assert_exit(&run, 0);
    assert!(
        run.stdout.contains("no unencoded placeholders or action effects on this card"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("drafts are suggestions only; nothing is written under cards/"),
        "{}",
        run.stdout
    );
}
