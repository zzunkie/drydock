//! End to end, without a network: deploy the demo fleet in a local env, snapshot it,
//! and rehearse every demo-vault candidate against that state.
//!
//! Needs the contract artifacts: run `scripts/build-contracts.sh` first.

use drydock::check::{self, CheckInput};
use drydock::rehearse::{Candidate, Severity};
use drydock::report::Report;
use drydock::scenarios::Scenarios;
use drydock::source::Fork;
use soroban_sdk::testutils::{Address as _, EnvTestConfig};
use soroban_sdk::xdr::ScVal;
use soroban_sdk::{vec, Address, BytesN, Env, IntoVal, String as SString, Symbol, TryFromVal, Val};
use std::rc::Rc;

fn artifact(path: &str) -> Vec<u8> {
    let full = format!("{}/../../artifacts/{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&full)
        .unwrap_or_else(|_| panic!("missing {full}: run scripts/build-contracts.sh first"))
}

fn strkey(env: &Env, a: &Address) -> String {
    match ScVal::try_from_val(env, &a.to_val()).unwrap() {
        ScVal::Address(sc) => sc.to_string(),
        _ => unreachable!(),
    }
}

struct DemoFleet {
    fork: Rc<Fork>,
    manager: String,
    members: Vec<String>,
}

/// Three vaults holding 100, 250 and 1,000 that follow the tag "stable" on v1.
fn demo_fleet() -> DemoFleet {
    let env = Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let checker = Address::generate(&env);
    let owner = Address::generate(&env);
    let manager = env.register(
        artifact("fleet-manager/fleet-manager.wasm").as_slice(),
        (admin, checker),
    );
    let v1 = env
        .deployer()
        .upload_contract_wasm(artifact("demo-vault/v1.wasm").as_slice());
    let tag = SString::from_str(&env, "stable");
    env.invoke_contract::<()>(
        &manager,
        &Symbol::new(&env, "create_tag"),
        vec![&env, tag.into_val(&env), v1.into_val(&env)],
    );
    let mut members = Vec::new();
    for (i, balance) in [100i128, 250, 1_000].into_iter().enumerate() {
        let salt = BytesN::from_array(&env, &[i as u8 + 1; 32]);
        let args: soroban_sdk::Vec<Val> = vec![
            &env,
            owner.into_val(&env),
            balance.into_val(&env),
            100u32.into_val(&env),
        ];
        let member: Address = env.invoke_contract(
            &manager,
            &Symbol::new(&env, "spawn"),
            vec![
                &env,
                tag.into_val(&env),
                salt.into_val(&env),
                args.into_val(&env),
            ],
        );
        members.push(strkey(&env, &member));
    }
    DemoFleet {
        // Lazy, like a live RPC fork: entries arrive the first time the host asks for them.
        fork: Rc::new(Fork::lazy_from_snapshot(
            env.to_ledger_snapshot(),
            "local test".into(),
        )),
        manager: strkey(&env, &manager),
        members,
    }
}

fn scenarios() -> Scenarios {
    toml::from_str(
        r#"
        allow_changed = ["version"]
        [[call]]
        fn = "quote"
        args = [{ i128 = "100" }]
        [[call]]
        fn = "withdraw"
        args = [{ i128 = "50" }]
        [[call]]
        fn = "withdraw"
        args = [{ i128 = "100" }]
        "#,
    )
    .unwrap()
}

fn rehearse(candidate: &str) -> (DemoFleet, Report) {
    let fleet = demo_fleet();
    let candidate = Candidate::new(artifact(&format!("demo-vault/{candidate}.wasm")));
    let report = check::run(
        &fleet.fork,
        &CheckInput {
            manager: Some(&fleet.manager),
            tag: Some("stable"),
            members: &[],
            candidate: &candidate,
            scenarios: &scenarios(),
            allow_change: &[],
        },
        "local test".into(),
    )
    .unwrap();
    (fleet, report)
}

fn verdicts(r: &Report) -> Vec<Severity> {
    r.members.iter().map(|m| m.verdict).collect()
}

fn has(r: &Report, member: usize, what: &str) -> bool {
    r.members[member]
        .findings
        .iter()
        .any(|f| f.what.contains(what))
}

#[test]
fn members_come_from_the_manager_and_specs_match() {
    let (fleet, r) = rehearse("v2-compatible");
    let listed: Vec<_> = r.fleet.members.iter().map(|m| m.address.clone()).collect();
    assert_eq!(listed, fleet.members);
    assert!(
        r.spec_identical,
        "the demo candidates never change the public interface"
    );
    assert!(r.interface.is_empty());
}

#[test]
fn compatible_refactor_passes() {
    let (_, r) = rehearse("v2-compatible");
    assert_eq!(verdicts(&r), [Severity::Info; 3]);
    assert_eq!(r.verdict, Severity::Info);
}

#[test]
fn reordering_enum_variants_passes() {
    // contracttype enums are stored by variant name, so order does not matter.
    let (_, r) = rehearse("v2-enum-reorder");
    assert_eq!(r.verdict, Severity::Info);
}

#[test]
fn renamed_storage_key_blocks_every_member() {
    let (_, r) = rehearse("v2-key-rename");
    assert_eq!(verdicts(&r), [Severity::Block; 3]);
    assert!((0..3).all(|i| has(&r, i, "call fails on the candidate")));
}

#[test]
fn new_required_field_blocks_every_member() {
    let (_, r) = rehearse("v2-required-field");
    assert_eq!(verdicts(&r), [Severity::Block; 3]);
    assert!((0..3).all(|i| has(&r, i, "call fails on the candidate")));
}

#[test]
fn fee_regression_blocks_only_the_large_vault() {
    let (_, r) = rehearse("v2-fee-regression");
    assert_eq!(
        verdicts(&r),
        [Severity::Info, Severity::Info, Severity::Block]
    );
    assert!(has(&r, 2, "result changed"));
    assert!(has(&r, 2, "stored Persistent:[Position] differs"));
}

#[test]
fn dropped_owner_check_blocks_every_member() {
    let (_, r) = rehearse("v2-auth-regression");
    assert_eq!(verdicts(&r), [Severity::Block; 3]);
    assert!((0..3).all(|i| has(&r, i, "authorization no longer required")));
    // withdraw(100) still asks for the owner; only the small withdrawal lost the check.
    let blocking: Vec<_> = r.members[0]
        .findings
        .iter()
        .filter(|f| f.severity != Severity::Info)
        .collect();
    assert!(
        blocking.iter().all(|f| f.call == "withdraw(50)"),
        "{blocking:#?}"
    );
}

#[test]
fn same_state_and_candidate_give_the_same_report_hash() {
    let (_, a) = rehearse("v2-fee-regression");
    let (_, b) = rehearse("v2-fee-regression");
    assert_eq!(a.hash(), b.hash());
    let (_, c) = rehearse("v2-compatible");
    assert_ne!(a.hash(), c.hash());
}
