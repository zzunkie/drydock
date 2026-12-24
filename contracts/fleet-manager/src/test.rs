extern crate std;

use super::{Error, FleetManager, FleetManagerClient};
use soroban_sdk::{
    testutils::{Address as _, Ledger, MockAuth, MockAuthInvoke},
    vec, Address, BytesN, Env, IntoVal, String,
};

mod vault_v1 {
    soroban_sdk::contractimport!(file = "../../artifacts/demo-vault/v1.wasm");
}
mod vault_v2 {
    soroban_sdk::contractimport!(file = "../../artifacts/demo-vault/v2-compatible.wasm");
}

struct Fleet<'a> {
    env: Env,
    manager: FleetManagerClient<'a>,
    tag: String,
    v1: BytesN<32>,
    v2: BytesN<32>,
    members: std::vec::Vec<Address>,
}

fn salt(n: u8) -> BytesN<32> {
    let mut b = [0u8; 32];
    b[31] = n;
    BytesN::from_array(&Env::default(), &b)
}

fn fleet<'a>(size: u8) -> Fleet<'a> {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let checker = Address::generate(&env);
    let id = env.register(FleetManager, (&admin, &checker));
    let manager = FleetManagerClient::new(&env, &id);
    let v1 = env.deployer().upload_contract_wasm(vault_v1::WASM);
    let v2 = env.deployer().upload_contract_wasm(vault_v2::WASM);
    let tag = String::from_str(&env, "stable");
    manager.create_tag(&tag, &v1);
    let owner = Address::generate(&env);
    let mut members = std::vec::Vec::new();
    for i in 0..size {
        let s = BytesN::from_array(&env, &salt(i + 1).to_array());
        let args = vec![
            &env,
            owner.into_val(&env),
            (100i128 * (i as i128 + 1)).into_val(&env),
            100u32.into_val(&env),
        ];
        members.push(manager.spawn(&tag, &s, &args));
    }
    Fleet {
        env,
        manager,
        tag,
        v1,
        v2,
        members,
    }
}

fn versions(f: &Fleet) -> std::vec::Vec<u32> {
    f.members
        .iter()
        .map(|m| vault_v1::Client::new(&f.env, m).version())
        .collect()
}

/// Approve `from -> to` for the fleet as it is now.
fn approve(f: &Fleet, from: &BytesN<32>, to: &BytesN<32>, report: &BytesN<32>, valid_for: u32) {
    let fleet = f.manager.fleet_hash(&f.tag);
    f.manager
        .approve(&f.tag, from, to, report, &fleet, &valid_for);
}

/// Whether `set_checker(next)` goes through with the authorization of `signers` only.
fn set_checker_signed_by(f: &Fleet, signers: &[&Address], next: &Address) -> bool {
    let invoke = MockAuthInvoke {
        contract: &f.manager.address,
        fn_name: "set_checker",
        args: (next.clone(),).into_val(&f.env),
        sub_invokes: &[],
    };
    let auths: std::vec::Vec<MockAuth> = signers
        .iter()
        .copied()
        .map(|address| MockAuth {
            address,
            invoke: &invoke,
        })
        .collect();
    f.env.mock_auths(&auths);
    f.manager.try_set_checker(next).is_ok()
}

#[test]
fn spawned_members_follow_the_tag() {
    let f = fleet(3);
    assert_eq!(f.manager.members(&f.tag).len(), 3);
    assert_eq!(f.manager.current(&f.tag), Some(f.v1.clone()));
    assert_eq!(versions(&f), [1, 1, 1]);
    assert_eq!(vault_v1::Client::new(&f.env, &f.members[2]).balance(), 300);
}

#[test]
fn upgrade_without_approval_is_refused() {
    let f = fleet(2);
    let err = f.manager.try_upgrade(&f.tag, &f.v2).unwrap_err().unwrap();
    assert_eq!(err, Error::NoApproval.into());
    assert_eq!(versions(&f), [1, 1]);
}

#[test]
fn approved_upgrade_moves_every_member_in_one_call() {
    let f = fleet(3);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    approve(&f, &f.v1, &f.v2, &report, 100);
    f.manager.upgrade(&f.tag, &f.v2);
    assert_eq!(versions(&f), [2, 2, 2]);
    assert_eq!(f.manager.approval(&f.tag), None);
    let release = f.manager.release(&f.tag).unwrap();
    assert_eq!(
        (release.from, release.to, release.report),
        (f.v1.clone(), f.v2.clone(), report)
    );
    // State written under v1 is still readable under v2.
    assert_eq!(vault_v1::Client::new(&f.env, &f.members[1]).balance(), 200);
}

#[test]
fn approval_is_single_use() {
    let f = fleet(1);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    approve(&f, &f.v1, &f.v2, &report, 100);
    f.manager.upgrade(&f.tag, &f.v2);
    let err = f.manager.try_upgrade(&f.tag, &f.v2).unwrap_err().unwrap();
    assert_eq!(err, Error::NoApproval.into());
}

