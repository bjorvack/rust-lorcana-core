//! Generic coverage-matrix diagnostics: exact membership, resolvable
//! evidence references, and declared-vs-observed status for every
//! configured set, plus the completed-set regression gate.
//!
//! The card-catalog spec scenarios are proven with synthetic inputs and
//! synthetic evidence (no real card status involved); the real Sets 1–4
//! report is asserted and printed for review. Run standalone with
//! `cargo test -p lorcana-cards --test coverage_matrix_diagnostics -- \
//!  --nocapture`.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lorcana_cards::coverage::devtool::{
    self, CompletionViolation, MatrixDiagnostic, SetInputs, SetMatrixReport,
};
use lorcana_cards::coverage::{CoverageEntry, Family, Status};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};

/// A synthetic coverage entry over one card with Vanilla family.
fn entry(id: &str, status: Status, tests: &[&str]) -> CoverageEntry {
    CoverageEntry {
        id: id.to_owned(),
        family: vec![Family::Vanilla],
        status,
        reference: "TFC 001".to_owned(),
        interpretation: None,
        tests: tests.iter().map(|test| (*test).to_owned()).collect(),
    }
}

/// One synthetic evidence source: a module whose `exercises_sample`
/// function body is `body`.
fn sources_with(body: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("synthetic_behavior".to_owned(), body.to_owned())])
}

fn no_evidence() -> BTreeMap<String, String> {
    BTreeMap::new()
}

// ---------------------------------------------------------------------------
// Spec scenarios: Matrix membership diverges / Every configured set is checked
// ---------------------------------------------------------------------------

#[test]
fn membership_divergence_names_the_set_and_definition() {
    let inputs = SetInputs {
        set: 7,
        printed: BTreeSet::from(["printed-a".to_owned(), "printed-b".to_owned()]),
        entries: vec![
            entry("printed-a", Status::Encoded, &[]),
            // Same ID twice: a duplicate entry.
            entry("printed-a", Status::Encoded, &[]),
            // Named but not printed in this set: a stale entry.
            entry("ghost-card", Status::Encoded, &[]),
        ],
        unencoded: BTreeSet::new(),
    };
    let report = devtool::evaluate(&inputs, &no_evidence());
    assert!(
        report.diagnostics.contains(&MatrixDiagnostic::MissingEntry {
            set: 7,
            definition_id: "printed-b".to_owned(),
        }),
        "{:?}",
        report.diagnostics
    );
    assert!(
        report.diagnostics.contains(&MatrixDiagnostic::StaleEntry {
            set: 7,
            definition_id: "ghost-card".to_owned(),
        }),
        "{:?}",
        report.diagnostics
    );
    assert!(
        report.diagnostics.contains(&MatrixDiagnostic::DuplicateEntry {
            set: 7,
            definition_id: "printed-a".to_owned(),
        }),
        "{:?}",
        report.diagnostics
    );
}

#[test]
fn every_configured_set_is_checked_not_only_the_completed_one() {
    // A completed set (1) and an in-progress set (3) each diverge; both
    // diagnostics surface, neither suppressed by completion state.
    for (set, card) in [(1u16, "set-one-divergence"), (3, "set-three-divergence")] {
        let inputs = SetInputs {
            set,
            printed: BTreeSet::from([card.to_owned()]),
            entries: Vec::new(),
            unencoded: BTreeSet::new(),
        };
        let report = devtool::evaluate(&inputs, &no_evidence());
        assert_eq!(
            report.diagnostics,
            vec![MatrixDiagnostic::MissingEntry { set, definition_id: card.to_owned() }],
            "set {set} must be checked"
        );
    }
}

// ---------------------------------------------------------------------------
// Spec scenarios: Evidence reference is dangling / Evidence source is renamed
// ---------------------------------------------------------------------------

#[test]
fn a_dangling_evidence_reference_fails_with_the_card_and_reference() {
    let inputs = SetInputs {
        set: 1,
        printed: BTreeSet::from(["sample-card".to_owned()]),
        entries: vec![entry(
            "sample-card",
            Status::Verified,
            &["synthetic_behavior::no_such_test"],
        )],
        unencoded: BTreeSet::new(),
    };
    let evidence = devtool::evidence_from_sources(&sources_with(
        "fn other_test() {\n    play(\"sample-card\");\n}",
    ));
    let report = devtool::evaluate(&inputs, &evidence);
    // The missing body is reported by name and, because the missing test
    // cannot exercise the card, the status regresses too.
    assert_eq!(
        report.diagnostics,
        vec![
            MatrixDiagnostic::DanglingEvidence {
                set: 1,
                definition_id: "sample-card".to_owned(),
                reference: "synthetic_behavior::no_such_test".to_owned(),
            },
            MatrixDiagnostic::StatusMismatch {
                set: 1,
                definition_id: "sample-card".to_owned(),
                declared: Status::Verified,
                observed: Status::Encoded,
            },
        ]
    );
}

