//! Run the same calls against each member twice, once on the code it runs today and once
//! on the candidate, both on the same forked ledger state, and compare what happened.

use crate::fleet::{self, Executable, Fleet, Member};
use crate::scval::show;
use crate::source::{Fork, RunSource};
use anyhow::{anyhow, Result};
use serde::Serialize;
use soroban_sdk::testutils::{EnvTestConfig, Events, LedgerInfo, SnapshotSourceInput};
use soroban_sdk::{Address, Bytes, Env, String as SString, Symbol, TryFromVal, Val, Vec as SVec};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use stellar_xdr::{
    ContractDataEntry, ContractEventBody, ContractExecutable, Hash, LedgerEntry, LedgerEntryData,
    LedgerKey, ScVal,
};

/// One call to make against every member.
#[derive(Debug, Clone, Serialize)]
pub struct Call {
    pub function: String,
    #[serde(serialize_with = "ser_args")]
    pub args: Vec<ScVal>,
}

fn ser_args<S: serde::Serializer>(args: &[ScVal], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(args.iter().map(show))
}

impl Call {
    pub fn label(&self) -> String {
        format!(
            "{}({})",
            self.function,
            self.args.iter().map(show).collect::<Vec<_>>().join(", ")
        )
    }
}

pub struct Candidate {
    pub wasm: std::vec::Vec<u8>,
    pub hash: [u8; 32],
}

impl Candidate {
    pub fn new(wasm: std::vec::Vec<u8>) -> Self {
        use sha2::{Digest, Sha256};
        let hash = Sha256::digest(&wasm).into();
        Self { wasm, hash }
    }
}

/// What one call did on one version of the code.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Observation {
    /// `Ok(result)` or `Err(error)`, both as short text.
    pub outcome: std::result::Result<String, String>,
    /// Addresses whose authorization the call required.
    pub signers: BTreeSet<String>,
    /// Events the member emitted, as text.
    pub events: std::vec::Vec<String>,
    /// Storage entries of the member the call changed: key -> new value (or "<removed>").
    pub writes: BTreeMap<String, String>,
    /// Entries the call read that are archived on the network.
    #[serde(skip_serializing_if = "std::vec::Vec::is_empty")]
    pub archived_reads: std::vec::Vec<String>,
    /// Storage keys of the member the call touched -> whether the entry existed before it.
    pub touched: BTreeMap<String, bool>,
    /// Every ledger entry the call read, to re-check against the network.
    #[serde(skip)]
    pub reads: std::vec::Vec<LedgerKey>,
    /// What the call cost, as the host metered it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
}

/// The cost of one call as the Soroban host metered it. The host runs with mainnet's
/// per-transaction limits, so a call over them fails like it would on the network.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Cost {
    pub instructions: i64,
    /// Estimated resource fee in stroops without rent, from soroban-sdk's snapshot of
    /// mainnet fees. Rent is left out because it depends on how close each entry is to
    /// archival, and the candidate's freshly uploaded code always starts far from it.
    pub fee: i64,
}

