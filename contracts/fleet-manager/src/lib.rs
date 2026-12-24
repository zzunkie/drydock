#![no_std]
//! Fleet manager for CAP-85 shared executables.
//!
//! Every contract deployed with `ContractExecutable::ExternalRef(manager, tag)` runs
//! whatever Wasm hash this contract stores under `tag`. Moving the tag upgrades the
//! whole fleet in one transaction, so this contract refuses an upgrade unless a
//! separate checker key has approved that exact move (from hash, to hash, the members
//! the rehearsal covered) within the last day. The admin alone can only undo the last
//! upgrade (`rollback`); replacing the checker needs the current checker too.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error,
    xdr::ToXdr, Address, BytesN, ContractExecutable, ContractExecutableRef, Env, String, Val, Vec,
};

/// Roughly 30 days of ledgers at 5 seconds each.
const ENTRY_TTL: u32 = 518_400;
const ENTRY_TTL_THRESHOLD: u32 = ENTRY_TTL - 17_280;
/// An approval can live at most about one day.
const MAX_APPROVAL_LEDGERS: u32 = 17_280;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    TagExists = 1,
    UnknownTag = 2,
    NoApproval = 3,
    ApprovalExpired = 4,
    StaleApproval = 5,
    WrongTarget = 6,
    FleetChanged = 7,
    NoPrevious = 8,
    ApprovalTooLong = 9,
    SameHash = 10,
    CheckerIsAdmin = 11,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Approval {
    /// Wasm hash the tag must point at when the upgrade runs.
    pub from: BytesN<32>,
    /// Wasm hash the checker rehearsed against live state.
    pub to: BytesN<32>,
    /// SHA-256 of the Drydock report the checker signed off on.
    pub report: BytesN<32>,
    /// SHA-256 of the XDR of the member list the report covered. It equals the tag's list
    /// both when the approval is recorded and when the upgrade runs.
    pub fleet: BytesN<32>,
    /// Last ledger at which the approval can be used.
    pub expires: u32,
}

/// The upgrade that put a tag's current code in place, kept so anyone can later check
/// which Drydock report approved the code the fleet runs (events expire from RPC).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Release {
    pub from: BytesN<32>,
    pub to: BytesN<32>,
    /// SHA-256 of the Drydock report the checker approved.
    pub report: BytesN<32>,
    /// Ledger the upgrade ran in.
    pub ledger: u32,
}

#[contracttype]
#[derive(Clone)]
enum Key {
    Admin,
    Checker,
    Members(String),
    Approval(String),
    Previous(String),
    Release(String),
}

#[contractevent(topics = ["spawned"])]
pub struct Spawned {
    #[topic]
    pub tag: String,
    pub member: Address,
}

#[contractevent(topics = ["approved"])]
pub struct Approved {
    #[topic]
    pub tag: String,
    pub from: BytesN<32>,
    pub to: BytesN<32>,
    pub report: BytesN<32>,
    pub expires: u32,
}

#[contractevent(topics = ["upgraded"])]
pub struct Upgraded {
    #[topic]
    pub tag: String,
    pub from: BytesN<32>,
    pub to: BytesN<32>,
    pub report: BytesN<32>,
    pub members: u32,
}

#[contractevent(topics = ["rolled_back"])]
pub struct RolledBack {
    #[topic]
    pub tag: String,
    pub from: BytesN<32>,
    pub to: BytesN<32>,
}

#[contract]
pub struct FleetManager;

fn admin(env: &Env) -> Address {
    env.storage().instance().get(&Key::Admin).unwrap()
}

fn checker(env: &Env) -> Address {
    env.storage().instance().get(&Key::Checker).unwrap()
}

fn current_or_panic(env: &Env, tag: &String) -> BytesN<32> {
    match env.executable_refs().get(tag) {
        Some(h) => h,
        None => panic_with_error!(env, Error::UnknownTag),
    }
}

fn members_of(env: &Env, tag: &String) -> Vec<Address> {
    env.storage()
        .persistent()
        .get(&Key::Members(tag.clone()))
        .unwrap_or(Vec::new(env))
}

