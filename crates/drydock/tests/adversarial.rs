//! Attempts to get an upgrade past Drydock without a full rehearsal. Each one must fail.
//!
//! Runs without a network, against the real Wasm of the fleet manager and the demo vault.
//! Needs the contract artifacts: run `scripts/build-contracts.sh` first.

use drydock::check::{self, CheckInput};
use drydock::fleet;
use drydock::rehearse::{Candidate, Severity};
use drydock::report::{approval_request, Report};
use drydock::scenarios::Scenarios;
use drydock::source::Fork;
use soroban_sdk::testutils::{Address as _, EnvTestConfig, Ledger, MockAuth, MockAuthInvoke};
use soroban_sdk::xdr::ScVal;
use soroban_sdk::{vec, Address, BytesN, Env, IntoVal, String as SString, Symbol, TryFromVal, Val};
use std::path::Path;
use std::rc::Rc;

/// The fleet manager's `Error` codes these tests expect.
const NO_APPROVAL: &str = "Error(Contract, #3)";
const FLEET_CHANGED: &str = "Error(Contract, #7)";
const CHECKER_IS_ADMIN: &str = "Error(Contract, #11)";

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

/// A manager whose tag "stable" runs v1, with vaults holding 100, 250 and 1,000. The env
/// stays open, so a test can go on to call the manager after a rehearsal.
struct Harness {
    env: Env,
    admin: Address,
    checker: Address,
    manager: Address,
    tag: SString,
    v1: BytesN<32>,
    v2: BytesN<32>,
    members: Vec<String>,
}

impl Harness {
    fn new() -> Self {
        let env = Env::new_with_config(EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        env.ledger()
            .with_mut(|l| l.min_persistent_entry_ttl = 518_400);
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let checker = Address::generate(&env);
        let manager = env.register(
            artifact("fleet-manager/fleet-manager.wasm").as_slice(),
            (admin.clone(), checker.clone()),
        );
        let upload = |path: &str| {
            env.deployer()
                .upload_contract_wasm(artifact(path).as_slice())
        };
        let v1 = upload("demo-vault/v1.wasm");
        let v2 = upload("demo-vault/v2-compatible.wasm");
        let tag = SString::from_str(&env, "stable");
        env.invoke_contract::<()>(
            &manager,
            &Symbol::new(&env, "create_tag"),
            vec![&env, tag.into_val(&env), v1.into_val(&env)],
        );
        let mut h = Harness {
            env,
            admin,
            checker,
            manager,
            tag,
            v1,
            v2,
            members: Vec::new(),
        };
        for balance in [100, 250, 1_000] {
            h.spawn(balance);
        }
        h
    }

    /// Add a vault holding `balance` to the fleet.
    fn spawn(&mut self, balance: i128) {
        let env = &self.env;
        env.mock_all_auths();
        let salt = BytesN::from_array(env, &[self.members.len() as u8 + 1; 32]);
        let args: soroban_sdk::Vec<Val> = vec![
            env,
            Address::generate(env).into_val(env),
            balance.into_val(env),
            100u32.into_val(env),
        ];
        let member: Address = env.invoke_contract(
            &self.manager,
            &Symbol::new(env, "spawn"),
            vec![
                env,
                self.tag.into_val(env),
                salt.into_val(env),
                args.into_val(env),
            ],
        );
        let member = strkey(env, &member);
        self.members.push(member);
    }

    /// Call the manager with the authorization of `signers` and nobody else.
    fn call(
        &self,
        signers: &[&Address],
        function: &str,
        args: soroban_sdk::Vec<Val>,
    ) -> Result<Val, String> {
        let invoke = MockAuthInvoke {
            contract: &self.manager,
            fn_name: function,
            args: args.clone(),
            sub_invokes: &[],
        };
        let auths: Vec<MockAuth> = signers
            .iter()
            .copied()
            .map(|address| MockAuth {
                address,
                invoke: &invoke,
            })
            .collect();
        self.env.mock_auths(&auths);
        match self.env.try_invoke_contract::<Val, soroban_sdk::Error>(
            &self.manager,
            &Symbol::new(&self.env, function),
            args,
        ) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(format!("{e:?}")),
            Err(Ok(e)) => Err(format!("{e:?}")),
            Err(Err(e)) => Err(format!("{e:?}")),
        }
    }