#[test]
fn approval_for_another_target_is_refused() {
    let f = fleet(1);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    let other = BytesN::from_array(&f.env, &[9u8; 32]);
    approve(&f, &f.v1, &other, &report, 100);
    let err = f.manager.try_upgrade(&f.tag, &f.v2).unwrap_err().unwrap();
    assert_eq!(err, Error::WrongTarget.into());
}

#[test]
fn approval_goes_stale_when_the_tag_moves_first() {
    let f = fleet(1);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    // Approval was made while the tag pointed somewhere else.
    approve(&f, &f.v2, &f.v1, &report, 100);
    let err = f.manager.try_upgrade(&f.tag, &f.v1).unwrap_err().unwrap();
    assert_eq!(err, Error::StaleApproval.into());
}

#[test]
fn approval_is_void_if_the_fleet_changes() {
    let f = fleet(2);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    approve(&f, &f.v1, &f.v2, &report, 100);
    // A member joins after the rehearsal: it was never checked.
    let owner = Address::generate(&f.env);
    let args = vec![
        &f.env,
        owner.into_val(&f.env),
        5_000i128.into_val(&f.env),
        100u32.into_val(&f.env),
    ];
    f.manager
        .spawn(&f.tag, &BytesN::from_array(&f.env, &[42u8; 32]), &args);
    let err = f.manager.try_upgrade(&f.tag, &f.v2).unwrap_err().unwrap();
    assert_eq!(err, Error::FleetChanged.into());
}

#[test]
fn approval_expires() {
    let f = fleet(1);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    approve(&f, &f.v1, &f.v2, &report, 10);
    f.env.ledger().with_mut(|l| l.sequence_number += 11);
    let err = f.manager.try_upgrade(&f.tag, &f.v2).unwrap_err().unwrap();
    assert_eq!(err, Error::ApprovalExpired.into());
}

#[test]
fn approval_needs_the_checker_and_upgrade_needs_the_admin() {
    let f = fleet(1);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    approve(&f, &f.v1, &f.v2, &report, 100);
    let auths = f.env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, f.manager.checker());
    f.manager.upgrade(&f.tag, &f.v2);
    let auths = f.env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, f.manager.admin());
}

#[test]
fn returning_to_earlier_code_needs_its_own_approval() {
    let f = fleet(2);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    approve(&f, &f.v1, &f.v2, &report, 100);
    f.manager.upgrade(&f.tag, &f.v2);
    let err = f.manager.try_upgrade(&f.tag, &f.v1).unwrap_err().unwrap();
    assert_eq!(err, Error::NoApproval.into());
    assert_eq!(versions(&f), [2, 2]);
    let back = BytesN::from_array(&f.env, &[8u8; 32]);
    approve(&f, &f.v2, &f.v1, &back, 100);
    f.manager.upgrade(&f.tag, &f.v1);
    assert_eq!(versions(&f), [1, 1]);
    assert_eq!(f.manager.release(&f.tag).unwrap().report, back);
}

#[test]
fn replacing_the_checker_needs_the_admin_and_the_current_checker() {
    let f = fleet(1);
    let (admin, checker) = (f.manager.admin(), f.manager.checker());
    let next = Address::generate(&f.env);
    assert!(!set_checker_signed_by(&f, &[], &next));
    assert!(!set_checker_signed_by(&f, &[&admin], &next));
    assert!(!set_checker_signed_by(&f, &[&checker], &next));
    assert_eq!(f.manager.checker(), checker);
    assert!(set_checker_signed_by(&f, &[&admin, &checker], &next));
    assert_eq!(f.manager.checker(), next);
}

#[test]
fn the_admin_cannot_become_the_checker() {
    let f = fleet(1);
    let admin = f.manager.admin();
    let err = f.manager.try_set_checker(&admin).unwrap_err().unwrap();
    assert_eq!(err, Error::CheckerIsAdmin.into());
}

#[test]
#[should_panic]
fn a_manager_with_one_key_for_both_roles_cannot_be_deployed() {
    let env = Env::default();
    let key = Address::generate(&env);
    env.register(FleetManager, (&key, &key));
}

#[test]
fn approval_of_a_report_on_another_member_list_is_refused() {
    let f = fleet(2);
    let report = BytesN::from_array(&f.env, &[7u8; 32]);
    let rehearsed = f.manager.fleet_hash(&f.tag);
    // A member joins between the rehearsal and the approval.
    let owner = Address::generate(&f.env);
    let args = vec![
        &f.env,
        owner.into_val(&f.env),
        5_000i128.into_val(&f.env),
        100u32.into_val(&f.env),
    ];
    f.manager
        .spawn(&f.tag, &BytesN::from_array(&f.env, &[42u8; 32]), &args);
    let err = f
        .manager
        .try_approve(&f.tag, &f.v1, &f.v2, &report, &rehearsed, &100)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::FleetChanged.into());
    assert_eq!(f.manager.approval(&f.tag), None);
}

#[test]
fn anyone_can_extend_a_known_tag() {
    let f = fleet(1);
    f.env.set_auths(&[]);
    f.manager.extend(&f.tag);
    let unknown = String::from_str(&f.env, "other");
    let err = f.manager.try_extend(&unknown).unwrap_err().unwrap();
    assert_eq!(err, Error::UnknownTag.into());
}