fn fleet_hash(env: &Env, members: &Vec<Address>) -> BytesN<32> {
    env.crypto().sha256(&members.clone().to_xdr(env)).into()
}

/// One key holding both roles could approve its own upgrade.
fn require_separate(env: &Env, admin: &Address, checker: &Address) {
    if admin == checker {
        panic_with_error!(env, Error::CheckerIsAdmin);
    }
}

fn bump(env: &Env, tag: &String) {
    env.storage()
        .instance()
        .extend_ttl(ENTRY_TTL_THRESHOLD, ENTRY_TTL);
    env.executable_refs()
        .extend_ttl(tag, ENTRY_TTL_THRESHOLD, ENTRY_TTL);
    for key in [
        Key::Members(tag.clone()),
        Key::Previous(tag.clone()),
        Key::Release(tag.clone()),
    ] {
        if env.storage().persistent().has(&key) {
            env.storage()
                .persistent()
                .extend_ttl(&key, ENTRY_TTL_THRESHOLD, ENTRY_TTL);
        }
    }
}

#[contractimpl]
impl FleetManager {
    pub fn __constructor(env: Env, admin: Address, checker: Address) {
        require_separate(&env, &admin, &checker);
        env.storage().instance().set(&Key::Admin, &admin);
        env.storage().instance().set(&Key::Checker, &checker);
    }

    /// Create `tag` pointing at an uploaded Wasm hash. Tags cannot be deleted (CAP-85).
    pub fn create_tag(env: Env, tag: String, wasm_hash: BytesN<32>) {
        admin(&env).require_auth();
        if env.executable_refs().has(&tag) {
            panic_with_error!(&env, Error::TagExists);
        }
        env.executable_refs().set(&tag, &wasm_hash);
        bump(&env, &tag);
    }

    /// Deploy a new member that runs the code behind `tag`.
    pub fn spawn(env: Env, tag: String, salt: BytesN<32>, constructor_args: Vec<Val>) -> Address {
        admin(&env).require_auth();
        current_or_panic(&env, &tag);
        let member = env.deployer().with_current_contract(salt).deploy_contract(
            ContractExecutable::ExternalRef(ContractExecutableRef {
                owner: env.current_contract_address(),
                tag: tag.clone(),
            }),
            constructor_args,
        );
        let mut members = members_of(&env, &tag);
        members.push_back(member.clone());
        env.storage()
            .persistent()
            .set(&Key::Members(tag.clone()), &members);
        bump(&env, &tag);
        Spawned {
            tag,
            member: member.clone(),
        }
        .publish(&env);
        member
    }

    /// Record that the checker rehearsed `from -> to` against the members hashed in `fleet`
    /// and it passed. Refused when `fleet` is not the tag's member list now, so a report that
    /// left a member out, or is older than the newest member, cannot be approved.
    pub fn approve(
        env: Env,
        tag: String,
        from: BytesN<32>,
        to: BytesN<32>,
        report: BytesN<32>,
        fleet: BytesN<32>,
        valid_for_ledgers: u32,
    ) {
        checker(&env).require_auth();
        if valid_for_ledgers > MAX_APPROVAL_LEDGERS {
            panic_with_error!(&env, Error::ApprovalTooLong);
        }
        if from == to {
            panic_with_error!(&env, Error::SameHash);
        }
        if fleet != fleet_hash(&env, &members_of(&env, &tag)) {
            panic_with_error!(&env, Error::FleetChanged);
        }
        let approval = Approval {
            from: from.clone(),
            to: to.clone(),
            report: report.clone(),
            fleet,
            expires: env.ledger().sequence() + valid_for_ledgers,
        };
        let key = Key::Approval(tag.clone());
        env.storage().persistent().set(&key, &approval);
        env.storage()
            .persistent()
            .extend_ttl(&key, valid_for_ledgers, valid_for_ledgers);
        Approved {
            tag,
            from,
            to,
            report,
            expires: approval.expires,
        }
        .publish(&env);
    }