    fn set_checker(&self, signers: &[&Address], next: &Address) -> Result<Val, String> {
        let args = vec![&self.env, next.into_val(&self.env)];
        self.call(signers, "set_checker", args)
    }

    /// Sign the report in `json` as `checker`, with the arguments `drydock approve` sends.
    fn approve(&self, checker: &Address, json: &[u8]) -> Result<Val, String> {
        let a = approval_request(json).map_err(|e| format!("{e:#}"))?;
        assert_eq!(a.manager, strkey(&self.env, &self.manager));
        let hash = |hex_text: &str| -> Val {
            let mut bytes = [0u8; 32];
            hex::decode_to_slice(hex_text, &mut bytes).unwrap();
            BytesN::from_array(&self.env, &bytes).into_val(&self.env)
        };
        let args = vec![
            &self.env,
            SString::from_str(&self.env, &a.tag).into_val(&self.env),
            hash(&a.from),
            hash(&a.to),
            hash(&a.report),
            hash(&a.fleet),
            100u32.into_val(&self.env),
        ];
        self.call(&[checker], "approve", args)
    }

    fn upgrade_to_v2(&self) -> Result<Val, String> {
        let args = vec![
            &self.env,
            self.tag.into_val(&self.env),
            self.v2.into_val(&self.env),
        ];
        self.call(&[&self.admin], "upgrade", args)
    }

    /// The Wasm hash the tag points at.
    fn current(&self) -> BytesN<32> {
        self.env
            .invoke_contract::<Option<BytesN<32>>>(
                &self.manager,
                &Symbol::new(&self.env, "current"),
                vec![&self.env, self.tag.into_val(&self.env)],
            )
            .unwrap()
    }

    fn current_checker(&self) -> Address {
        self.env.invoke_contract(
            &self.manager,
            &Symbol::new(&self.env, "checker"),
            vec![&self.env],
        )
    }

    /// `drydock check` on the fleet as it is now.
    fn check(
        &self,
        candidate: &str,
        members: &[String],
        scenarios: &Scenarios,
        txs: &[String],
    ) -> anyhow::Result<Report> {
        let fork = Rc::new(Fork::lazy_from_snapshot(
            self.env.to_ledger_snapshot(),
            "local test".into(),
        ));
        check::run(
            &fork,
            &CheckInput {
                verify: false,
                manager: Some(&strkey(&self.env, &self.manager)),
                tag: Some("stable"),
                members,
                candidate: &Candidate::new(artifact(candidate)),
                scenarios,
                allow_change: &[],
                replay: 0,
                replay_window: 0,
                txs,
            },
            "local test".into(),
        )
    }
}

/// The demo's scenario file: every getter, `quote(100)`, `withdraw(50)` and `withdraw(100)`.
fn demo_calls() -> Scenarios {
    toml::from_str(include_str!("../../../examples/demo-vault.toml")).unwrap()
}

/// Only `withdraw(amount)`, no getters.
fn only_withdraw(amount: i128) -> Scenarios {
    toml::from_str(&format!(
        r#"
        include_getters = false
        [[call]]
        fn = "withdraw"
        args = [{{ i128 = "{amount}" }}]
        "#
    ))
    .unwrap()
}

/// No calls at all, as for a contract without zero-argument functions and no scenario file.
fn no_calls() -> Scenarios {
    toml::from_str("include_getters = false").unwrap()
}

fn verdicts(r: &Report) -> Vec<Severity> {
    r.members.iter().map(|m| m.verdict).collect()
}