/// A candidate call that needs this many times the current code's instructions is flagged.
pub const COST_WARN_RATIO: f64 = 1.5;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warn,
    Block,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub call: String,
    pub what: String,
    pub before: String,
    pub after: String,
    /// Evidence that helps explain the finding, when there is some.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallResult {
    pub call: String,
    pub current: Observation,
    pub candidate: Observation,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberReport {
    pub address: String,
    pub executable: Executable,
    pub verdict: Severity,
    pub findings: std::vec::Vec<Finding>,
    /// Calls on the current code checked against the network's own simulation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<Verified>,
    pub calls: std::vec::Vec<CallResult>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub struct Verified {
    pub calls: usize,
    pub matched: usize,
    /// Calls that differed because entries they read changed on the network after the
    /// fork was taken (an active pool trading, for example).
    pub moved: usize,
}

pub struct Policy {
    /// Functions whose result is expected to change (for example `version`).
    pub allow_changed: BTreeSet<String>,
    /// Also run each call on the current code through the network's simulateTransaction
    /// and compare it with the fork.
    pub verify: bool,
}

fn ledger_info(fork: &Fork) -> LedgerInfo {
    let d = soroban_ledger_snapshot::LedgerSnapshot::default();
    LedgerInfo {
        protocol_version: fork.ledger.protocol_version,
        sequence_number: fork.ledger.sequence_number,
        timestamp: fork.ledger.timestamp,
        network_id: fork.ledger.network_id(),
        base_reserve: 100,
        min_temp_entry_ttl: d.min_temp_entry_ttl,
        min_persistent_entry_ttl: d.min_persistent_entry_ttl,
        max_entry_ttl: d.max_entry_ttl,
    }
}

/// Ledger overrides that make `member` run `candidate` instead of its current code.
fn candidate_overrides(
    fork: &Fork,
    fleet: &Fleet,
    member: &Member,
    candidate: &Candidate,
) -> Result<BTreeMap<LedgerKey, (LedgerEntry, Option<u32>)>> {
    let mut out = BTreeMap::new();
    let (key, live) = match (&member.executable, &fleet.tag) {
        (Executable::FollowsTag, Some(tag)) => {
            // Point the tag at the candidate. This is exactly what the on-chain upgrade does.
            let key = fleet::tag_key(&tag.owner_sc, &tag.tag)?;
            let (mut entry, live) = fork
                .get(&key)
                .map_err(|e| anyhow!(e))?
                .ok_or_else(|| anyhow!("tag entry vanished"))?;
            if let LedgerEntryData::ContractData(ContractDataEntry { val, .. }) = &mut entry.data {
                *val = ScVal::Bytes(candidate.hash.to_vec().try_into()?);
            }
            out.insert(key.clone(), (entry, live));
            return Ok(out);
        }
        (Executable::Wasm { .. }, _) => {
            let key = fleet::instance_key(&member.sc_address);
            let (entry, live) = fork
                .get(&key)
                .map_err(|e| anyhow!(e))?
                .ok_or_else(|| anyhow!("instance entry vanished"))?;
            (key, (entry, live))
        }
        (other, _) => {
            return Err(anyhow!(
                "cannot rehearse a member whose executable is {other:?}"
            ))
        }
    };
    let (mut entry, live_until) = live;
    if let LedgerEntryData::ContractData(ContractDataEntry {
        val: ScVal::ContractInstance(inst),
        ..
    }) = &mut entry.data
    {
        inst.executable = ContractExecutable::Wasm(Hash(candidate.hash));
    }
    out.insert(key, (entry, live_until));
    Ok(out)
}

fn strkey(env: &Env, a: &Address) -> String {
    match ScVal::try_from_val(env, &a.to_val()) {
        Ok(ScVal::Address(sc)) => sc.to_string(),
        _ => "<address>".into(),
    }
}

/// The hash of the Wasm a member runs now, when it runs Wasm.
fn member_code_hash(fleet: &Fleet, member: &Member) -> Option<[u8; 32]> {
    match (&member.executable, &fleet.tag) {
        (Executable::FollowsTag, Some(t)) => Some(t.hash_bytes),
        (Executable::Wasm { hash }, _) => hex::decode(hash).ok()?.try_into().ok(),
        _ => None,
    }
}

fn observe(
    fork: &Rc<Fork>,
    fleet: &Fleet,
    member: &Member,
    call: &Call,
    candidate: Option<&Candidate>,
) -> Result<Observation> {
    let overrides = match candidate {
        Some(c) => candidate_overrides(fork, fleet, member, c)?,
        None => BTreeMap::new(),
    };
    let source = Rc::new(RunSource::new(fork.clone(), overrides));
    let mut env = Env::from_ledger_snapshot(SnapshotSourceInput {
        source: source.clone(),
        ledger_info: Some(ledger_info(fork)),
        snapshot: None,
    });
    // The SDK writes a test snapshot file when an env is dropped inside a test; a
    // rehearsal is not a test of ours, so keep the disk clean.
    env.set_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    // Both runs install their code the same way, so the metered cost compares the two
    // Wasm files and not how each code entry got into the ledger.
    let code = match candidate {
        Some(c) => Some(c.wasm.clone()),
        None => member_code_hash(fleet, member)
            .map(|h| crate::check::code_of(fork, h))
            .transpose()?,
    };
    if let Some(code) = code {
        env.deployer()
            .upload_contract_wasm(Bytes::from_slice(&env, &code));
    }
    env.mock_all_auths_allowing_non_root_auth();

    let contract = Address::from_string(&SString::from_str(&env, &member.address));
    let mut args: SVec<Val> = SVec::new(&env);
    for a in &call.args {
        args.push_back(
            Val::try_from_val(&env, a).map_err(|e| anyhow!("argument {}: {e:?}", show(a)))?,
        );
    }
    let function = Symbol::new(&env, &call.function);

    let result = catch_unwind(AssertUnwindSafe(|| {
        env.try_invoke_contract::<Val, soroban_sdk::Error>(&contract, &function, args)
    }));
    let outcome = match result {
        Ok(Ok(Ok(v))) => match ScVal::try_from_val(&env, &v) {
            Ok(sc) => Ok(show(&sc)),
            Err(e) => Ok(format!("<unconvertible {e:?}>")),
        },
        Ok(Ok(Err(e))) => Err(format!("result conversion failed: {e:?}")),
        Ok(Err(Ok(e))) => Err(format!("{e:?}")),
        Ok(Err(Err(e))) => Err(format!("{e:?}")),
        Err(_) => Err("host panic".to_string()),
    };

    let cost = catch_unwind(AssertUnwindSafe(|| {
        let estimate = env.cost_estimate();
        Cost {
            instructions: estimate.resources().instructions,
            fee: {
                let f = estimate.fee();
                f.total - f.persistent_entry_rent - f.temporary_entry_rent
            },
        }
    }))
    .ok();

    let signers = env
        .auths()
        .iter()
        .map(|(addr, _)| strkey(&env, addr))
        .collect();
    let member_id = match &member.sc_address {
        stellar_xdr::ScAddress::Contract(id) => Some(id.clone()),
        _ => None,
    };
    let events = env
        .events()
        .all()
        .events()
        .iter()
        .filter(|e| e.contract_id == member_id)
        .map(|e| match &e.body {
            ContractEventBody::V0(b) => format!(
                "[{}] {}",
                b.topics.iter().map(show).collect::<Vec<_>>().join(", "),
                show(&b.data)
            ),
        })
        .collect();
    let writes = member_writes(&source, &env, member);
    let touched = source
        .requested
        .borrow()
        .iter()
        .filter_map(|k| {
            member_entry_text(member, k).map(|name| (name, source.original(k).is_some()))
        })
        .collect();
    let archived_reads = source
        .archived
        .borrow()
        .iter()
        .map(ledger_key_text)
        .collect();
    let reads = source.requested.borrow().clone();
    Ok(Observation {
        outcome,
        signers,
        events,
        writes,
        archived_reads,
        touched,
        reads,
        cost,
    })
}

/// A ledger key as people read it: `C... Persistent:[Position]`, `C... instance`, `code <hash>`.
pub fn ledger_key_text(key: &LedgerKey) -> String {
    match key {
        LedgerKey::ContractData(d) => match &d.key {
            ScVal::LedgerKeyContractInstance => format!("{} instance", d.contract),
            other => format!("{} {:?}:{}", d.contract, d.durability, show(other)),
        },
        LedgerKey::ContractCode(c) => format!("code {}", hex::encode(c.hash.0)),
        other => format!("{other:?}"),
    }
}

/// `member`'s contract data entry as (key, value) text, or None for anything else.
fn member_entry_text(member: &Member, key: &LedgerKey) -> Option<String> {
    let LedgerKey::ContractData(kd) = key else {
        return None;
    };
    if kd.contract != member.sc_address {
        return None;
    }
    let key_text = match &kd.key {
        ScVal::LedgerKeyContractInstance => "<instance>".to_string(),
        other => show(other),
    };
    Some(format!("{:?}:{key_text}", kd.durability))
}

fn value_text(entry: &LedgerEntry) -> String {
    let LedgerEntryData::ContractData(d) = &entry.data else {
        return "<not contract data>".into();
    };
    match &d.val {
        // Instance entries carry the executable; compare their storage only.
        ScVal::ContractInstance(inst) => match &inst.storage {
            Some(m) => show(&ScVal::Map(Some(m.clone()))),
            None => "{}".into(),
        },
        other => show(other),
    }
}

/// What the call changed in `member`'s storage: every key the host touched whose value
/// after the call differs from what the run started with.
fn member_writes(source: &RunSource, env: &Env, member: &Member) -> BTreeMap<String, String> {
    let after: BTreeMap<LedgerKey, LedgerEntry> = env
        .to_ledger_snapshot()
        .ledger_entries
        .into_iter()
        .map(|(k, (e, _))| (*k, *e))
        .collect();
    let mut writes = BTreeMap::new();
    for key in source.requested.borrow().iter() {
        let Some(name) = member_entry_text(member, key) else {
            continue;
        };
        let before = source.original(key).map(|e| value_text(&e));
        let now = after.get(key).map(value_text);
        if before != now {
            writes.insert(name, now.unwrap_or_else(|| "<removed>".into()));
        }
    }
    writes
}

/// Which of the member's storage keys the failing candidate run went for, so a renamed
/// key or a value that no longer decodes is visible instead of only a host error.
fn failure_note(cur: &Observation, cand: &Observation) -> Option<String> {
    if matches!(&cand.outcome, Err(e) if e.contains("Budget") && e.contains("ExceededLimit")) {
        return Some(
            "the candidate goes over mainnet's per-transaction CPU or memory limit on this member's state"
                .into(),
        );
    }
    let list = |keys: std::vec::Vec<&String>| {
        keys.iter()
            .map(|k| k.as_str())
            .collect::<std::vec::Vec<_>>()
            .join(", ")
    };
    let missing: std::vec::Vec<&String> = cand
        .touched
        .iter()
        .filter(|(k, existed)| !**existed && !cur.touched.contains_key(*k))
        .map(|(k, _)| k)
        .collect();
    if !missing.is_empty() {
        return Some(format!(
            "the candidate looked up {}, which this member does not have",
            list(missing)
        ));
    }
    let read: std::vec::Vec<&String> = cand
        .touched
        .iter()
        .filter(|(k, existed)| **existed && k.as_str() != "Persistent:<instance>")
        .map(|(k, _)| k)
        .collect();
    (!read.is_empty()).then(|| format!("the candidate read {} and then failed", list(read)))
}

fn compare(
    call: &Call,
    cur: &Observation,
    cand: &Observation,
    policy: &Policy,
) -> std::vec::Vec<Finding> {
    let label = call.label();
    let finding = |severity, what: &str, before: String, after: String| Finding {
        severity,
        call: label.clone(),
        what: what.to_string(),
        before,
        after,
        note: None,
    };
    if let (Ok(a), Err(b)) = (&cur.outcome, &cand.outcome) {
        // Nothing else the failed call did (or skipped) is worth reporting.
        let mut f = finding(
            Severity::Block,
            "call fails on the candidate",
            a.clone(),
            b.clone(),
        );
        f.note = failure_note(cur, cand);
        return vec![f];
    }
    let mut f = std::vec::Vec::new();
    let mut add = |severity, what: &str, before: String, after: String| {
        f.push(finding(severity, what, before, after))
    };
    let allowed = policy.allow_changed.contains(&call.function);
    match (&cur.outcome, &cand.outcome) {
        (Err(a), Ok(b)) => add(
            Severity::Warn,
            "call that failed now succeeds",
            a.clone(),
            b.clone(),
        ),
        (Err(a), Err(b)) if a != b => add(
            Severity::Warn,
            "call fails differently",
            a.clone(),
            b.clone(),
        ),
        (Ok(a), Ok(b)) if a != b => add(
            if allowed {
                Severity::Info
            } else {
                Severity::Block
            },
            if allowed {
                "result changed (allowed)"
            } else {
                "result changed"
            },
            a.clone(),
            b.clone(),
        ),
        _ => {}
    }
    for s in cur.signers.difference(&cand.signers) {
        add(
            Severity::Block,
            "authorization no longer required",
            s.clone(),
            "-".into(),
        );
    }
    for s in cand.signers.difference(&cur.signers) {
        add(
            Severity::Warn,
            "new authorization required",
            "-".into(),
            s.clone(),
        );
    }
    if cur.events != cand.events && !allowed {
        add(
            Severity::Warn,
            "events changed",
            cur.events.join("; "),
            cand.events.join("; "),
        );
    }
    if cur.writes != cand.writes && !allowed && cur.outcome.is_ok() && cand.outcome.is_ok() {
        let keys: BTreeSet<&String> = cur.writes.keys().chain(cand.writes.keys()).collect();
        for key in keys {
            let (a, b) = (cur.writes.get(key), cand.writes.get(key));
            if a != b {
                let show =
                    |v: Option<&String>| v.cloned().unwrap_or_else(|| "(not written)".into());
                add(
                    Severity::Block,
                    &format!("stored {key} differs"),
                    show(a),
                    show(b),
                );
            }
        }
    }
    if let (Some(a), Some(b)) = (cur.cost, cand.cost) {
        if a.instructions > 0 && b.instructions as f64 > a.instructions as f64 * COST_WARN_RATIO {
            add(
                Severity::Warn,
                &format!(
                    "needs {:.1}x the CPU instructions; estimated fee without rent {} -> {} stroops",
                    b.instructions as f64 / a.instructions as f64,
                    a.fee,
                    b.fee
                ),
                a.instructions.to_string(),
                b.instructions.to_string(),
            );
        }
    }
    f
}

pub fn rehearse_member(
    fork: &Rc<Fork>,
    fleet: &Fleet,
    member: &Member,
    calls: &[Call],
    candidate: &Candidate,
    policy: &Policy,
) -> Result<MemberReport> {
    let mut findings = std::vec::Vec::new();
    let mut results = std::vec::Vec::new();
    match &member.executable {
        Executable::FollowsTag | Executable::Wasm { .. } => {}
        other => {
            return Ok(MemberReport {
                address: member.address.clone(),
                executable: other.clone(),
                verdict: Severity::Block,
                findings: vec![Finding {
                    severity: Severity::Block,
                    call: "-".into(),
                    what: "member does not run the tag's code, so this upgrade would not reach it as expected".into(),
                    before: format!("{other:?}"),
                    after: "-".into(),
                    note: None,
                }],
                verified: None,
                calls: vec![],
            })
        }
    }
    // Archived entry -> first call that read it. Reported once per entry.
    let mut archived: BTreeMap<String, String> = BTreeMap::new();
    let mut verified: Option<Verified> = None;
    let mut sims = if policy.verify {
        let requests: std::vec::Vec<_> = calls
            .iter()
            .map(|c| {
                (
                    member.sc_address.clone(),
                    c.function.clone(),
                    c.args.clone(),
                )
            })
            .collect();
        fork.simulate_all(&requests)
    } else {
        std::vec::Vec::new()
    }
    .into_iter();
    for call in calls {
        let current = observe(fork, fleet, member, call, None)?;
        if policy.verify {
            if let Some(sim) = sims.next().flatten() {
                let v = verified.get_or_insert_with(Verified::default);
                v.calls += 1;
                match sim {
                    Ok(sim) => {
                        let network = sim.outcome.as_ref().map(show).map_err(|e| e.clone());
                        let agree = match (&current.outcome, &network) {
                            (Ok(a), Ok(b)) => a == b,
                            (Err(_), Err(_)) => true,
                            _ => false,
                        };
                        let moved = if agree {
                            std::vec::Vec::new()
                        } else {
                            fork.changed_upstream(&current.reads).unwrap_or_default()
                        };
                        if agree {
                            v.matched += 1;
                        } else if !moved.is_empty() {
                            v.moved += 1;
                            findings.push(Finding {
                                severity: Severity::Info,
                                call: call.label(),
                                what: format!(
                                    "the network's simulation (ledger {}) differs because {} the call read changed on the network after the fork (ledger {}), first {}",
                                    sim.ledger,
                                    if moved.len() == 1 { "1 entry".to_string() } else { format!("{} entries", moved.len()) },
                                    fork.ledger.sequence_number,
                                    ledger_key_text(&moved[0]),
                                ),
                                before: current.outcome.clone().unwrap_or_else(|e| format!("fails: {e}")),
                                after: network.clone().unwrap_or_else(|e| format!("fails: {e}")),
                                note: None,
                            });
                        } else {
                            let text = |o: &std::result::Result<String, String>| match o {
                                Ok(v) => v.clone(),
                                Err(e) => format!("fails: {e}"),
                            };
                            findings.push(Finding {
                                severity: Severity::Warn,
                                call: call.label(),
                                what: format!(
                                    "the fork and the network's own simulation (ledger {}) disagree on the current code",
                                    sim.ledger
                                ),
                                before: text(&current.outcome),
                                after: text(&network),
                                note: None,
                            });
                        }
                    }
                    Err(e) => findings.push(Finding {
                        severity: Severity::Warn,
                        call: call.label(),
                        what: "could not simulate the call on the network".into(),
                        before: format!("{e:#}"),
                        after: "-".into(),
                        note: None,
                    }),
                }
            }
        }
        let cand = observe(fork, fleet, member, call, Some(candidate))?;
        findings.extend(compare(call, &current, &cand, policy));
        for k in &current.archived_reads {
            archived.entry(k.clone()).or_insert_with(|| call.label());
        }
        results.push(CallResult {
            call: call.label(),
            current,
            candidate: cand,
        });
    }
    for (key, call) in archived {
        findings.push(Finding {
            severity: Severity::Warn,
            call,
            what: "reads an archived entry; the network restores it first, for a fee".into(),
            before: key,
            after: "-".into(),
            note: None,
        });
    }
    let verdict = findings
        .iter()
        .map(|f| f.severity)
        .max()
        .unwrap_or(Severity::Info);
    Ok(MemberReport {
        address: member.address.clone(),
        executable: member.executable.clone(),
        verdict,
        findings,
        verified,
        calls: results,
    })
}
