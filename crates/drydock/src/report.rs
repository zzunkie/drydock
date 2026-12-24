//! The rehearsal report: JSON for machines and approvals, text for people.

use crate::fleet::{self, Fleet};
use crate::rehearse::{Finding, MemberReport, Observation, Severity, TxReport, Verified};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Serialize)]
pub struct Report {
    pub drydock_version: &'static str,
    pub network_passphrase: String,
    pub ledger: u32,
    pub state_source: String,
    pub fleet: Fleet,
    pub current_wasm: String,
    pub candidate_wasm: String,
    /// True when the contractspecv0 sections are byte-for-byte equal: a spec diff sees nothing.
    pub spec_identical: bool,
    pub interface: Vec<Finding>,
    /// Entries the fleet depends on that are close to being archived.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lifetime: Vec<Finding>,
    pub calls: Vec<String>,
    pub members: Vec<MemberReport>,
    /// Transactions that were asked for and could not be replayed, or show nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub traffic: Vec<Finding>,
    /// The fleet's recent transactions, each replayed at its own ledger.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transactions: Vec<TxReport>,
    pub verdict: Severity,
}

impl Report {
    pub fn finish(mut self) -> Self {
        self.verdict = self
            .interface
            .iter()
            .chain(self.lifetime.iter())
            .chain(self.traffic.iter())
            .map(|f| f.severity)
            .chain(self.members.iter().map(|m| m.verdict))
            .chain(self.transactions.iter().map(|t| t.verdict))
            .max()
            .unwrap_or(Severity::Info);
        self
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("report serializes")
    }

    /// SHA-256 of the JSON report. This is what a checker approves on chain.
    pub fn hash(&self) -> [u8; 32] {
        Sha256::digest(self.to_json()).into()
    }
}

/// The arguments of the fleet manager's `approve`, taken from a report file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub manager: String,
    pub tag: String,
    pub from: String,
    pub to: String,
    /// SHA-256 of the report file.
    pub report: String,
    /// Hash of the members the report rehearsed from the manager's list. The manager refuses
    /// the approval unless it equals the hash of its list.
    pub fleet: String,
    /// How many members that is.
    pub members: usize,
    pub verdict: String,
}

/// What a checker would sign for the report in `bytes`. Refuses a blocked report and one that
/// does not cover a fleet manager's member list.
pub fn approval_request(bytes: &[u8]) -> Result<ApprovalRequest> {
    let r: serde_json::Value = serde_json::from_slice(bytes).context("parse the report")?;
    let field = |path: &str| -> Result<String> {
        r.pointer(path)
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| anyhow!("report has no {path}"))
    };
    let verdict = field("/verdict")?;
    if verdict == "block" {
        bail!("the report blocks this upgrade; nothing to approve");
    }
    let manager = field("/fleet/tag/owner")?;
    let tag = field("/fleet/tag/tag")?;
    let members = r
        .pointer("/fleet/on_manager_list")
        .and_then(|v| v.as_u64())
        .filter(|n| *n > 0)
        .ok_or_else(|| {
            anyhow!("the report does not cover the fleet manager's member list; run drydock check again with --manager and --tag")
        })? as usize;
    // Hash the members that have results, not the list the report says it started from.
    let rehearsed = r
        .pointer("/members")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .take(members)
        .map(|m| {
            m.get("address")
                .and_then(|a| a.as_str())
                .map(str::to_string)
                .ok_or_else(|| anyhow!("a member in the report has no address"))
        })
        .collect::<Result<Vec<_>>>()?;
    if rehearsed.len() != members {
        bail!(
            "the report has results for {} of the {members} members on the manager's list",
            rehearsed.len()
        );
    }
    Ok(ApprovalRequest {
        manager,
        tag,
        from: field("/current_wasm")?,
        to: field("/candidate_wasm")?,
        report: hex::encode(Sha256::digest(bytes)),
        fleet: hex::encode(fleet::list_hash(&rehearsed)?),
        members,
        verdict,
    })
}

fn short(s: &str) -> String {
    if s.len() > 14 {
        format!("{}…{}", &s[..6], &s[s.len() - 4..])
    } else {
        s.to_string()
    }
}

fn verdict_word(s: Severity) -> &'static str {
    match s {
        Severity::Info => "PASS",
        Severity::Warn => "WARN",
        Severity::Block => "BLOCK",
    }
}

