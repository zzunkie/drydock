//! Run the same calls against each member twice, once on the code it runs today and once
//! on the candidate, both on the same forked ledger state, and compare what happened.

use crate::fleet::{self, Executable, Fleet, Member};
use crate::history::Replay;
use crate::scval::{show, typed};
use crate::source::{Fork, RunSource};
use anyhow::{anyhow, Result};
use serde::Serialize;
use soroban_sdk::testutils::cost_estimate::{
    InvocationResourceLimits, NetworkInvocationResourceLimits,
};
use soroban_sdk::testutils::{EnvTestConfig, Events, LedgerInfo, SnapshotSourceInput};
use soroban_sdk::{Address, Bytes, Env, String as SString, Symbol, TryFromVal, Val, Vec as SVec};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use stellar_xdr::{
    ContractDataEntry, ContractEvent, ContractEventBody, ContractEventType, ContractExecutable,
    Hash, LedgerEntry, LedgerEntryData, LedgerKey, ScAddress, ScVal,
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
    /// The values behind the text above. The two runs are compared on these.
    #[serde(skip)]
    pub exact: Exact,
}

/// What a call returned, emitted and stored, with types: the text of an [`Observation`]
/// reads the same for `100` as an i128 and as a u128.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exact {
    pub result: Option<ScVal>,
    pub events: std::vec::Vec<ContractEvent>,
    pub writes: BTreeMap<LedgerKey, Write>,
}

/// One storage entry a call changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    /// The entry's key as text.
    pub name: String,
    /// The new value as text, or "<removed>".
    pub text: String,
    /// The new value, unless the entry was removed.
    pub value: Option<ScVal>,
}