/// `run`'s error, without needing `Report: PartialEq`.
fn refusal(r: anyhow::Result<Report>) -> String {
    match r {
        Ok(r) => panic!("expected no verdict, got {:?}", r.verdict),
        Err(e) => format!("{e:#}"),
    }
}

// The gate still opens for an honest report. Without this, a manager that refuses
// everything would pass every test below.

#[test]
fn a_full_rehearsal_can_be_approved_and_published() {
    let h = Harness::new();
    let r = h
        .check("demo-vault/v2-compatible.wasm", &[], &demo_calls(), &[])
        .unwrap();
    assert_eq!(r.verdict, Severity::Info);
    assert_eq!(r.fleet.on_manager_list, Some(3));
    h.approve(&h.checker, &r.to_json()).unwrap();
    h.upgrade_to_v2().unwrap();
    assert_eq!(h.current(), h.v2);
}

// 1. The admin alone cannot open the gate.

#[test]
fn the_admin_alone_cannot_replace_the_checker_and_upgrade() {
    let h = Harness::new();
    let r = h
        .check("demo-vault/v2-compatible.wasm", &[], &demo_calls(), &[])
        .unwrap();
    // A second key the admin controls, which is a different address from the admin.
    let sock_puppet = Address::generate(&h.env);

    assert!(h.set_checker(&[&h.admin], &sock_puppet).is_err());
    assert_eq!(h.current_checker(), h.checker);
    // Neither the admin's own key nor the other one can approve.
    assert!(h.approve(&h.admin, &r.to_json()).is_err());
    assert!(h.approve(&sock_puppet, &r.to_json()).is_err());

    let err = h.upgrade_to_v2().unwrap_err();
    assert!(err.contains(NO_APPROVAL), "{err}");
    assert_eq!(h.current(), h.v1);
}

#[test]
fn the_checker_is_replaced_only_when_both_keys_sign() {
    let h = Harness::new();
    let next = Address::generate(&h.env);
    assert!(h.set_checker(&[], &next).is_err());
    assert!(h.set_checker(&[&h.checker], &next).is_err());
    h.set_checker(&[&h.admin, &h.checker], &next).unwrap();
    assert_eq!(h.current_checker(), next);
}

#[test]
fn one_key_cannot_hold_both_roles_even_if_both_sign() {
    let h = Harness::new();
    let err = h
        .set_checker(&[&h.admin, &h.checker], &h.admin)
        .unwrap_err();
    assert!(err.contains(CHECKER_IS_ADMIN), "{err}");
    assert_eq!(h.current_checker(), h.checker);
}

// 2. A report on part of the fleet cannot be approved.

#[test]
fn naming_one_member_does_not_hide_the_others() {
    let h = Harness::new();
    // The vault holding 100 passes this candidate; the one holding 1,000 does not.
    let small = [h.members[0].clone()];
    let r = h
        .check(
            "demo-vault/v2-fee-regression.wasm",
            &small,
            &demo_calls(),
            &[],
        )
        .unwrap();
    let rehearsed: Vec<String> = r.members.iter().map(|m| m.address.clone()).collect();
    assert_eq!(rehearsed, h.members);
    assert_eq!(
        verdicts(&r),
        [Severity::Info, Severity::Info, Severity::Block]
    );
    assert_eq!(r.verdict, Severity::Block);
    let err = h.approve(&h.checker, &r.to_json()).unwrap_err();
    assert!(err.contains("blocks this upgrade"), "{err}");
}