/// What to say about a member without findings.
fn matched_text(m: &MemberReport) -> &'static str {
    if m.calls.is_empty() {
        "no calls were made; see the replayed transactions"
    } else {
        "every call matched"
    }
}

pub fn render_text(r: &Report) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    line(format!(
        "Drydock {} · {} · ledger {}",
        r.drydock_version, r.network_passphrase, r.ledger
    ));
    line(format!("State: {}", r.state_source));
    if let Some(t) = &r.fleet.tag {
        line(format!("Tag {:?} owned by {}", t.tag, t.owner));
    }
    line(format!("Current  {}", r.current_wasm));
    line(format!("Candidate {}", r.candidate_wasm));
    line(format!(
        "Members: {} ({})",
        r.fleet.members.len(),
        r.fleet.membership
    ));
    line(format!(
        "Interface: {}",
        if r.spec_identical {
            "contract specs are identical, so a spec diff reports no change".to_string()
        } else {
            format!("{} difference(s)", r.interface.len())
        }
    ));
    for f in &r.lifetime {
        line(format!(
            "Lifetime: {} {}: {}",
            verdict_word(f.severity),
            f.call,
            f.what
        ));
    }
    for f in &r.interface {
        line(format!(
            "  {:5} {} {}: {} -> {}",
            verdict_word(f.severity),
            f.call,
            f.what,
            f.before,
            f.after
        ));
    }
    line(format!("Calls: {}", r.calls.join(", ")));
    if let Some(v) = fidelity(r) {
        line(fidelity_text(&v, ""));
    }
    if let Some(c) = cost_change(r) {
        line(cost_text(&c, "calls"));
    }
    if !r.transactions.is_empty() {
        line(replay_text(r));
        if let Some(c) = tx_cost_change(r) {
            line(cost_text(&c, "replayed transactions"));
        }
    }
    for f in &r.traffic {
        line(format!(
            "Transactions: {} {}",
            verdict_word(f.severity),
            f.what
        ));
    }
    line(String::new());
    for m in &r.members {
        line(format!(
            "{}  {}",
            short(&m.address),
            verdict_word(m.verdict)
        ));
        if m.findings.is_empty() {
            line(format!("  {}", matched_text(m)));
        }
        for f in &m.findings {
            line(format!(
                "  {:5} {:<18} {}: {} -> {}",
                verdict_word(f.severity),
                f.call,
                f.what,
                f.before,
                f.after
            ));
            if let Some(note) = &f.note {
                line(format!("{:27}{note}", ""));
            }
        }
    }
    let shown: Vec<&TxReport> = r
        .transactions
        .iter()
        .filter(|t| t.verdict != Severity::Info || !t.reproduced)
        .collect();
    if !shown.is_empty() {
        line(String::new());
    }
    for t in shown.iter().take(TX_SHOWN) {
        line(format!(
            "tx {}  {}  {} {}, ledger {}",
            short(&t.hash),
            verdict_word(t.verdict),
            short(&t.contract),
            t.function,
            t.ledger
        ));
        if !t.reproduced {
            line(format!(
                "  the current code differs from the chain: {}",
                t.differs_from_chain.join("; ")
            ));
        }
        for f in &t.findings {
            line(format!(
                "  {:5} {}: {} -> {}",
                verdict_word(f.severity),
                f.what,
                f.before,
                f.after
            ));
            if let Some(note) = &f.note {
                line(format!("{:8}{note}", ""));
            }
        }
    }
    if shown.len() > TX_SHOWN {
        line(format!(
            "{} more transactions in the report",
            shown.len() - TX_SHOWN
        ));
    }
    line(String::new());
    line(format!(
        "Verdict: {} ({})",
        verdict_word(r.verdict),
        tally(r)
    ));
    out
}

/// Transactions listed in the text and Markdown summaries; the rest are in the report.
const TX_SHOWN: usize = 20;

/// "1 of 3 members blocked", plus the replayed transactions when there are any.
fn tally(r: &Report) -> String {
    let blocked = r
        .members
        .iter()
        .filter(|m| m.verdict == Severity::Block)
        .count();
    let mut s = format!("{} of {} members blocked", blocked, r.members.len());
    if !r.transactions.is_empty() {
        let tx_blocked = r
            .transactions
            .iter()
            .filter(|t| t.verdict == Severity::Block)
            .count();
        s += &format!(
            ", {} of {} replayed transactions blocked",
            tx_blocked,
            r.transactions.len()
        );
    }
    s
}