/// The changed entries as the report shows them: key -> new value.
fn writes_text(writes: &BTreeMap<LedgerKey, Write>) -> BTreeMap<String, String> {
    writes
        .values()
        .map(|w| (w.name.clone(), w.text.clone()))
        .collect()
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

type Overrides = BTreeMap<LedgerKey, (LedgerEntry, Option<u32>)>;

/// Ledger overrides that make `member` run `candidate` instead of its current code.
fn candidate_overrides(
    fork: &Fork,
    fleet: &Fleet,
    member: &Member,
    candidate: &Candidate,
) -> Result<Overrides> {
    let mut out = BTreeMap::new();
    point_at_candidate(fork, fleet, member, candidate, &mut out)?;
    Ok(out)
}

/// Add to `overrides` what makes `member` run `candidate`, starting from the entry
/// `overrides` already holds for it, if any, and otherwise from the fork.
fn point_at_candidate(
    fork: &Fork,
    fleet: &Fleet,
    member: &Member,
    candidate: &Candidate,
    overrides: &mut Overrides,
) -> Result<()> {
    let current = |overrides: &Overrides, key: &LedgerKey, what: &str| {
        if let Some(hit) = overrides.get(key) {
            return Ok(hit.clone());
        }
        fork.get(key)
            .map_err(|e| anyhow!(e))?
            .ok_or_else(|| anyhow!("{what} entry vanished"))
    };
    match (&member.executable, &fleet.tag) {
        (Executable::FollowsTag, Some(tag)) => {
            // Point the tag at the candidate. This is exactly what the on-chain upgrade does.
            let key = fleet::tag_key(&tag.owner_sc, &tag.tag)?;
            let (mut entry, live) = current(overrides, &key, "tag")?;
            if let LedgerEntryData::ContractData(ContractDataEntry { val, .. }) = &mut entry.data {
                *val = ScVal::Bytes(candidate.hash.to_vec().try_into()?);
            }
            overrides.insert(key, (entry, live));
        }
        (Executable::Wasm { .. }, _) => {
            let key = fleet::instance_key(&member.sc_address);
            let (mut entry, live) = current(overrides, &key, "instance")?;
            if let LedgerEntryData::ContractData(ContractDataEntry {
                val: ScVal::ContractInstance(inst),
                ..
            }) = &mut entry.data
            {
                inst.executable = ContractExecutable::Wasm(Hash(candidate.hash));
            }
            overrides.insert(key, (entry, live));
        }
        (other, _) => {
            return Err(anyhow!(
                "cannot rehearse a member whose executable is {other:?}"
            ))
        }
    }
    Ok(())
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

/// A fresh host over `source` at `info`, with `code` uploaded and authorization recorded
/// instead of enforced.
fn new_host(source: &Rc<RunSource>, info: LedgerInfo, code: Option<&[u8]>) -> Env {
    let mut host = Env::from_ledger_snapshot(SnapshotSourceInput {
        source: source.clone(),
        ledger_info: Some(info),
        snapshot: None,
    });
    // The SDK writes a test snapshot file when an env is dropped inside a test; a
    // rehearsal is not a test of ours, so keep the disk clean.
    host.set_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    // Both runs install their code the same way, so the metered cost compares the two
    // Wasm files and not how each code entry got into the ledger.
    if let Some(code) = code {
        host.deployer()
            .upload_contract_wasm(Bytes::from_slice(&host, code));
    }
    host.mock_all_auths_allowing_non_root_auth();
    host
}

/// Call `function(args)` on `contract` and return the result or the error as text, and the
/// result itself.
fn invoke(
    host: &Env,
    contract: &str,
    function: &str,
    call_args: &[ScVal],
) -> Result<(std::result::Result<String, String>, Option<ScVal>)> {
    let contract = Address::from_string(&SString::from_str(host, contract));
    let mut args: SVec<Val> = SVec::new(host);
    for a in call_args {
        args.push_back(
            Val::try_from_val(host, a).map_err(|e| anyhow!("argument {}: {e:?}", show(a)))?,
        );
    }
    let function = Symbol::new(host, function);
    let result = catch_unwind(AssertUnwindSafe(|| {
        host.try_invoke_contract::<Val, soroban_sdk::Error>(&contract, &function, args)
    }));
    let mut value = None;
    let outcome = match result {
        Ok(Ok(Ok(v))) => match ScVal::try_from_val(host, &v) {
            Ok(sc) => {
                let text = show(&sc);
                value = Some(sc);
                Ok(text)
            }
            Err(e) => Ok(format!("<unconvertible {e:?}>")),
        },
        Ok(Ok(Err(e))) => Err(format!("result conversion failed: {e:?}")),
        Ok(Err(Ok(e))) => Err(with_cause(host, format!("{e:?}"))),
        Ok(Err(Err(e))) => Err(with_cause(host, format!("{e:?}"))),
        Err(p) => Err(
            match p
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| p.downcast_ref::<&str>().copied())
            {
                Some(m) => format!("host panic: {}", m.lines().next().unwrap_or(m)),
                None => "host panic".to_string(),
            },
        ),
    };
    Ok((outcome, value))
}

/// A failure that surfaced through other frames (a host error, a trap) loses where it
/// started; the host's first diagnostic error says, for example "VM call trapped:
/// UnreachableCodeReached, get_reserves". A contract's own error code is kept as it is.
fn with_cause(host: &Env, error: String) -> String {
    if error.starts_with("Error(Contract,") {
        return error;
    }
    let Ok(events) = host.host().get_events() else {
        return error;
    };
    let cause = events.0.iter().find_map(|he| {
        let e = &he.event;
        if e.type_ != ContractEventType::Diagnostic {
            return None;
        }
        let ContractEventBody::V0(b) = &e.body;
        if !matches!(b.topics.first(), Some(ScVal::Symbol(s)) if s.0.as_slice() == b"error") {
            return None;
        }
        let text = |v: &ScVal| match v {
            ScVal::String(s) => s.to_utf8_string_lossy(),
            ScVal::Symbol(s) => s.to_utf8_string_lossy(),
            other => show(other),
        };
        Some(match &b.data {
            ScVal::Vec(Some(items)) => items
                .iter()
                .take(2)
                .map(text)
                .collect::<std::vec::Vec<_>>()
                .join(", "),
            other => text(other),
        })
    });
    match cause {
        Some(c) => format!("{error} ({c})"),
        None => error,
    }
}

/// What the last invocation cost, as the host metered it.
fn metered(host: &Env) -> Option<Cost> {
    catch_unwind(AssertUnwindSafe(|| {
        let estimate = host.cost_estimate();
        Cost {
            instructions: estimate.resources().instructions,
            fee: {
                let f = estimate.fee();
                f.total - f.persistent_entry_rent - f.temporary_entry_rent
            },
        }
    }))
    .ok()
}

fn signers_of(host: &Env) -> BTreeSet<String> {
    host.auths()
        .iter()
        .map(|(addr, _)| strkey(host, addr))
        .collect()
}

/// An event as text, `[topics] data`, after the contract that emitted it when `with_contract`.
/// `text` writes the values: [`show`] or [`typed`].
fn event_text(e: &ContractEvent, with_contract: bool, text: fn(&ScVal) -> String) -> String {
    let ContractEventBody::V0(b) = &e.body;
    let body = format!(
        "[{}] {}",
        b.topics.iter().map(text).collect::<Vec<_>>().join(", "),
        text(&b.data)
    );
    match (&e.contract_id, with_contract) {
        (Some(id), true) => format!("{} {body}", ScAddress::Contract(id.clone())),
        _ => body,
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
    let code = match candidate {
        Some(c) => Some(c.wasm.clone()),
        None => member_code_hash(fleet, member)
            .map(|h| crate::check::code_of(fork, h))
            .transpose()?,
    };
    let host = new_host(&source, ledger_info(fork), code.as_deref());
    let (outcome, result) = invoke(&host, &member.address, &call.function, &call.args)?;
    let cost = metered(&host);
    let signers = signers_of(&host);
    let member_id = match &member.sc_address {
        stellar_xdr::ScAddress::Contract(id) => Some(id.clone()),
        _ => None,
    };
    let events: std::vec::Vec<ContractEvent> = host
        .events()
        .all()
        .events()
        .iter()
        .filter(|e| e.contract_id == member_id)
        .cloned()
        .collect();
    let writes = member_writes(&source, &host, member);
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
        events: events.iter().map(|e| event_text(e, false, show)).collect(),
        writes: writes_text(&writes),
        archived_reads,
        touched,
        reads,
        cost,
        exact: Exact {
            result,
            events,
            writes,
        },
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
        LedgerKey::Account(a) => format!("{} account", ScAddress::Account(a.account_id.clone())),
        LedgerKey::Trustline(t) => format!(
            "{} trustline {}",
            ScAddress::Account(t.account_id.clone()),
            asset_text(&t.asset)
        ),
        other => format!("{other:?}"),
    }
}

fn asset_text(a: &stellar_xdr::TrustLineAsset) -> String {
    use stellar_xdr::TrustLineAsset as A;
    let code = |c: &[u8]| {
        String::from_utf8_lossy(c)
            .trim_end_matches('\0')
            .to_string()
    };
    match a {
        A::Native => "XLM".into(),
        A::CreditAlphanum4(x) => format!(
            "{}:{}",
            code(&x.asset_code.0),
            ScAddress::Account(x.issuer.clone())
        ),
        A::CreditAlphanum12(x) => format!(
            "{}:{}",
            code(&x.asset_code.0),
            ScAddress::Account(x.issuer.clone())
        ),
        A::PoolShare(h) => format!("pool {}", hex::encode(h.0 .0)),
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
    let d = match &entry.data {
        LedgerEntryData::ContractData(d) => d,
        LedgerEntryData::Account(a) => return format!("balance {}", a.balance),
        LedgerEntryData::Trustline(t) => return format!("balance {}", t.balance),
        _ => return "<not contract data>".into(),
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

/// The part of an entry a rehearsal compares, as [`value_text`] shows it, with its types.
fn stored(entry: &LedgerEntry) -> ScVal {
    match &entry.data {
        LedgerEntryData::ContractData(d) => match &d.val {
            ScVal::ContractInstance(inst) => {
                ScVal::Map(Some(inst.storage.clone().unwrap_or_default()))
            }
            other => other.clone(),
        },
        LedgerEntryData::Account(a) => ScVal::I64(a.balance),
        LedgerEntryData::Trustline(t) => ScVal::I64(t.balance),
        _ => ScVal::Void,
    }
}

/// The change a run made to one entry, or None if it left the entry as it was.
fn write_of(
    name: String,
    before: Option<&LedgerEntry>,
    now: Option<&LedgerEntry>,
) -> Option<Write> {
    let value = now.map(stored);
    (before.map(stored) != value).then(|| Write {
        name,
        text: now.map_or_else(|| "<removed>".into(), value_text),
        value,
    })
}

/// What the call changed in `member`'s storage: every key the host touched whose value
/// after the call differs from what the run started with.
fn member_writes(source: &RunSource, env: &Env, member: &Member) -> BTreeMap<LedgerKey, Write> {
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
        if let Some(w) = write_of(name, source.original(key).as_ref(), after.get(key)) {
            writes.insert(key.clone(), w);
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
        (Err(a), Err(b)) => add(
            Severity::Warn,
            "call fails on the current code too, so it says nothing about the candidate",
            a.clone(),
            b.clone(),
        ),
        (Ok(a), Ok(b)) if a != b || cur.exact.result != cand.exact.result => {
            let (before, after) = match (&cur.exact.result, &cand.exact.result) {
                (Some(x), Some(y)) if a == b => (typed(x), typed(y)),
                _ => (a.clone(), b.clone()),
            };
            add(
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
                before,
                after,
            )
        }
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
    if cur.exact.events != cand.exact.events {
        let (mut before, mut after) = (cur.events.join("; "), cand.events.join("; "));
        if before == after {
            let text = |o: &Observation| {
                o.exact
                    .events
                    .iter()
                    .map(|e| event_text(e, false, typed))
                    .collect::<std::vec::Vec<_>>()
                    .join("; ")
            };
            (before, after) = (text(cur), text(cand));
        }
        add(Severity::Warn, "events changed", before, after);
    }
    let (cur_writes, cand_writes) = (&cur.exact.writes, &cand.exact.writes);
    if cur_writes != cand_writes && cur.outcome.is_ok() && cand.outcome.is_ok() {
        // Ordered by name, as in the report. Two keys of different types can share a name.
        let keys: BTreeSet<(&str, &LedgerKey)> = cur_writes
            .iter()
            .chain(cand_writes.iter())
            .map(|(k, w)| (w.name.as_str(), k))
            .collect();
        for (name, key) in keys {
            let (a, b) = (cur_writes.get(key), cand_writes.get(key));
            if a == b {
                continue;
            }
            let (before, after) = match (a, b) {
                (
                    Some(Write {
                        text: x,
                        value: Some(v),
                        ..
                    }),
                    Some(Write {
                        text: y,
                        value: Some(w),
                        ..
                    }),
                ) if x == y => (typed(v), typed(w)),
                _ => {
                    let text = |w: Option<&Write>| {
                        w.map_or_else(|| "(not written)".to_string(), |w| w.text.clone())
                    };
                    (text(a), text(b))
                }
            };
            add(
                Severity::Block,
                &format!("stored {name} differs"),
                before,
                after,
            );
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
            what: "reads an archived entry, which the network restores as part of the transaction for an extra fee".into(),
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

/// One transaction from the fleet's recent traffic, run again at its own ledger
/// with the entries it changed restored: once on the current code and once with the fleet members it touched on the candidate.
#[derive(Debug, Clone, Serialize)]
pub struct TxReport {
    pub hash: String,
    pub ledger: u32,
    /// The contract the transaction called, and the call.
    pub contract: String,
    pub function: String,
    pub args: std::vec::Vec<String>,
    /// Fleet members the transaction touched. These run the candidate in its second run.
    pub members: std::vec::Vec<String>,
    /// Whether the run on the current code returned what the chain recorded, emitted the
    /// same events and left the same ledger entries.
    pub reproduced: bool,
    /// What differed from the chain when it did not.
    #[serde(skip_serializing_if = "std::vec::Vec::is_empty")]
    pub differs_from_chain: std::vec::Vec<String>,
    pub verdict: Severity,
    pub findings: std::vec::Vec<Finding>,
    pub current: Observation,
    pub candidate: Observation,
}

/// A replayed entry that is no longer in the fork still needs a TTL. This many ledgers past
/// the transaction keeps it live for the replay.
const REPLAY_TTL: u32 = 17_280;

/// How many times mainnet's CPU and memory limits the test host may spend, bookkeeping included.
const SHADOW_ROOM: u64 = 100;

/// The fork as `replay` found it: the entries it changed set back to their earlier values,
/// the ones it created taken away. Entries it only read stay as the fork has them.
fn state_before(fork: &Fork, replay: &Replay) -> (Overrides, BTreeSet<LedgerKey>) {
    let mut overrides = BTreeMap::new();
    let mut absent = BTreeSet::new();
    for (key, entry) in &replay.before {
        match entry {
            Some(e) => {
                let live = match key {
                    LedgerKey::ContractData(_) | LedgerKey::ContractCode(_) => Some(
                        fork.get(key)
                            .ok()
                            .flatten()
                            .and_then(|(_, l)| l)
                            .unwrap_or(replay.ledger + REPLAY_TTL),
                    ),
                    _ => None,
                };
                overrides.insert(key.clone(), (e.clone(), live));
            }
            None => {
                absent.insert(key.clone());
            }
        }
    }
    (overrides, absent)
}

/// Entries a replay compares: contract data other than authorization nonces, accounts and
/// trustlines. Both runs spend the same nonces, which only say an authorization was used.
fn replay_compares(key: &LedgerKey) -> bool {
    match key {
        LedgerKey::ContractData(d) => !matches!(d.key, ScVal::LedgerKeyNonce(_)),
        LedgerKey::Account(_) | LedgerKey::Trustline(_) => true,
        _ => false,
    }
}

/// Fleet members whose instance the transaction declared in its footprint.
fn touched_members<'a>(fleet: &'a Fleet, replay: &Replay) -> std::vec::Vec<&'a Member> {
    let footprint: BTreeSet<&LedgerKey> = replay.footprint.iter().collect();
    fleet
        .members
        .iter()
        .filter(|m| footprint.contains(&fleet::instance_key(&m.sc_address)))
        .collect()
}

type EndState = BTreeMap<LedgerKey, Option<LedgerEntryData>>;

/// Run `replay` once, on the current code or with `members` on `candidate`. Also returns
/// how the entries the chain recorded as changed ended up.
fn run_replay(
    fork: &Rc<Fork>,
    fleet: &Fleet,
    replay: &Replay,
    members: &[&Member],
    current_code: &[u8],
    candidate: Option<&Candidate>,
) -> Result<(Observation, EndState)> {
    let (mut overrides, absent) = state_before(fork, replay);
    if let Some(c) = candidate {
        for m in members {
            point_at_candidate(fork, fleet, m, c, &mut overrides)?;
        }
    }
    let mut source = RunSource::new(fork.clone(), overrides);
    source.absent = absent;
    source.sequence = replay.ledger;
    let source = Rc::new(source);
    let mut info = ledger_info(fork);
    info.sequence_number = replay.ledger;
    info.timestamp = replay.close_time;
    let code = candidate.map(|c| c.wasm.as_slice()).unwrap_or(current_code);
    let host = new_host(&source, info, Some(code));
    // Authorization runs for real here: the signatures the transaction carried are checked
    // again, nonces included, and smart accounts run their own `__check_auth`. A candidate
    // that asks for a different authorization fails the call.
    // Source-account authorizations are bound to the source when they are set, so it
    // comes first.
    host.host()
        .set_source_account(replay.source.clone())
        .map_err(|e| anyhow!("set the source account: {e:?}"))?;
    host.set_auths(&replay.auth);
    // The test host also meters its own bookkeeping (debug events, the record of
    // authorizations) against a shadow budget the size of the real one, and a transaction
    // with a deep call tree uses it up. Room for that bookkeeping; the soroban-sdk test
    // host still checks mainnet's per-transaction limits on what the transaction itself
    // used after every call.
    let limits = InvocationResourceLimits::mainnet();
    host.cost_estimate().budget().reset_limits(
        limits.instructions as u64 * SHADOW_ROOM,
        limits.mem_bytes as u64 * SHADOW_ROOM,
    );
    let (outcome, result) = invoke(
        &host,
        &replay.contract.to_string(),
        &replay.function,
        &replay.args,
    )?;
    let cost = metered(&host);
    let signers = signers_of(&host);
    let events: std::vec::Vec<ContractEvent> = host
        .events()
        .all()
        .events()
        .iter()
        .filter(|e| e.type_ == ContractEventType::Contract)
        .cloned()
        .collect();
    let after: BTreeMap<LedgerKey, LedgerEntry> = host
        .to_ledger_snapshot()
        .ledger_entries
        .into_iter()
        .map(|(k, (e, _))| (*k, *e))
        .collect();
    let requested = source.requested.borrow().clone();
    let mut writes = BTreeMap::new();
    for key in requested.iter().filter(|k| replay_compares(k)) {
        let name = ledger_key_text(key);
        if let Some(w) = write_of(name, source.original(key).as_ref(), after.get(key)) {
            writes.insert(key.clone(), w);
        }
    }
    let touched = requested
        .iter()
        .filter_map(|k| {
            members
                .iter()
                .find_map(|m| member_entry_text(m, k))
                .map(|name| (name, source.original(k).is_some()))
        })
        .collect();
    let archived_reads = source
        .archived
        .borrow()
        .iter()
        .map(ledger_key_text)
        .collect();
    let end = replay
        .after
        .keys()
        .map(|k| (k.clone(), after.get(k).map(|e| e.data.clone())))
        .collect();
    Ok((
        Observation {
            outcome,
            signers,
            events: events.iter().map(|e| event_text(e, true, show)).collect(),
            writes: writes_text(&writes),
            archived_reads,
            touched,
            reads: requested,
            cost,
            exact: Exact {
                result,
                events,
                writes,
            },
        },
        end,
    ))
}

/// How the run on the current code differs from what the chain recorded.
fn chain_differences(replay: &Replay, cur: &Observation, end: &EndState) -> std::vec::Vec<String> {
    let mut out = std::vec::Vec::new();
    match (&cur.outcome, &replay.return_value) {
        (Err(e), _) => out.push(format!("fails on the current code: {e}")),
        (Ok(a), Some(b)) if *a != show(b) => {
            out.push(format!("returns {a}; the chain recorded {}", show(b)))
        }
        _ => {}
    }
    let chain: std::vec::Vec<String> = replay
        .events
        .iter()
        .map(|e| event_text(e, true, show))
        .collect();
    if chain != cur.events {
        out.push(format!(
            "emits {} event(s) that differ from the {} the chain recorded",
            cur.events.len(),
            chain.len()
        ));
    }
    let differing: std::vec::Vec<String> = replay
        .after
        .iter()
        .filter(|(k, v)| {
            replay_compares(k)
                && end.get(*k).cloned().flatten() != v.as_ref().map(|e| e.data.clone())
        })
        .map(|(k, _)| ledger_key_text(k))
        .collect();
    if !differing.is_empty() {
        out.push(format!(
            "leaves {} ledger entr{} different from the chain's ({})",
            differing.len(),
            if differing.len() == 1 { "y" } else { "ies" },
            differing.join(", ")
        ));
    }
    out
}

pub fn replay_transaction(
    fork: &Rc<Fork>,
    fleet: &Fleet,
    replay: &Replay,
    current_code: &[u8],
    candidate: &Candidate,
    policy: &Policy,
) -> Result<TxReport> {
    let members = touched_members(fleet, replay);
    let (current, end) = run_replay(fork, fleet, replay, &members, current_code, None)?;
    let differs = chain_differences(replay, &current, &end);
    let (cand, _) = run_replay(fork, fleet, replay, &members, current_code, Some(candidate))?;
    let call = Call {
        function: replay.function.clone(),
        args: replay.args.clone(),
    };
    let label = format!("tx {}", &replay.hash[..12]);
    let mut findings = compare(&call, &current, &cand, policy);
    for f in &mut findings {
        f.call = label.clone();
    }
    let verdict = findings
        .iter()
        .map(|f| f.severity)
        .max()
        .unwrap_or(Severity::Info);
    Ok(TxReport {
        hash: replay.hash.clone(),
        ledger: replay.ledger,
        contract: replay.contract.to_string(),
        function: replay.function.clone(),
        args: replay.args.iter().map(show).collect(),
        members: members.iter().map(|m| m.address.clone()).collect(),
        reproduced: differs.is_empty(),
        differs_from_chain: differs,
        verdict,
        findings,
        current,
        candidate: cand,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scval::arg_from_json;
    use serde_json::json;
    use stellar_xdr::{ContractDataDurability, LedgerKeyContractData};

    fn val(v: serde_json::Value) -> ScVal {
        arg_from_json(&v).unwrap()
    }

    /// A successful call that returned `result` and stored `value` under `key`.
    fn observed(result: ScVal, key: ScVal, value: ScVal) -> Observation {
        let name = format!("Persistent:{}", show(&key));
        let key = LedgerKey::ContractData(LedgerKeyContractData {
            contract: ScAddress::Contract(stellar_xdr::ContractId(Hash([1; 32]))),
            key,
            durability: ContractDataDurability::Persistent,
        });
        let writes = BTreeMap::from([(
            key,
            Write {
                name,
                text: show(&value),
                value: Some(value),
            },
        )]);
        Observation {
            outcome: Ok(show(&result)),
            signers: BTreeSet::new(),
            events: vec![],
            writes: writes_text(&writes),
            archived_reads: vec![],
            touched: BTreeMap::new(),
            reads: vec![],
            cost: None,
            exact: Exact {
                result: Some(result),
                events: vec![],
                writes,
            },
        }
    }

    fn findings(cur: &Observation, cand: &Observation) -> std::vec::Vec<Finding> {
        let call = Call {
            function: "f".into(),
            args: vec![],
        };
        let policy = Policy {
            allow_changed: BTreeSet::new(),
            verify: false,
        };
        compare(&call, cur, cand, &policy)
    }

    #[test]
    fn a_value_that_changes_only_its_type_blocks() {
        let base = || {
            (
                val(json!({"i128": 7})),
                val(json!({"u32": 0})),
                val(json!({"i128": 100})),
            )
        };
        let (result, key, value) = base();
        let cur = observed(result, key, value);
        assert!(findings(&cur, &cur.clone()).is_empty());

        let (_, key, value) = base();
        let f = findings(&cur, &observed(val(json!({"u128": 7})), key, value));
        assert_eq!(f.len(), 1, "{f:#?}");
        assert_eq!(f[0].severity, Severity::Block);
        assert_eq!((&*f[0].before, &*f[0].after), ("7 (i128)", "7 (u128)"));

        let (result, key, _) = base();
        let f = findings(&cur, &observed(result, key, val(json!({"u128": 100}))));
        assert_eq!(f.len(), 1, "{f:#?}");
        assert_eq!(f[0].severity, Severity::Block);
        assert_eq!((&*f[0].before, &*f[0].after), ("100 (i128)", "100 (u128)"));
    }

    #[test]
    fn a_key_that_changes_only_its_type_blocks() {
        let at = |key| observed(ScVal::Void, key, val(json!({"i128": 100})));
        let f = findings(&at(val(json!({"u32": 0}))), &at(val(json!({"u64": 0}))));
        assert_eq!(f.len(), 2, "{f:#?}");
        assert!(f.iter().all(|f| f.severity == Severity::Block));
    }
}