#[test]
fn a_contract_off_the_list_is_added_after_it_and_left_out_of_the_fleet_hash() {
    let h = Harness::new();
    h.env.mock_all_auths();
    let outsider = h.env.register(
        artifact("demo-vault/v1.wasm").as_slice(),
        (Address::generate(&h.env), 500i128, 100u32),
    );
    let outsider = strkey(&h.env, &outsider);
    let r = h
        .check(
            "demo-vault/v2-compatible.wasm",
            &[outsider.clone()],
            &demo_calls(),
            &[],
        )
        .unwrap();
    assert_eq!(r.members.len(), 4);
    assert_eq!(r.members[3].address, outsider);
    let a = approval_request(&r.to_json()).unwrap();
    assert_eq!(a.members, 3);
    assert_eq!(a.fleet, hex::encode(fleet::list_hash(&h.members).unwrap()));
    h.approve(&h.checker, &r.to_json()).unwrap();
}

#[test]
fn a_report_edited_to_cover_fewer_members_is_refused_on_chain() {
    let h = Harness::new();
    let r = h
        .check("demo-vault/v2-compatible.wasm", &[], &demo_calls(), &[])
        .unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&r.to_json()).unwrap();
    json["members"].as_array_mut().unwrap().truncate(1);

    // Dropping the results alone: the CLI notices the count.
    let edited = serde_json::to_vec(&json).unwrap();
    let err = h.approve(&h.checker, &edited).unwrap_err();
    assert!(err.contains("1 of the 3 members"), "{err}");

    // Changing the count too: the hash no longer matches the manager's list.
    json["fleet"]["on_manager_list"] = 1.into();
    let edited = serde_json::to_vec(&json).unwrap();
    let err = h.approve(&h.checker, &edited).unwrap_err();
    assert!(err.contains(FLEET_CHANGED), "{err}");

    assert!(h.upgrade_to_v2().unwrap_err().contains(NO_APPROVAL));
}

#[test]
fn a_member_that_joins_before_the_approval_voids_the_report() {
    let mut h = Harness::new();
    let r = h
        .check("demo-vault/v2-compatible.wasm", &[], &demo_calls(), &[])
        .unwrap();
    h.spawn(5_000);
    let err = h.approve(&h.checker, &r.to_json()).unwrap_err();
    assert!(err.contains(FLEET_CHANGED), "{err}");
}

#[test]
fn a_report_without_the_managers_list_cannot_be_approved() {
    let h = Harness::new();
    let r = h
        .check("demo-vault/v2-compatible.wasm", &[], &demo_calls(), &[])
        .unwrap();
    // What drydock 0.2.0 wrote: a tag, and no word on whether the list was covered.
    let mut json: serde_json::Value = serde_json::from_slice(&r.to_json()).unwrap();
    json["fleet"]
        .as_object_mut()
        .unwrap()
        .remove("on_manager_list");
    let err = approval_request(&serde_json::to_vec(&json).unwrap()).unwrap_err();
    assert!(format!("{err:#}").contains("member list"), "{err:#}");
}

#[test]
fn the_cli_and_the_manager_hash_a_member_list_the_same_way() {
    let h = Harness::new();
    let on_chain: BytesN<32> = h.env.invoke_contract(
        &h.manager,
        &Symbol::new(&h.env, "fleet_hash"),
        vec![&h.env, h.tag.into_val(&h.env)],
    );
    assert_eq!(on_chain.to_array(), fleet::list_hash(&h.members).unwrap());
}

// 3. A rehearsal that compared nothing gives no verdict.

#[test]
fn zero_calls_are_not_a_pass() {
    let h = Harness::new();
    // This candidate breaks every vault, and nothing here would notice.
    let err = refusal(h.check("demo-vault/v2-key-rename.wasm", &[], &no_calls(), &[]));
    assert!(err.contains("nothing was compared"), "{err}");
}

#[test]
fn calls_that_fail_today_are_not_a_pass() {
    let h = Harness::new();
    // More than any vault holds: both versions refuse it in the same way.
    let err = refusal(h.check(
        "demo-vault/v2-fee-regression.wasm",
        &[],
        &only_withdraw(1_000_000),
        &[],
    ));
    assert!(err.contains("nothing was compared"), "{err}");
}

