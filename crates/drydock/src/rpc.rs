//! Minimal Stellar RPC client: the three calls Drydock needs.

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use stellar_xdr::{
    LedgerEntry, LedgerEntryData, LedgerEntryExt, LedgerKey, Limits, ReadXdr, WriteXdr,
};

/// getLedgerEntries accepts at most this many keys per request.
const MAX_KEYS_PER_REQUEST: usize = 200;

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
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(500 * attempt));
            }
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
                Err(e) => last_err = Some(e),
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
}