/// One sentence on the replayed transactions.
fn replay_text(r: &Report) -> String {
    let n = r.transactions.len();
    let reproduced = r.transactions.iter().filter(|t| t.reproduced).count();
    format!(
        "Transactions: {n} transaction(s) from the fleet's traffic, each replayed at its own ledger with the entries it changed restored; on the current code {reproduced} of {n} give the result, events and ledger entries the chain recorded"
    )
}

/// The fidelity check summed over all members, when the check was run with verification.
pub fn fidelity(r: &Report) -> Option<Verified> {
    let v: Vec<_> = r.members.iter().filter_map(|m| m.verified).collect();
    if v.is_empty() {
        return None;
    }
    Some(Verified {
        calls: v.iter().map(|x| x.calls).sum(),
        matched: v.iter().map(|x| x.matched).sum(),
        moved: v.iter().map(|x| x.moved).sum(),
    })
}

/// How the candidate's metered cost compares with the current code over every call that
/// succeeded on both: the range of instruction changes and of estimated fee changes.
pub struct CostChange {
    pub calls: usize,
    pub min_pct: f64,
    pub max_pct: f64,
    pub min_fee: i64,
    pub max_fee: i64,
}

pub fn cost_change(r: &Report) -> Option<CostChange> {
    cost_change_of(
        r.members
            .iter()
            .flat_map(|m| m.calls.iter())
            .map(|c| (&c.current, &c.candidate)),
    )
}

/// The same over the replayed transactions.
pub fn tx_cost_change(r: &Report) -> Option<CostChange> {
    cost_change_of(r.transactions.iter().map(|t| (&t.current, &t.candidate)))
}

fn cost_change_of<'a>(
    pairs: impl Iterator<Item = (&'a Observation, &'a Observation)>,
) -> Option<CostChange> {
    let mut out: Option<CostChange> = None;
    for (cur, cand) in pairs {
        let (Some(a), Some(b)) = (cur.cost, cand.cost) else {
            continue;
        };
        if a.instructions <= 0 || cur.outcome.is_err() || cand.outcome.is_err() {
            continue;
        }
        let pct = (b.instructions - a.instructions) as f64 * 100.0 / a.instructions as f64;
        let fee = b.fee - a.fee;
        let o = out.get_or_insert(CostChange {
            calls: 0,
            min_pct: pct,
            max_pct: pct,
            min_fee: fee,
            max_fee: fee,
        });
        o.calls += 1;
        o.min_pct = o.min_pct.min(pct);
        o.max_pct = o.max_pct.max(pct);
        o.min_fee = o.min_fee.min(fee);
        o.max_fee = o.max_fee.max(fee);
    }
    out
}

/// The cost line, over `what` ("calls" or "replayed transactions").
fn cost_text(c: &CostChange, what: &str) -> String {
    if c.min_pct == 0.0 && c.max_pct == 0.0 && c.min_fee == 0 && c.max_fee == 0 {
        return format!(
            "Cost: over {} {what} that succeed on both, the candidate needs the same CPU instructions and estimated fees",
            c.calls
        );
    }
    let pct = |p: f64| match format!("{p:+.1}%").as_str() {
        "+0.0%" | "-0.0%" => "0.0%".to_string(),
        s => s.to_string(),
    };
    let fee = |f: i64| {
        if f == 0 {
            "0".to_string()
        } else {
            format!("{f:+}")
        }
    };
    let range = |a: String, b: String| if a == b { a } else { format!("{a} to {b}") };
    format!(
        "Cost: over {} {what} that succeed on both, the candidate's CPU instructions change by {} each and its estimated fee without rent by {} stroops",
        c.calls,
        range(pct(c.min_pct), pct(c.max_pct)),
        range(fee(c.min_fee), fee(c.max_fee)),
    )
}

