//! Minimal Stellar RPC client: the few calls Drydock needs.

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use stellar_xdr::{
    HostFunction, InvokeContractArgs, InvokeHostFunctionOp, LedgerEntry, LedgerEntryData,
    LedgerEntryExt, LedgerKey, Limits, Memo, MuxedAccount, Operation, OperationBody, Preconditions,
    ReadXdr, ScAddress, ScSymbol, ScVal, SequenceNumber, Transaction, TransactionEnvelope,
    TransactionExt, TransactionV1Envelope, Uint256, VecM, WriteXdr,
};

/// getLedgerEntries accepts at most this many keys per request.
const MAX_KEYS_PER_REQUEST: usize = 200;

/// A request that is rate limited (429), hits a server error (5xx) or fails in transport
/// is tried this many times in all, waiting 1, 2, 4, 8 and 16 seconds in between, or as
/// long as the server's Retry-After asks (up to a minute). Public RPC endpoints rate limit
/// a rehearsal of a large fleet.
const ATTEMPTS: u32 = 6;

pub struct Rpc {
    url: String,
    agent: ureq::Agent,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    pub passphrase: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestLedger {
    pub sequence: u32,
    pub protocol_version: u32,
    #[serde(default)]
    pub close_time: Option<String>,
}

/// One ledger entry as RPC returned it.
#[derive(Debug, Clone)]
pub struct FetchedEntry {
    pub key: LedgerKey,
    pub entry: LedgerEntry,
    pub live_until: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntries {
    #[serde(default)]
    entries: Option<Vec<RawEntry>>,
    latest_ledger: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntry {
    key: String,
    xdr: String,
    last_modified_ledger_seq: u32,
    #[serde(default)]
    live_until_ledger_seq: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSimulation {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    results: Option<Vec<RawSimResult>>,
    latest_ledger: u32,
}

#[derive(Deserialize)]
struct RawSimResult {
    xdr: String,
}

/// What the network's own simulation of one contract call returned.
#[derive(Debug, Clone)]
pub struct Simulated {
    /// The return value, or the first line of the error.
    pub outcome: std::result::Result<ScVal, String>,
    pub ledger: u32,
}

impl Rpc {
    pub fn new(url: &str) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("drydock/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            url: url.to_string(),
            agent,
        }
    }

    fn call<T: for<'de> Deserialize<'de>>(&self, method: &str, params: Value) -> Result<T> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let mut last_err = None;
        let mut wait = Duration::ZERO;
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                std::thread::sleep(wait);
            }
            let backoff = Duration::from_secs(1 << attempt);
            match self.agent.post(&self.url).send_json(body.clone()) {
                Ok(resp) => {
                    let v: Value = resp.into_json().context("RPC returned invalid JSON")?;
                    if let Some(err) = v.get("error") {
                        bail!("RPC {method} failed: {err}");
                    }
                    let result = v
                        .get("result")
                        .cloned()
                        .ok_or_else(|| anyhow!("RPC {method} returned no result"))?;
                    return serde_json::from_value(result)
                        .with_context(|| format!("unexpected {method} response"));
                }
                Err(ureq::Error::Status(code, resp)) if code == 429 || code >= 500 => {
                    wait = resp
                        .header("Retry-After")
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .map(|s| Duration::from_secs(s.min(60)))
                        .unwrap_or(backoff);
                    last_err = Some(ureq::Error::Status(code, resp));
                }
                Err(e @ ureq::Error::Transport(_)) => {
                    wait = backoff;
                    last_err = Some(e);
                }
                Err(e) => return Err(anyhow!("RPC {method} to {} failed: {e}", self.url)),
            }
        }
        Err(anyhow!(
            "RPC {method} to {} failed: {}",
            self.url,
            last_err.unwrap()
        ))
    }

    pub fn network(&self) -> Result<Network> {
        self.call("getNetwork", json!({}))
    }

    pub fn latest_ledger(&self) -> Result<LatestLedger> {
        self.call("getLatestLedger", json!({}))
    }

    /// Fetch entries for `keys`. Keys that do not exist (or were evicted) are simply absent.
    pub fn ledger_entries(&self, keys: &[LedgerKey]) -> Result<(Vec<FetchedEntry>, u32)> {
        let mut out = Vec::new();
        let mut latest = 0;
        for chunk in keys.chunks(MAX_KEYS_PER_REQUEST) {
            let encoded = chunk
                .iter()
                .map(|k| k.to_xdr_base64(Limits::none()))
                .collect::<Result<Vec<_>, _>>()?;
            let raw: RawEntries = self.call("getLedgerEntries", json!({ "keys": encoded }))?;
            latest = latest.max(raw.latest_ledger);
            for e in raw.entries.unwrap_or_default() {
                let key = LedgerKey::from_xdr_base64(&e.key, Limits::none())?;
                let data = LedgerEntryData::from_xdr_base64(&e.xdr, Limits::none())?;
                out.push(FetchedEntry {
                    key,
                    entry: LedgerEntry {
                        last_modified_ledger_seq: e.last_modified_ledger_seq,
                        data,
                        ext: LedgerEntryExt::V0,
                    },
                    live_until: e.live_until_ledger_seq,
                });
            }
        }
        Ok((out, latest))
    }

    /// Simulate `contract.function(args)` on the network with `simulateTransaction`, with
    /// authorization recorded rather than enforced (the same mode the rehearsal uses).
    /// Nothing is signed or submitted; the source account is a placeholder.
    pub fn simulate(
        &self,
        contract: &ScAddress,
        function: &str,
        args: &[ScVal],
    ) -> Result<Simulated> {
        let op = Operation {
            source_account: None,
            body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
                host_function: HostFunction::InvokeContract(InvokeContractArgs {
                    contract_address: contract.clone(),
                    function_name: ScSymbol(function.try_into()?),
                    args: args.to_vec().try_into()?,
                }),
                auth: VecM::default(),
            }),
        };
        let tx = Transaction {
            source_account: MuxedAccount::Ed25519(Uint256([0; 32])),
            fee: 100,
            seq_num: SequenceNumber(1),
            cond: Preconditions::None,
            memo: Memo::None,
            operations: vec![op].try_into()?,
            ext: TransactionExt::V0,
        };
        let envelope = TransactionEnvelope::Tx(TransactionV1Envelope {
            tx,
            signatures: VecM::default(),
        });
        let raw: RawSimulation = self.call(
            "simulateTransaction",
            json!({
                "transaction": envelope.to_xdr_base64(Limits::none())?,
                "authMode": "record_allow_nonroot",
            }),
        )?;
        let outcome = match (raw.error, raw.results) {
            (Some(err), _) => Err(err.lines().next().unwrap_or("").trim().to_string()),
            (None, Some(results)) if !results.is_empty() => {
                Ok(ScVal::from_xdr_base64(&results[0].xdr, Limits::none())?)
            }
            _ => bail!("simulateTransaction returned neither a result nor an error"),
        };
        Ok(Simulated {
            outcome,
            ledger: raw.latest_ledger,
        })
    }
}