#[test]
fn a_renamed_evidence_source_leaves_a_stale_reference_not_verified_by_inertia() {
    // The matrix still cites the pre-rename module; the same function body
    // now lives under the new module, so the old reference dangles.
    let inputs = SetInputs {
        set: 2,
        printed: BTreeSet::from(["sample-card".to_owned()]),
        entries: vec![entry("sample-card", Status::Verified, &["old_module::exercises_sample"])],
        unencoded: BTreeSet::new(),
    };
    let sources = BTreeMap::from([(
        "new_module".to_owned(),
        "fn exercises_sample() {\n    play(\"sample-card\");\n}".to_owned(),
    )]);
    let report = devtool::evaluate(&inputs, &devtool::evidence_from_sources(&sources));
    assert!(
        report.diagnostics.contains(&MatrixDiagnostic::DanglingEvidence {
            set: 2,
            definition_id: "sample-card".to_owned(),
            reference: "old_module::exercises_sample".to_owned(),
        }),
        "{:?}",
        report.diagnostics
    );
    assert!(
        report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            MatrixDiagnostic::StatusMismatch {
                declared: Status::Verified,
                observed: Status::Encoded,
                ..
            }
        )),
        "`Verified` must not survive a renamed source: {:?}",
        report.diagnostics
    );
}

// ---------------------------------------------------------------------------
// Spec scenarios: Placeholder contradicts Verified / Missing behavior evidence
// contradicts Verified / Evidence catches up to the matrix
// ---------------------------------------------------------------------------

#[test]
fn a_placeholder_contradicting_verified_derives_pending() {
    let inputs = SetInputs {
        set: 1,
        printed: BTreeSet::from(["placeholder-sample".to_owned()]),
        entries: vec![entry(
            "placeholder-sample",
            Status::Verified,
            &["synthetic_behavior::exercises_sample"],
        )],
        unencoded: BTreeSet::from(["placeholder-sample".to_owned()]),
    };
    let evidence = devtool::evidence_from_sources(&sources_with(
        "fn exercises_sample() {\n    play(\"placeholder-sample\");\n}",
    ));
    let report = devtool::evaluate(&inputs, &evidence);
    assert_eq!(
        report.diagnostics,
        vec![MatrixDiagnostic::StatusMismatch {
            set: 1,
            definition_id: "placeholder-sample".to_owned(),
            declared: Status::Verified,
            observed: Status::Pending,
        }]
    );
    assert_eq!(report.pending, vec!["placeholder-sample".to_owned()]);
}

#[test]
fn a_real_placeholder_contradicting_verified_derives_pending() {
    // Placeholder detection is real kind-semantics validation, not a flag.
    let card: lorcana_core::schema::CardFile = ron::from_str(
        "CardFile(schema_version:2,definition:CardDefinition(id:\"placeholder-sample\",name:CardName(name:\"Placeholder Sample\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Action(song:false),classifications:[],effects:[Unencoded(text:\"Draw a card.\")]))",
    )
    .expect("placeholder card parses");
    let files = vec![(PathBuf::from("cards/placeholder-sample.ron"), card)];
    let unencoded = devtool::unencoded_definitions(&files);
    assert_eq!(unencoded, BTreeSet::from(["placeholder-sample".to_owned()]));

    let inputs = SetInputs {
        set: 1,
        printed: BTreeSet::from(["placeholder-sample".to_owned()]),
        entries: vec![entry("placeholder-sample", Status::Verified, &[])],
        unencoded,
    };
    let report = devtool::evaluate(&inputs, &no_evidence());
    assert_eq!(
        report.diagnostics,
        vec![MatrixDiagnostic::StatusMismatch {
            set: 1,
            definition_id: "placeholder-sample".to_owned(),
            declared: Status::Verified,
            observed: Status::Pending,
        }]
    );
    assert_eq!(report.pending, vec!["placeholder-sample".to_owned()]);
}

#[test]
fn missing_behavior_evidence_contradicts_verified() {
    // The referenced test exists but never exercises the card in code.
    let inputs = SetInputs {
        set: 1,
        printed: BTreeSet::from(["sample-card".to_owned()]),
        entries: vec![entry(
            "sample-card",
            Status::Verified,
            &["synthetic_behavior::exercises_sample"],
        )],
        unencoded: BTreeSet::new(),
    };
    let evidence = devtool::evidence_from_sources(&sources_with(
        "fn exercises_sample() {\n    play(\"another-card\");\n}",
    ));
    let report = devtool::evaluate(&inputs, &evidence);
    assert_eq!(
        report.diagnostics,
        vec![MatrixDiagnostic::StatusMismatch {
            set: 1,
            definition_id: "sample-card".to_owned(),
            declared: Status::Verified,
            observed: Status::Encoded,
        }]
    );
    assert_eq!(report.encoded, vec!["sample-card".to_owned()]);
}

