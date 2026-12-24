//! drydock: rehearse a Soroban upgrade against the live state of every contract that
//! will run it, before the upgrade happens.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use drydock::check::{self, CheckInput};
use drydock::rehearse::{Candidate, Severity};
use drydock::report;
use drydock::scenarios::Scenarios;
use drydock::source::Fork;
use drydock::{fleet, rpc};
use std::path::PathBuf;
use std::rc::Rc;

const TESTNET_RPC: &str = "https://soroban-testnet.stellar.org";

#[derive(Parser)]
#[command(
    version,
    about = "Rehearse a Soroban upgrade against live contract state before it ships"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Args)]
struct Target {
    /// Stellar RPC endpoint to fork state from.
    #[arg(long, default_value = TESTNET_RPC, env = "DRYDOCK_RPC")]
    rpc: String,
    /// Replay a fork saved by an earlier run (or a `stellar snapshot create` file)
    /// instead of reading RPC.
    #[arg(long)]
    offline: Option<PathBuf>,
    /// Contract that owns the CAP-85 executable tag (the fleet manager).
    #[arg(long, requires = "tag")]
    manager: Option<String>,
    /// Executable tag the fleet follows.
    #[arg(long, requires = "manager")]
    tag: Option<String>,
    /// Contract to rehearse. Repeat for several. With --manager, these are added to the
    /// manager's member list; they never replace it.
    #[arg(long = "member")]
    members: Vec<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Rehearse a candidate Wasm against every member and say whether to ship it.
    Check {
        #[command(flatten)]
        target: Target,
        /// The Wasm you plan to publish.
        #[arg(long)]
        candidate: PathBuf,
        /// Scenario file with calls to make and allowed changes.
        #[arg(long)]
        scenarios: Option<PathBuf>,
        /// Function whose result may change (for example `version`). Repeatable.
        #[arg(long = "allow-change")]
        allow_change: Vec<String>,
        /// Where to write the JSON report.
        #[arg(long, default_value = "drydock-report.json")]
        report: PathBuf,
        /// Where to save the forked state for offline replay.
        #[arg(long, default_value = ".drydock/fork.json")]
        save_fork: PathBuf,
        /// Append a Markdown summary to this file (for example `$GITHUB_STEP_SUMMARY`).
        #[arg(long)]
        summary: Option<PathBuf>,
        /// Also run every call on the current code through the RPC's simulateTransaction
        /// and check that the fork gives the same result. Needs a live fork.
        #[arg(long, conflicts_with = "offline")]
        verify: bool,
        /// Also replay up to this many of the fleet's latest successful transactions, found
        /// through the events its members emitted. Each runs at its own ledger, with the
        /// entries it changed restored from its metadata, once on the current code and once
        /// with the members it touched on the candidate. Offline, the transactions saved with
        /// the fork are used.
        #[arg(long, default_value_t = 0)]
        replay: usize,
        /// How many ledgers back to look for transactions to replay (17280 is about a day).
        #[arg(long, default_value_t = 17_280)]
        replay_window: u32,
        /// Also replay this transaction, by hash, the same way. Repeat for several.
        #[arg(long = "tx")]
        txs: Vec<String>,
    },
    /// Show the fleet: tag, current code, members and what each one runs.
    Fleet {
        #[command(flatten)]
        target: Target,
    },
    /// Sign a passing report's approval on the fleet manager with the checker key.
    /// Refuses blocked reports and reports that left out a member on the manager's list.
    /// Signing goes through Stellar CLI, so keys stay in its keystore.
    Approve {
        /// Report written by `drydock check`.
        #[arg(long, default_value = "drydock-report.json")]
        report: PathBuf,
        /// Stellar CLI identity of the checker.
        #[arg(long)]
        source: String,
        /// Stellar CLI network name.
        #[arg(long, default_value = "testnet")]
        network: String,
        /// Ledgers the approval stays valid (at most 17280, about a day).
        #[arg(long, default_value_t = 720)]
        valid_for: u32,
        /// Extra arguments passed to `stellar` before `--`, for example `--config-dir .stellar`.
        #[arg(last = true)]
        stellar_args: Vec<String>,
    },
}

