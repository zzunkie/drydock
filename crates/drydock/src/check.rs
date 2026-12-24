//! A whole check: resolve the fleet, compare interfaces, rehearse every member, report.

use crate::fleet::{self, Executable, Fleet};
use crate::history::Replay;
use crate::rehearse::{self, Candidate, Finding, MemberReport, Policy, Severity, TxReport};
use crate::report::Report;
use crate::scenarios::Scenarios;
use crate::source::Fork;
use crate::spec;
use anyhow::{anyhow, bail, Result};
use std::collections::BTreeSet;
use std::rc::Rc;
use stellar_xdr::{LedgerEntryData, LedgerKey};

pub struct CheckInput<'a> {
    /// Compare each call on the current code with the network's simulateTransaction.
    pub verify: bool,
    pub manager: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub members: &'a [String],
    pub candidate: &'a Candidate,
    pub scenarios: &'a Scenarios,
    pub allow_change: &'a [String],
    /// Also replay up to this many of the fleet's latest transactions (0: none).
    pub replay: usize,
    /// How many ledgers back to look for them.
    pub replay_window: u32,
    /// Transactions to replay, by hash, as well.
    pub txs: &'a [String],
}

/// Entries closer than this to being archived get a warning: about seven days of ledgers.
const LIFETIME_WARN_LEDGERS: u32 = 120_960;

pub fn code_of(fork: &Fork, hash: [u8; 32]) -> Result<Vec<u8>> {
    let (entry, _) = fork
        .get(&fleet::code_key(hash))
        .map_err(|e| anyhow!(e))?
        .ok_or_else(|| anyhow!("Wasm {} is not on the ledger", hex::encode(hash)))?;
    match entry.data {
        LedgerEntryData::ContractCode(c) => Ok(c.code.to_vec()),
        _ => bail!("code entry is not contract code"),
    }
}

/// The code the fleet runs today: the tag's hash, or the first member's own Wasm.
pub fn current_hash(f: &Fleet) -> Result<[u8; 32]> {
    if let Some(t) = &f.tag {
        return Ok(t.hash_bytes);
    }
    for m in &f.members {
        if let Executable::Wasm { hash } = &m.executable {
            let mut out = [0u8; 32];
            hex::decode_to_slice(hash, &mut out)?;
            return Ok(out);
        }
    }
    bail!("none of the members runs plain Wasm, and no tag was given")
}

/// Warnings for the entries every member depends on: the tag, the code it names and
/// each member's instance. Archived entries have to be restored before members run.
fn lifetime(fork: &Fork, fleet: &Fleet, current: [u8; 32]) -> Vec<Finding> {
    let now = fork.ledger.sequence_number;
    let mut out = Vec::new();
    let mut check = |subject: String, what: &str, live_until: Option<u32>| {
        let Some(until) = live_until else { return };
        if until >= now.saturating_add(LIFETIME_WARN_LEDGERS) {
            return;
        }
        let days = u64::from(until.saturating_sub(now)) * 5 / 86_400;
        let what = if until < now {
            format!("{what} is already archived; the network restores it, for a fee, in the first transaction that uses it")
        } else {
            format!("{what} is archived after ledger {until}, about {days} day(s) from now; extend it before then")
        };
        out.push(Finding {
            severity: Severity::Warn,
            call: subject,
            what,
            before: until.to_string(),
            after: "-".into(),
            note: None,
        });
    };
    if let Some(t) = &fleet.tag {
        check(
            format!("tag {:?}", t.tag),
            "the executable tag entry",
            t.live_until,
        );
    }
    let code_ttl = fork
        .get(&fleet::code_key(current))
        .ok()
        .flatten()
        .and_then(|(_, l)| l);
    check(
        format!("Wasm {}", &hex::encode(current)[..8]),
        "the current Wasm code",
        code_ttl,
    );
    for m in &fleet.members {
        check(
            m.address.clone(),
            "the member's instance",
            m.instance_live_until,
        );
    }
    out
}

/// Warn about every member nothing was compared on: no call succeeded on its current code,
/// and no replayed transaction that touched it did. Returns how many members have evidence.
fn flag_unrehearsed(members: &mut [MemberReport], transactions: &[TxReport]) -> usize {
    let mut rehearsed = 0;
    for m in members {
        let by_call = m.calls.iter().any(|c| c.current.outcome.is_ok());
        let by_tx = transactions
            .iter()
            .any(|t| t.current.outcome.is_ok() && t.members.contains(&m.address));
        if by_call || by_tx {
            rehearsed += 1;
        } else if m.verdict != Severity::Block {
            m.findings.push(Finding {
                severity: Severity::Warn,
                call: "-".into(),
                what: "nothing was compared on this member: no call succeeded on its current code and no replayed transaction touched it".into(),
                before: "-".into(),
                after: "-".into(),
                note: None,
            });
            m.verdict = Severity::Warn;
        }
    }
    rehearsed
}

