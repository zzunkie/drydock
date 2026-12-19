//! The rehearsal report: JSON for machines and approvals, text for people.

use crate::fleet::Fleet;
use crate::rehearse::{Finding, MemberReport, Severity};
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
    pub verdict: Severity,
}

impl Report {
    pub fn finish(mut self) -> Self {
        self.verdict = self
            .interface
            .iter()
            .chain(self.lifetime.iter())
            .map(|f| f.severity)
            .chain(self.members.iter().map(|m| m.verdict))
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
    if let Some((calls, matched)) = fidelity(r) {
        line(format!(
            "Fidelity: {matched} of {calls} calls on the current code match the network's own simulateTransaction"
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
            line("  every call matched".to_string());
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
    line(String::new());
    let blocked = r
        .members
        .iter()
        .filter(|m| m.verdict == Severity::Block)
        .count();
    line(format!(
        "Verdict: {} ({} of {} members blocked)",
        verdict_word(r.verdict),
        blocked,
        r.members.len()
    ));
    out
}

/// (calls, matched) over all members, when the check was run with verification.
pub fn fidelity(r: &Report) -> Option<(usize, usize)> {
    let v: Vec<_> = r.members.iter().filter_map(|m| m.verified).collect();
    if v.is_empty() {
        return None;
    }
    Some((
        v.iter().map(|x| x.calls).sum(),
        v.iter().map(|x| x.matched).sum(),
    ))
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// GitHub-flavoured Markdown, for a job summary or a pull request comment.
pub fn render_markdown(r: &Report) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let blocked = r
        .members
        .iter()
        .filter(|m| m.verdict == Severity::Block)
        .count();
    let _ = writeln!(
        s,
        "### Drydock: {} ({} of {} members blocked)\n",
        verdict_word(r.verdict),
        blocked,
        r.members.len()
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
    if let Some((calls, matched)) = fidelity(r) {
        let _ = writeln!(
            s,
            "Fidelity: {matched} of {calls} calls on the current code match the network's own `simulateTransaction`."
        );
    }
    let _ = writeln!(s);
    for f in r.lifetime.iter().chain(r.interface.iter()) {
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
                "every call matched".to_string()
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
    s
}