fn approve(
    report: &PathBuf,
    source: &str,
    network: &str,
    valid_for: u32,
    stellar_args: &[String],
) -> Result<i32> {
    let bytes = std::fs::read(report).with_context(|| format!("read {}", report.display()))?;
    let a = report::approval_request(&bytes)?;
    println!(
        "Approving {:?} on {}: {} -> {}",
        a.tag, a.manager, a.from, a.to
    );
    println!(
        "Report sha256 {}, {} member(s), verdict {}, valid for {valid_for} ledgers",
        a.report, a.members, a.verdict
    );
    let status = std::process::Command::new("stellar")
        .args([
            "contract",
            "invoke",
            "--id",
            &a.manager,
            "--source",
            source,
            "--network",
            network,
        ])
        .args(stellar_args)
        .args([
            "--", "approve", "--tag", &a.tag, "--from", &a.from, "--to", &a.to,
        ])
        .args(["--report", &a.report, "--fleet", &a.fleet])
        .args(["--valid_for_ledgers", &valid_for.to_string()])
        .status()
        .context("run stellar (is Stellar CLI installed?)")?;
    Ok(if status.success() { 0 } else { 2 })
}

fn open_fork(t: &Target) -> Result<(Fork, String)> {
    match &t.offline {
        Some(path) => Ok((
            Fork::offline(path)?,
            format!("replayed offline from {}", path.display()),
        )),
        None => {
            let fork = Fork::live(rpc::Rpc::new(&t.rpc))?;
            let source = format!(
                "forked from {} at ledger {}",
                t.rpc, fork.ledger.sequence_number
            );
            Ok((fork, source))
        }
    }
}

fn run() -> Result<i32> {
    match Cli::parse().command {
        Command::Approve {
            report,
            source,
            network,
            valid_for,
            stellar_args,
        } => approve(&report, &source, &network, valid_for, &stellar_args),
        Command::Fleet { target } => {
            let (fork, _) = open_fork(&target)?;
            let fleet = fleet::resolve(
                &fork,
                target.manager.as_deref(),
                target.tag.as_deref(),
                &target.members,
            )?;
            println!("{}", serde_json::to_string_pretty(&fleet)?);
            Ok(0)
        }
        Command::Check {
            target,
            candidate,
            scenarios,
            allow_change,
            report,
            save_fork,
            summary,
            verify,
            replay,
            replay_window,
            txs,
        } => {
            let (fork, state_source) = open_fork(&target)?;
            let fork = Rc::new(fork);
            let candidate = Candidate::new(
                std::fs::read(&candidate)
                    .with_context(|| format!("read {}", candidate.display()))?,
            );
            let scenarios = match &scenarios {
                Some(p) => Scenarios::load(p)?,
                None => Scenarios::default(),
            };
            let r = check::run(
                &fork,
                &CheckInput {
                    verify,
                    manager: target.manager.as_deref(),
                    tag: target.tag.as_deref(),
                    members: &target.members,
                    candidate: &candidate,
                    scenarios: &scenarios,
                    allow_change: &allow_change,
                    replay,
                    replay_window,
                    txs: &txs,
                },
                state_source,
            )?;
            std::fs::write(&report, r.to_json())
                .with_context(|| format!("write {}", report.display()))?;
            if let Some(path) = &summary {
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .and_then(|mut f| f.write_all(report::render_markdown(&r).as_bytes()))
                    .with_context(|| format!("write {}", path.display()))?;
            }
            if fork.is_live() {
                fork.save(&save_fork)?;
            }
            print!("{}", report::render_text(&r));
            println!(
                "Report: {} (sha256 {})",
                report.display(),
                hex::encode(r.hash())
            );
            if fork.is_live() {
                println!(
                    "Fork saved to {} (replay with --offline)",
                    save_fork.display()
                );
            }
            Ok(if r.verdict == Severity::Block { 1 } else { 0 })
        }
    }
}

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("drydock: {e:#}");
            std::process::exit(2);
        }
    }
}
