//! The parameterized family runner: instantiates every member bound in a
//! family manifest and executes each instance against the real engine
//! through the shared harness.
//!
//! Each member is its own executed scenario: the instance runs with that
//! member's encoding, its outcome is recorded separately, and a failing
//! member is named without masking its siblings. A member whose parameters
//! cannot be filled refuses at load (named); a member whose behavior
//! diverges fails its assertion (named); neither gains evidence.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "family failures stay loud by design")]

mod support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use lorcana_cards::scenario::scenario_test_name;
use lorcana_cards::scenario_family::{
    self, FamilyMember, ParamValue, ScenarioFamily, ScenarioTemplate, Slot, TemplateAct,
    TemplateExpect, TemplateSetup,
};
use lorcana_core::expression::values::EventKind;
use support::{apply_setup, check_expect, choice_script, run_act, BehaviorScenario};

/// One member instance's recorded outcome: either the parameter binding
/// could not fill the family's parameters (a load refusal) or the executed
/// instance's behavior diverged from the family shape. Both name the member
/// and the divergent fact.
#[derive(Clone, Debug, Eq, PartialEq)]
struct InstanceFailure {
    /// The family the member belongs to.
    family: String,
    /// The member card that failed.
    member: String,
    /// The named refusal or divergent fact.
    detail: String,
}

impl std::fmt::Display for InstanceFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "family {} member {}: {}", self.family, self.member, self.detail)
    }
}

thread_local! {
    /// The message of the panic captured for the instance run in flight.
    static CAPTURED_PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The capturing panic hook, installed once for the binary.
static PANIC_HOOK: OnceLock<()> = OnceLock::new();

/// Installs the panic-capture hook: it records the current thread's panic
/// message — through `payload_as_str`, the same channel the default hook
/// renders — before delegating to the previous hook, so a caught instance
/// failure keeps its readable message whatever shape the panic payload has.
#[expect(
    clippy::incompatible_msrv,
    reason = "test-only capture: payload_as_str is the only channel that \
              renders the structured assertion payload a caught instance \
              failure carries, and the MSRV promise covers the shipped \
              library, not this test binary"
)]
fn ensure_capture_hook() {
    PANIC_HOOK.get_or_init(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info: &std::panic::PanicHookInfo<'_>| {
            if let Some(message) = info.payload_as_str() {
                CAPTURED_PANIC.with(|slot| *slot.borrow_mut() = Some(message.to_owned()));
            }
            previous(info);
        }));
    });
}

/// Instantiates one member and executes the instance against the real turn
/// machine, returning the behavior event kinds the run recorded.
///
/// The instance runs under `catch_unwind` so one divergent member's
/// assertion failure is recorded by name without masking the family: the
/// caller collects every member's outcome and fails loudly with all of
/// them. Siblings are unaffected by one member's failure.
fn run_instance(
    family: &ScenarioFamily,
    member: &FamilyMember,
) -> Result<Vec<EventKind>, InstanceFailure> {
    let scenario = scenario_family::instantiate(family, member).map_err(|detail| {
        InstanceFailure { family: family.id.clone(), member: member.card.clone(), detail }
    })?;
    ensure_capture_hook();
    CAPTURED_PANIC.with(|slot| *slot.borrow_mut() = None);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut harness = BehaviorScenario::for_set(u16::from(family.set));
        for step in &scenario.setup {
            apply_setup(&mut harness, step);
        }
        let choices: Vec<_> = scenario.choices.iter().map(choice_script).collect();
        harness.script(choices);
        harness.begin_behavior();
        for act in &scenario.act {
            run_act(&mut harness, act);
        }
        for expect in &scenario.expect {
            check_expect(&harness, expect);
        }
        harness.behavior_events().iter().map(|event| event.kind).collect::<Vec<_>>()
    }));
    run.map_err(|_| InstanceFailure {
        family: family.id.clone(),
        member: member.card.clone(),
        detail: CAPTURED_PANIC
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| "the instance panicked without a readable message".to_owned()),
    })
}

/// Every committed family instance runs against the real engine with its
/// member's encoding and its assertions hold. Failures are collected per
/// member so one bad member cannot mask the family; any failure fails the
/// run, naming the member and the divergent fact.
#[test]
fn every_family_instance_holds() {
    let families =
        scenario_family::committed_families().expect("the committed family registry is clean");
    assert!(!families.is_empty(), "no scenario families found");
    let mut failures = Vec::new();
    for family in &families {
        for member in &family.members {
            if let Err(failure) = run_instance(family, member) {
                failures.push(failure);
            }
        }
    }
    assert!(
        failures.is_empty(),
        "family instance failures:\n{}",
        failures.iter().map(InstanceFailure::to_string).collect::<Vec<_>>().join("\n")
    );
}