#[test]
fn evidence_catching_up_to_the_matrix_is_reported_for_reconciliation() {
    // The entry still declares Encoded although the referenced test already
    // exercises the fully encoded card.
    let inputs = SetInputs {
        set: 1,
        printed: BTreeSet::from(["sample-card".to_owned()]),
        entries: vec![entry(
            "sample-card",
            Status::Encoded,
            &["synthetic_behavior::exercises_sample"],
        )],
        unencoded: BTreeSet::new(),
    };
    let evidence = devtool::evidence_from_sources(&sources_with(
        "fn exercises_sample() {\n    play(\"sample-card\");\n}",
    ));
    let report = devtool::evaluate(&inputs, &evidence);
    assert_eq!(
        report.diagnostics,
        vec![MatrixDiagnostic::StatusMismatch {
            set: 1,
            definition_id: "sample-card".to_owned(),
            declared: Status::Encoded,
            observed: Status::Verified,
        }]
    );
    assert_eq!(report.verified, vec!["sample-card".to_owned()]);
}

// ---------------------------------------------------------------------------
// Spec scenario: Comment-only card mention
// ---------------------------------------------------------------------------

#[test]
fn a_comment_only_mention_is_not_evidence_but_a_code_mention_is() {
    let inputs = SetInputs {
        set: 1,
        printed: BTreeSet::from(["sample-card".to_owned()]),
        entries: vec![entry(
            "sample-card",
            Status::Verified,
            &["synthetic_behavior::exercises_sample"],
        )],
        unencoded: BTreeSet::new(),
    };

    // The quoted ID appears only in a comment: derived Encoded, not Verified.
    let comment_only = sources_with(
        "fn exercises_sample() {\n    // play(\"sample-card\") was considered here\n}",
    );
    let report = devtool::evaluate(&inputs, &devtool::evidence_from_sources(&comment_only));
    assert!(
        report.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            MatrixDiagnostic::StatusMismatch {
                declared: Status::Verified,
                observed: Status::Encoded,
                ..
            }
        )),
        "{:?}",
        report.diagnostics
    );
    assert_eq!(report.encoded, vec!["sample-card".to_owned()]);
    assert!(report.verified.is_empty(), "{:?}", report.verified);

    // The same ID in executable code — comment kept alongside — is evidence.
    let mixed = sources_with(
        "fn exercises_sample() {\n    // play(\"sample-card\") was considered here\n    \
         play(\"sample-card\");\n}",
    );
    let report = devtool::evaluate(&inputs, &devtool::evidence_from_sources(&mixed));
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    assert_eq!(report.verified, vec!["sample-card".to_owned()]);
}

// ---------------------------------------------------------------------------
// Completed-set regression gate
// ---------------------------------------------------------------------------

#[test]
fn a_completed_set_regression_fails_the_gate_naming_the_set_and_cards() {
    // A registered completed set (1) whose card regresses to Encoded under
    // fresh evidence: the gate names the set and the outstanding card.
    let inputs = SetInputs {
        set: 1,
        printed: BTreeSet::from(["regressed-card".to_owned()]),
        entries: vec![entry("regressed-card", Status::Verified, &[])],
        unencoded: BTreeSet::new(),
    };
    let report = devtool::evaluate(&inputs, &no_evidence());
    assert_eq!(
        devtool::completion_violations(std::slice::from_ref(&report)),
        vec![CompletionViolation {
            set: 1,
            pending: Vec::new(),
            encoded: vec!["regressed-card".to_owned()],
            diagnostics: vec![MatrixDiagnostic::StatusMismatch {
                set: 1,
                definition_id: "regressed-card".to_owned(),
                declared: Status::Verified,
                observed: Status::Encoded,
            }],
        }]
    );

    // The same set regressing to Pending (an Unencoded placeholder
    // appearing) is named just as loudly.
    let mut placeholdered = inputs.clone();
    placeholdered.unencoded = BTreeSet::from(["regressed-card".to_owned()]);
    let report = devtool::evaluate(&placeholdered, &no_evidence());
    assert_eq!(
        devtool::completion_violations(std::slice::from_ref(&report)),
        vec![CompletionViolation {
            set: 1,
            pending: vec!["regressed-card".to_owned()],
            encoded: Vec::new(),
            diagnostics: vec![MatrixDiagnostic::StatusMismatch {
                set: 1,
                definition_id: "regressed-card".to_owned(),
                declared: Status::Verified,
                observed: Status::Pending,
            }],
        }]
    );

    // The same regression under an in-progress set number is not a
    // completion violation.
    let mut in_progress = inputs;
    in_progress.set = 3;
    let report = devtool::evaluate(&in_progress, &no_evidence());
    let violations = devtool::completion_violations(std::slice::from_ref(&report));
    assert!(violations.is_empty(), "{violations:?}");
}