    /// Move `tag` to `to`. Needs the admin and an unexpired approval for exactly this move.
    pub fn upgrade(env: Env, tag: String, to: BytesN<32>) {
        admin(&env).require_auth();
        let current = current_or_panic(&env, &tag);
        let key = Key::Approval(tag.clone());
        let approval: Approval = match env.storage().persistent().get(&key) {
            Some(a) => a,
            None => panic_with_error!(&env, Error::NoApproval),
        };
        if env.ledger().sequence() > approval.expires {
            panic_with_error!(&env, Error::ApprovalExpired);
        }
        if approval.from != current {
            panic_with_error!(&env, Error::StaleApproval);
        }
        if approval.to != to {
            panic_with_error!(&env, Error::WrongTarget);
        }
        let members = members_of(&env, &tag);
        if approval.fleet != fleet_hash(&env, &members) {
            panic_with_error!(&env, Error::FleetChanged);
        }
        env.storage().persistent().remove(&key);
        env.storage()
            .persistent()
            .set(&Key::Previous(tag.clone()), &current);
        env.storage().persistent().set(
            &Key::Release(tag.clone()),
            &Release {
                from: current.clone(),
                to: to.clone(),
                report: approval.report.clone(),
                ledger: env.ledger().sequence(),
            },
        );
        env.executable_refs().set(&tag, &to);
        bump(&env, &tag);
        Upgraded {
            tag,
            from: current,
            to,
            report: approval.report,
            members: members.len(),
        }
        .publish(&env);
    }

    /// Point `tag` back at the hash it ran before the last upgrade. The admin can do this
    /// alone, once per upgrade, so a bad release can be undone without waiting for the checker.
    pub fn rollback(env: Env, tag: String) {
        admin(&env).require_auth();
        let current = current_or_panic(&env, &tag);
        let prev_key = Key::Previous(tag.clone());
        let previous: BytesN<32> = match env.storage().persistent().get(&prev_key) {
            Some(p) => p,
            None => panic_with_error!(&env, Error::NoPrevious),
        };
        env.storage().persistent().remove(&prev_key);
        // No report approved the code we return to, so there is no release to show.
        env.storage()
            .persistent()
            .remove(&Key::Release(tag.clone()));
        env.executable_refs().set(&tag, &previous);
        bump(&env, &tag);
        RolledBack {
            tag,
            from: current,
            to: previous,
        }
        .publish(&env);
    }

    /// Anyone can keep the tag, member list and manager alive. If the tag entry is
    /// archived, every member stops resolving its code.
    pub fn extend(env: Env, tag: String) {
        current_or_panic(&env, &tag);
        bump(&env, &tag);
    }

    /// Hand the checker role to another key. Needs the admin and the current checker:
    /// otherwise the admin could install a key of its own and approve its own upgrade.
    /// If the checker key is lost it cannot be replaced, and the tag can no longer be
    /// upgraded, only rolled back once.
    pub fn set_checker(env: Env, checker: Address) {
        let admin = admin(&env);
        admin.require_auth();
        self::checker(&env).require_auth();
        require_separate(&env, &admin, &checker);
        env.storage().instance().set(&Key::Checker, &checker);
    }

    pub fn current(env: Env, tag: String) -> Option<BytesN<32>> {
        env.executable_refs().get(&tag)
    }

    pub fn previous(env: Env, tag: String) -> Option<BytesN<32>> {
        env.storage().persistent().get(&Key::Previous(tag))
    }

    /// The approved upgrade behind the tag's current code, if it got there by `upgrade`.
    pub fn release(env: Env, tag: String) -> Option<Release> {
        env.storage().persistent().get(&Key::Release(tag))
    }

    pub fn members(env: Env, tag: String) -> Vec<Address> {
        members_of(&env, &tag)
    }

    pub fn approval(env: Env, tag: String) -> Option<Approval> {
        env.storage().persistent().get(&Key::Approval(tag))
    }

    pub fn fleet_hash(env: Env, tag: String) -> BytesN<32> {
        fleet_hash(&env, &members_of(&env, &tag))
    }

    pub fn admin(env: Env) -> Address {
        admin(&env)
    }

    pub fn checker(env: Env) -> Address {
        checker(&env)
    }
}

#[cfg(test)]
mod test;