/// One sentence on the fidelity check, with `code` wrapping the RPC method name.
fn fidelity_text(v: &Verified, code: &str) -> String {
    let mut s = format!(
        "Fidelity: {} of {} calls on the current code match the network's own {code}simulateTransaction{code}",
        v.matched, v.calls
    );
    if v.moved > 0 {
        s += &format!(
            "; {} more read entries that changed on the network after the fork",
            v.moved
        );
    }
    let other = v.calls - v.matched - v.moved;
    if other > 0 {
        s += &format!("; {other} disagree, see the warnings");
    }
    s
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// GitHub-flavoured Markdown, for a job summary or a pull request comment.
pub fn render_markdown(r: &Report) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "### Drydock: {} ({})\n",
        verdict_word(r.verdict),
        tally(r)
    );
    let _ = writeln!(
        s,
        "Candidate `{}` rehearsed against `{}` on {} member(s). State {}.",
        &r.candidate_wasm[..16],
        &r.current_wasm[..16],
        r.members.len(),
        r.state_source
    );
    if let Some(t) = &r.fleet.tag {
        let _ = writeln!(s, "Tag `{}` owned by `{}`.", t.tag, t.owner);
    }
    if r.spec_identical {
        let _ = writeln!(
            s,
            "The two contract specs are identical, so a spec diff would report no change."
        );
    }
    let _ = writeln!(s, "Calls: `{}`", r.calls.join("`, `"));
    if let Some(v) = fidelity(r) {
        let _ = writeln!(s, "{}.", fidelity_text(&v, "`"));
    }
    if let Some(c) = cost_change(r) {
        let _ = writeln!(s, "{}.", cost_text(&c, "calls"));
    }
    if !r.transactions.is_empty() {
        let _ = writeln!(s, "{}.", replay_text(r));
        if let Some(c) = tx_cost_change(r) {
            let _ = writeln!(s, "{}.", cost_text(&c, "replayed transactions"));
        }
    }
    let _ = writeln!(s);
    for f in r.lifetime.iter().chain(&r.interface).chain(&r.traffic) {
        let _ = writeln!(
            s,
            "- **{}** `{}`: {}",
            verdict_word(f.severity),
            f.call,
            cell(&f.what)
        );
    }
    let _ = writeln!(s, "\n| Member | Verdict | Findings |\n|---|---|---|");
    for m in &r.members {
        let shown: Vec<&Finding> = m
            .findings
            .iter()
            .filter(|f| f.severity != Severity::Info)
            .collect();
        let _ = writeln!(
            s,
            "| `{}` | {} | {} |",
            short(&m.address),
            verdict_word(m.verdict),
            if shown.is_empty() {
                matched_text(m).to_string()
            } else {
                shown.len().to_string()
            }
        );
    }
    for m in r.members.iter().filter(|m| m.verdict != Severity::Info) {
        let _ = writeln!(
            s,
            "\n<details><summary><code>{}</code> {}</summary>\n\n| | Call | Finding | Current code | Candidate |\n|---|---|---|---|---|",
            m.address,
            verdict_word(m.verdict)
        );
        for f in m.findings.iter().filter(|f| f.severity != Severity::Info) {
            let what = match &f.note {
                Some(n) => format!("{}. {}", f.what, n),
                None => f.what.clone(),
            };
            let _ = writeln!(
                s,
                "| {} | `{}` | {} | `{}` | `{}` |",
                verdict_word(f.severity),
                cell(&f.call),
                cell(&what),
                cell(&f.before),
                cell(&f.after)
            );
        }
        let _ = writeln!(s, "\n</details>");
    }
    let shown: Vec<&TxReport> = r
        .transactions
        .iter()
        .filter(|t| t.verdict != Severity::Info || !t.reproduced)
        .collect();
    if !shown.is_empty() {
        let _ = writeln!(
            s,
            "\n| Transaction | Ledger | Call | Verdict | Findings |\n|---|---|---|---|---|"
        );
    }
    for t in shown.iter().take(TX_SHOWN) {
        let mut what: Vec<String> = t
            .findings
            .iter()
            .filter(|f| f.severity != Severity::Info)
            .map(|f| cell(&format!("{}: `{}` -> `{}`", f.what, f.before, f.after)))
            .collect();
        if !t.reproduced {
            what.insert(
                0,
                cell(&format!(
                    "current code differs from the chain: {}",
                    t.differs_from_chain.join("; ")
                )),
            );
        }
        let _ = writeln!(
            s,
            "| `{}` | {} | `{}` {} | {} | {} |",
            short(&t.hash),
            t.ledger,
            short(&t.contract),
            t.function,
            verdict_word(t.verdict),
            what.join("<br>")
        );
    }
    if shown.len() > TX_SHOWN {
        let _ = writeln!(
            s,
            "\n{} more transactions in the report.",
            shown.len() - TX_SHOWN
        );
    }
    s
}