// ---------------------------------------------------------------------------
// Real catalog: every configured set, and the completed-set gate
// ---------------------------------------------------------------------------

/// The repository root: the crate's manifest sits two levels below it.
fn workspace_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").canonicalize().expect("workspace")
}

/// The full shared catalog: every card file, manifest, and printings file,
/// built leniently so in-progress placeholders load for classification.
fn load_full_catalog() -> (CardRegistry, BTreeSet<String>) {
    let cards_dir = workspace_dir().join("cards");
    let mut card_paths: Vec<PathBuf> = std::fs::read_dir(&cards_dir)
        .expect("cards dir")
        .collect::<Result<Vec<_>, _>>()
        .expect("card entries")
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    card_paths.sort();
    let files: Vec<(PathBuf, lorcana_core::schema::CardFile)> = card_paths
        .into_iter()
        .map(|path| {
            let file = loader::load_card_file(&path).expect("card file");
            (path, file)
        })
        .collect();

    let sets_dir = cards_dir.join("sets");
    let mut manifests = Vec::new();
    let mut printings_files = Vec::new();
    let mut set_paths: Vec<PathBuf> = std::fs::read_dir(&sets_dir)
        .expect("sets dir")
        .collect::<Result<Vec<_>, _>>()
        .expect("set entries")
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    set_paths.sort();
    for path in set_paths {
        let name = path.file_name().expect("file name").to_string_lossy().to_string();
        if name.starts_with("set-")
            && !name.ends_with("-printings.ron")
            && !name.ends_with("-coverage.ron")
            && !name.ends_with("-behavior.ron")
        {
            manifests.push((path.clone(), loader::load_set_manifest(&path).expect("manifest")));
        } else if name.ends_with("-printings.ron") {
            printings_files
                .push((path.clone(), loader::load_printings_file(&path).expect("printings")));
        }
    }

    let unencoded = devtool::unencoded_definitions(&files);
    let registry =
        CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Lenient)
            .expect("catalog loads");
    (registry, unencoded)
}

fn real_reports() -> (Vec<u16>, Vec<SetMatrixReport>) {
    let workspace = workspace_dir();
    let (registry, unencoded) = load_full_catalog();
    let configured = devtool::configured_sets(&workspace).expect("configured sets");
    let reports = devtool::evaluate_configured(&workspace, &registry, &unencoded).expect("reports");
    (configured, reports)
}

#[test]
fn sets_one_through_four_are_all_configured_and_reported() {
    let (configured, reports) = real_reports();
    for set in [1, 2, 3, 4] {
        assert!(configured.contains(&set), "set {set} must be configured by a manifest");
        assert!(
            reports.iter().any(|report| report.set == set),
            "set {set} must have a matrix report"
        );
    }
    assert_eq!(configured.len(), reports.len(), "no unreported configured sets");
}

#[test]
fn every_configured_matrix_reports_no_mismatch() {
    let (configured, reports) = real_reports();
    assert_eq!(configured.len(), reports.len());
    for report in &reports {
        println!(
            "set {}: {} diagnostics; {} pending, {} encoded, {} verified",
            report.set,
            report.diagnostics.len(),
            report.pending.len(),
            report.encoded.len(),
            report.verified.len(),
        );
        assert!(
            report.diagnostics.is_empty(),
            "set {} matrix mismatches: {:#?}",
            report.set,
            report.diagnostics
        );
    }
}

#[test]
fn registered_completed_sets_have_no_gate_violations() {
    let (_, reports) = real_reports();
    let violations = devtool::completion_violations(&reports);
    assert!(
        violations.is_empty(),
        "completed sets regressed: {:#?}",
        violations.iter().map(CompletionViolation::to_string).collect::<Vec<_>>()
    );
}

#[test]
fn in_progress_sets_stay_reportable_without_failing_the_completion_gate() {
    let (configured, reports) = real_reports();
    let violations = devtool::completion_violations(&reports);
    let mut reportable = false;
    for report in &reports {
        if devtool::completed_sets().contains(&report.set) {
            continue;
        }
        assert!(
            configured.contains(&report.set),
            "evaluated set {} must be configured",
            report.set
        );
        let has_gaps = !report.pending.is_empty() || !report.encoded.is_empty();
        println!(
            "set {} (in progress): {} pending, {} encoded — reported, not rejected",
            report.set,
            report.pending.len(),
            report.encoded.len(),
        );
        reportable = reportable || has_gaps;
        assert!(
            !violations.iter().any(|violation| violation.set == report.set),
            "an in-progress set must not fail the completion gate: {violation_set}",
            violation_set = report.set,
        );
    }
    assert!(reportable, "at least one in-progress set must still report real outstanding work");
}