/// Instantiation is deterministic: the same manifest fills the same
/// instances twice, and each instance's two runs arrange identical state,
/// produce identical behavior events, and assert identical outcomes per
/// member.
#[test]
fn family_instantiation_and_runs_are_deterministic() {
    let families =
        scenario_family::committed_families().expect("the committed family registry is clean");
    for family in &families {
        for member in &family.members {
            let first = scenario_family::instantiate(family, member).expect("instantiates");
            let second = scenario_family::instantiate(family, member).expect("instantiates");
            assert_eq!(first, second, "member {} instantiates identically", member.card);
            let first_run = run_instance(family, member).expect("first run holds");
            let second_run = run_instance(family, member).expect("second run holds");
            assert_eq!(
                first_run, second_run,
                "member {} produces identical events across runs",
                member.card
            );
        }
    }
}

/// Every member instance credits only its member: the evidence registry
/// keys the member's quoted definition ID, and cards used only in an
/// instance's setup earn no credit.
#[test]
fn family_instances_credit_only_their_member() {
    let bodies =
        scenario_family::family_test_bodies().expect("the committed family registry is clean");
    let families =
        scenario_family::committed_families().expect("the committed family registry is clean");
    for family in &families {
        for member in &family.members {
            let key = scenario_test_name(&member.card);
            let body = bodies.get(&key).unwrap_or_else(|| {
                panic!("member {} has no evidence body: {bodies:?}", member.card)
            });
            assert!(
                body.contains(&format!("\"{}\"", member.card)),
                "member {}'s body must quote its own id: {body}",
                member.card
            );
        }
    }
    // Setup-only cards in the committed family earn no credit.
    for setup_only in [
        "olympus-would-be-that-way",
        "simba-scrappy-cub",
        "kida-atlantean",
        "robin-hood-beloved-outlaw",
        "webby-vanderquack-enthusiastic-duck",
    ] {
        assert!(
            !bodies.contains_key(&scenario_test_name(setup_only)),
            "{setup_only} appears only in setup and must earn no credit"
        );
    }
}

/// A member whose behavior diverges fails its instance by name while its
/// siblings' results stand: the divergent member is named with the
/// divergent fact, and the correctly bound sibling instance passes.
#[test]
fn a_divergent_member_fails_along_naming_member_and_fact() {
    let family = lore_gate_family();
    let correct = &family.members[0];
    let divergent = &family.members[1];

    let sibling = run_instance(&family, correct);
    assert!(sibling.is_ok(), "the correctly bound sibling passes: {sibling:?}");

    let failure = run_instance(&family, divergent)
        .expect_err("the divergent member must fail its instance by name");
    assert_eq!(failure.member, divergent.card, "names the member");
    assert_eq!(failure.family, family.id, "names the family");
    assert!(
        failure.detail.contains("99"),
        "names the divergent fact (the expected lore): {}",
        failure.detail
    );
}

/// A member whose binding cannot fill the family's parameters refuses at
/// load: no instance runs for it, and the refusal names the member and the
/// unfillable parameter.
#[test]
fn an_unfillable_member_refuses_at_load_naming_member_and_parameter() {
    let mut family = lore_gate_family();
    family.members[0].params.remove("ability");
    let failure = run_instance(&family, &family.members[0])
        .expect_err("the unfillable member must refuse at load");
    assert_eq!(failure.member, "airfoil", "names the member");
    assert!(failure.detail.contains("ability"), "names the parameter: {}", failure.detail);
    assert!(failure.detail.contains("unfillable"), "{}", failure.detail);
}

/// A minimal count-gate-shaped family over airfoil for the failure tests:
/// the gate starts unmet (no plays this turn), so the activation must gain
/// no lore; the members differ only in their expected-lore binding.
fn lore_gate_family() -> ScenarioFamily {
    let member = |card: &str, expected_lore: i32| FamilyMember {
        card: card.to_owned(),
        params: BTreeMap::from([
            ("ability".to_owned(), ParamValue::Ability("i_got_to_be_going".to_owned())),
            ("expected_lore".to_owned(), ParamValue::Amount(expected_lore)),
        ]),
    };
    ScenarioFamily {
        id: "test_lore_gate".to_owned(),
        set: 3,
        template: ScenarioTemplate {
            card: Slot::CardUnderTest,
            setup: vec![TemplateSetup::InPlay {
                label: "item".to_owned(),
                player: 1,
                card: Slot::CardUnderTest,
            }],
            choices: vec![],
            act: vec![TemplateAct::Activate {
                label: "item".to_owned(),
                ability: Slot::Ability("ability".to_owned()),
            }],
            expect: vec![TemplateExpect::Lore {
                player: 1,
                amount: Slot::Amount("expected_lore".to_owned()),
            }],
        },
        members: vec![member("airfoil", 0), member("airfoil", 99)],
    }
}