pub fn run(fork: &Rc<Fork>, input: &CheckInput, state_source: String) -> Result<Report> {
    let fleet = fleet::resolve(fork, input.manager, input.tag, input.members)?;
    let current = current_hash(&fleet)?;
    let current_iface = spec::read(&code_of(fork, current)?)?;
    let candidate_iface = spec::read(&input.candidate.wasm)?;

    let mut calls = Vec::new();
    if input.scenarios.include_getters {
        calls.extend(spec::default_calls(&current_iface, &candidate_iface));
    }
    calls.extend(input.scenarios.calls()?);
    let mut allow: BTreeSet<String> = input.scenarios.allow_changed.iter().cloned().collect();
    allow.extend(input.allow_change.iter().cloned());
    let policy = Policy {
        allow_changed: allow,
        verify: input.verify,
    };

    let mut members = Vec::new();
    let total = fleet.members.len();
    for (i, m) in fleet.members.iter().enumerate() {
        let report = rehearse::rehearse_member(fork, &fleet, m, &calls, input.candidate, &policy)?;
        // A large fleet takes minutes against a public RPC; say where the check is.
        eprintln!(
            "[{}/{total}] {} {}",
            i + 1,
            m.address,
            match report.verdict {
                Severity::Info => "pass",
                Severity::Warn => "warn",
                Severity::Block => "block",
            }
        );
        members.push(report);
    }

    let mut transactions = Vec::new();
    let mut traffic = Vec::new();
    if input.replay > 0 || !input.txs.is_empty() {
        let mut warn = |what: String| {
            traffic.push(Finding {
                severity: Severity::Warn,
                call: "transactions".into(),
                what,
                before: "-".into(),
                after: "-".into(),
                note: None,
            })
        };
        let mut fetched = fork.transactions(input.txs)?;
        let missing: Vec<&String> = input
            .txs
            .iter()
            .filter(|h| !fetched.iter().any(|t| &t.hash == *h))
            .collect();
        if let Some(first) = missing.first() {
            warn(format!(
                "{} of {} requested transaction(s) were not replayed, because the state source no longer has them or they failed; the first is {first}",
                missing.len(),
                input.txs.len()
            ));
        }
        if input.replay > 0 {
            let addresses: Vec<String> = fleet.members.iter().map(|m| m.address.clone()).collect();
            for t in fork.recent_transactions(&addresses, input.replay_window, input.replay)? {
                if !fetched.iter().any(|f| f.hash == t.hash) {
                    fetched.push(t);
                }
            }
        }
        fetched.sort_by_key(|t| t.ledger);
        let replays: Vec<Replay> = fetched
            .iter()
            .filter_map(|t| Replay::decode(t).transpose())
            .collect::<Result<_>>()?;
        let skipped = input
            .txs
            .iter()
            .filter(|h| fetched.iter().any(|t| &t.hash == *h))
            .filter(|h| !replays.iter().any(|r| &r.hash == *h))
            .count();
        if skipped > 0 {
            warn(format!(
                "{skipped} requested transaction(s) were not replayed, because they are not a single contract call"
            ));
        }
        if input.replay > 0 && replays.is_empty() {
            warn("no transaction of the fleet was found to replay".into());
        }
        // One batch for every entry the transactions declared, instead of one request each.
        let keys: BTreeSet<LedgerKey> = replays
            .iter()
            .flat_map(|r| r.footprint.iter().cloned())
            .collect();
        fork.prefetch(&keys.into_iter().collect::<Vec<_>>())?;
        let current_code = code_of(fork, current)?;
        for (i, r) in replays.iter().enumerate() {
            let t = rehearse::replay_transaction(
                fork,
                &fleet,
                r,
                &current_code,
                input.candidate,
                &policy,
            )?;
            eprintln!(
                "[tx {}/{}] {} {}{}",
                i + 1,
                replays.len(),
                &t.hash[..12],
                match t.verdict {
                    Severity::Info => "pass",
                    Severity::Warn => "warn",
                    Severity::Block => "block",
                },
                if t.reproduced {
                    ""
                } else {
                    " (differs from the chain)"
                }
            );
            transactions.push(t);
        }
        let outside = transactions
            .iter()
            .filter(|t: &&TxReport| t.members.is_empty())
            .count();
        if outside > 0 {
            warn(format!(
                "{outside} replayed transaction(s) touch no member, so the candidate never ran in them"
            ));
        }
    }

    let errors = fork.rpc_errors();
    if !errors.is_empty() {
        bail!(
            "RPC failed during the rehearsal, results would be incomplete: {}",
            errors[0]
        );
    }
    let rehearsed = flag_unrehearsed(&mut members, &transactions);
    let report = Report {
        drydock_version: env!("CARGO_PKG_VERSION"),
        network_passphrase: fork.ledger.network_passphrase.clone(),
        ledger: fork.ledger.sequence_number,
        state_source,
        current_wasm: hex::encode(current),
        candidate_wasm: hex::encode(input.candidate.hash),
        spec_identical: current_iface.raw == candidate_iface.raw,
        interface: spec::compare(&current_iface, &candidate_iface),
        lifetime: lifetime(fork, &fleet, current),
        calls: calls.iter().map(|c| c.label()).collect(),
        members,
        traffic,
        transactions,
        fleet,
        verdict: Severity::Info,
    }
    .finish();
    if rehearsed == 0 && report.verdict != Severity::Block {
        let failure = report
            .members
            .iter()
            .flat_map(|m| &m.calls)
            .find_map(|c| {
                let e = c.current.outcome.as_ref().err()?;
                Some(format!(" ({} fails on the current code: {e})", c.call))
            })
            .unwrap_or_default();
        bail!(
            "nothing was compared on any member{failure}; add calls that succeed today to a --scenarios file, or replay transactions with --replay or --tx"
        );
    }
    Ok(report)
}
