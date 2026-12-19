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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEvents {
    #[serde(default)]
    events: Vec<RawEvent>,
    #[serde(default)]
    cursor: Option<String>,
    latest_ledger: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEvent {
    ledger: u32,
    tx_hash: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub oldest_ledger: u32,
    pub latest_ledger: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTransaction {
    status: String,
    #[serde(default)]
    ledger: Option<u32>,
    #[serde(default)]
    created_at: Option<Value>,
    #[serde(default)]
    envelope_xdr: Option<String>,
    #[serde(default)]
    result_meta_xdr: Option<String>,
}

/// getEvents takes at most this many filters, each with at most this many contracts.
const EVENT_FILTERS: usize = 5;
const CONTRACTS_PER_FILTER: usize = 5;

/// A successful transaction as RPC returned it. Saved with the fork, so a replay of real
/// traffic runs offline too.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub struct FetchedTx {
    pub hash: String,
    pub ledger: u32,
    /// Close time of the transaction's ledger, in seconds since the epoch.
    pub close_time: u64,
    /// `TransactionEnvelope`, base64 XDR.
    pub envelope: String,
    /// `TransactionMeta`, base64 XDR.
    pub meta: String,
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

    pub fn health(&self) -> Result<Health> {
        self.call("getHealth", json!({}))
    }

    /// Transactions from ledger `start` on in which any of `contracts` emitted an event,
    /// as (ledger, hash), oldest first, each once.
    pub fn event_transactions(
        &self,
        contracts: &[String],
        start: u32,
    ) -> Result<Vec<(u32, String)>> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for chunk in contracts.chunks(EVENT_FILTERS * CONTRACTS_PER_FILTER) {
            let filters: Vec<Value> = chunk
                .chunks(CONTRACTS_PER_FILTER)
                .map(|ids| json!({"type": "contract", "contractIds": ids}))
                .collect();
            let mut page =
                json!({"startLedger": start, "filters": filters, "pagination": {"limit": 1000}});
            let mut last_cursor = None;
            loop {
                let raw: RawEvents = self.call("getEvents", page)?;
                for e in &raw.events {
                    if seen.insert(e.tx_hash.clone()) {
                        out.push((e.ledger, e.tx_hash.clone()));
                    }
                }
                // Each response scans a bounded range of ledgers. The cursor is a TOID whose
                // high 32 bits are the ledger it stopped at.
                let Some(cursor) = raw.cursor else { break };
                let at = cursor
                    .split('-')
                    .next()
                    .and_then(|t| t.parse::<u64>().ok())
                    .map(|t| (t >> 32) as u32)
                    .unwrap_or(raw.latest_ledger);
                if at + 1 >= raw.latest_ledger || last_cursor.as_ref() == Some(&cursor) {
                    break;
                }
                page = json!({"filters": filters, "pagination": {"cursor": cursor, "limit": 1000}});
                last_cursor = Some(cursor);
            }
        }
        out.sort();
        Ok(out)
    }

    /// A transaction by hash, if RPC still has it and it succeeded.
    pub fn transaction(&self, hash: &str) -> Result<Option<FetchedTx>> {
        let raw: RawTransaction = self.call("getTransaction", json!({ "hash": hash }))?;
        if raw.status != "SUCCESS" {
            return Ok(None);
        }
        let close_time = match &raw.created_at {
            Some(Value::String(s)) => s.parse().ok(),
            Some(Value::Number(n)) => n.as_u64(),
            _ => None,
        };
        match (
            raw.ledger,
            close_time,
            raw.envelope_xdr,
            raw.result_meta_xdr,
        ) {
            (Some(ledger), Some(close_time), Some(envelope), Some(meta)) => Ok(Some(FetchedTx {
                hash: hash.to_string(),
                ledger,
                close_time,
                envelope,
                meta,
            })),
            _ => bail!("getTransaction {hash} returned an incomplete transaction"),
        }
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