#[test]
fn a_member_nothing_was_compared_on_is_a_warning() {
    let h = Harness::new();
    // Only the vault holding 1,000 can pay out 500.
    let r = h
        .check(
            "demo-vault/v2-compatible.wasm",
            &[],
            &only_withdraw(500),
            &[],
        )
        .unwrap();
    assert_eq!(
        verdicts(&r),
        [Severity::Warn, Severity::Warn, Severity::Info]
    );
    assert_eq!(r.verdict, Severity::Warn);
    for m in &r.members[..2] {
        assert!(m
            .findings
            .iter()
            .any(|f| f.what.contains("nothing was compared on this member")));
    }
}

#[test]
fn a_transaction_that_was_not_found_is_a_warning_and_no_evidence() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/soroswap-traffic.fork.json");
    let pair = "CATUJXDUO7SSSTAKSUV5YU6RSTB4B5AVIHQDV26QTCXOB46T6SLMWNMY".to_string();
    let mut hash = [0u8; 32];
    hex::decode_to_slice(
        "18051456816b66f12e773a56f77c5794fac1b1fb7ab6e22d4fad5a412770f73e",
        &mut hash,
    )
    .unwrap();
    let run = |scenarios: &Scenarios| {
        let fork = Rc::new(Fork::offline(&path).unwrap());
        let candidate = Candidate::new(check::code_of(&fork, hash).unwrap());
        check::run(
            &fork,
            &CheckInput {
                verify: false,
                manager: None,
                tag: None,
                members: &[pair.clone()],
                candidate: &candidate,
                scenarios,
                allow_change: &[],
                replay: 0,
                replay_window: 0,
                // Expired from RPC, mistyped or failed: the saved fork does not have it.
                txs: &["00".repeat(32)],
            },
            "fixture".into(),
        )
    };

    let r = run(&Scenarios::default()).unwrap();
    assert!(r.transactions.is_empty());
    assert_eq!(r.traffic.len(), 1, "{:#?}", r.traffic);
    assert!(r.traffic[0].what.contains("1 of 1 requested"));
    assert_eq!(r.verdict, Severity::Warn);

    let err = refusal(run(&no_calls()));
    assert!(err.contains("nothing was compared"), "{err}");
}

// 4. The same number in another type is a different value.

#[test]
fn an_i128_rewritten_as_a_u128_is_blocked() {
    let h = Harness::new();
    let r = h
        .check("adversarial/retype.wasm", &[], &demo_calls(), &[])
        .unwrap();
    assert_eq!(verdicts(&r), [Severity::Block; 3]);
    for m in &r.members {
        let f = m
            .findings
            .iter()
            .find(|f| f.what == "stored Persistent:[Position] differs")
            .unwrap_or_else(|| panic!("{:#?}", m.findings));
        // The report has to show the reader what differs, not the same text twice.
        assert!(f.before.contains("(i128)"), "{}", f.before);
        assert!(f.after.contains("(u128)"), "{}", f.after);
    }
    // The numbers and the results are the same: only the stored type gives it away.
    for c in r.members.iter().flat_map(|m| &m.calls) {
        assert_eq!(c.current.outcome, c.candidate.outcome, "{}", c.call);
        assert_eq!(c.current.writes, c.candidate.writes, "{}", c.call);
    }
}

// 5. Allowing a function's result to change does not allow what it stores to change.

#[test]
fn an_allowed_function_still_cannot_store_something_else() {
    let h = Harness::new();
    let allowed: Scenarios = toml::from_str(
        r#"
        allow_changed = ["withdraw"]
        include_getters = false
        [[call]]
        fn = "withdraw"
        args = [{ i128 = "50" }]
        "#,
    )
    .unwrap();
    let r = h
        .check("adversarial/retype.wasm", &[], &allowed, &[])
        .unwrap();
    assert_eq!(verdicts(&r), [Severity::Block; 3]);
}
