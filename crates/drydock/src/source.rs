//! Ledger state for local rehearsals.
//!
//! The host asks for ledger entries as it runs. [`Fork`] answers from RPC the first time
//! a key is asked for and caches the answer, so every rehearsal of the same fork sees
//! the same state, and the cache can be written out and replayed offline later.

use crate::rpc::{FetchedEntry, FetchedTx, Rpc, Simulated};
use anyhow::{Context, Result};
use soroban_ledger_snapshot::LedgerSnapshot;
use soroban_sdk::testutils::{HostError, SnapshotSource};
use soroban_sdk::xdr::{LedgerEntry, LedgerKey, ScAddress, ScErrorCode, ScErrorType, ScVal};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

type Cached = Option<(LedgerEntry, Option<u32>)>;

/// Where a fork reads entries it has not seen yet.
pub trait Upstream {
    fn fetch(&self, keys: &[LedgerKey]) -> Result<Vec<FetchedEntry>>;

    /// Run one call through the network's own simulation, when the upstream is a network.
    fn simulate(
        &self,
        _contract: &ScAddress,
        _function: &str,
        _args: &[ScVal],
    ) -> Option<Result<Simulated>> {
        None
    }

    /// Up to `max` of the latest successful transactions from the last `window` ledgers in
    /// which any of `contracts` emitted an event, oldest first, when the upstream is a network.
    fn recent_transactions(
        &self,
        _contracts: &[String],
        _window: u32,
        _max: usize,
    ) -> Option<Result<Vec<FetchedTx>>> {
        None
    }

    /// The successful transactions among `hashes`, when the upstream is a network.
    fn transactions(&self, _hashes: &[String]) -> Option<Result<Vec<FetchedTx>>> {
        None
    }

    /// Several calls through the network's simulation, in order. The default runs them
    /// one after another.
    fn simulate_all(&self, calls: &[SimCall]) -> Vec<Option<Result<Simulated>>> {
        calls
            .iter()
            .map(|(contract, function, args)| self.simulate(contract, function, args))
            .collect()
    }
}

/// A call to simulate: contract, function, arguments.
pub type SimCall = (ScAddress, String, Vec<ScVal>);

/// Simulations of one member run this many at a time.
const PARALLEL_SIMULATIONS: usize = 8;

impl Upstream for Rpc {
    fn fetch(&self, keys: &[LedgerKey]) -> Result<Vec<FetchedEntry>> {
        Ok(self.ledger_entries(keys)?.0)
    }

    fn simulate(
        &self,
        contract: &ScAddress,
        function: &str,
        args: &[ScVal],
    ) -> Option<Result<Simulated>> {
        Some(Rpc::simulate(self, contract, function, args))
    }

    fn recent_transactions(
        &self,
        contracts: &[String],
        window: u32,
        max: usize,
    ) -> Option<Result<Vec<FetchedTx>>> {
        Some((|| {
            let health = self.health()?;
            let start = health
                .latest_ledger
                .saturating_sub(window)
                .max(health.oldest_ledger + 1);
            let found = self.event_transactions(contracts, start)?;
            let wanted: Vec<String> = found[found.len().saturating_sub(max)..]
                .iter()
                .map(|(_, hash)| hash.clone())
                .collect();
            fetch_transactions(self, &wanted)
        })())
    }

    fn transactions(&self, hashes: &[String]) -> Option<Result<Vec<FetchedTx>>> {
        Some(fetch_transactions(self, hashes))
    }

    /// Simulations are independent requests, so they go out together; a fleet check spends
    /// most of its time waiting on them.
    fn simulate_all(&self, calls: &[SimCall]) -> Vec<Option<Result<Simulated>>> {
        let mut out = Vec::with_capacity(calls.len());
        for chunk in calls.chunks(PARALLEL_SIMULATIONS) {
            std::thread::scope(|s| {
                let running: Vec<_> = chunk
                    .iter()
                    .map(|(contract, function, args)| {
                        s.spawn(move || Rpc::simulate(self, contract, function, args))
                    })
                    .collect();
                for handle in running {
                    out.push(Some(handle.join().unwrap_or_else(|_| {
                        Err(anyhow::anyhow!("the simulation thread panicked"))
                    })));
                }
            });
        }
        out
    }
}

/// `hashes` from RPC, several at a time, keeping the ones that succeeded, in order.
fn fetch_transactions(rpc: &Rpc, hashes: &[String]) -> Result<Vec<FetchedTx>> {
    let mut out = Vec::with_capacity(hashes.len());
    for chunk in hashes.chunks(PARALLEL_SIMULATIONS) {
        let fetched: Vec<Result<Option<FetchedTx>>> = std::thread::scope(|s| {
            let running: Vec<_> = chunk
                .iter()
                .map(|hash| s.spawn(move || rpc.transaction(hash)))
                .collect();
            running
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("fetch thread panicked")))
                })
                .collect()
        });
        for t in fetched {
            out.extend(t?);
        }
    }
    Ok(out)
}

/// A ledger snapshot served one key at a time, the way RPC serves the network. Tests use
/// it so a local fleet goes through the same lazy path as a live fork.
pub struct SnapshotUpstream(BTreeMap<LedgerKey, (LedgerEntry, Option<u32>)>);

impl Upstream for SnapshotUpstream {
    fn fetch(&self, keys: &[LedgerKey]) -> Result<Vec<FetchedEntry>> {
        Ok(keys
            .iter()
            .filter_map(|k| {
                self.0.get(k).map(|(e, live)| FetchedEntry {
                    key: k.clone(),
                    entry: e.clone(),
                    live_until: *live,
                })
            })
            .collect())
    }
}

/// Shared state cache for one fork, filled lazily from its upstream.
pub struct Fork {
    upstream: Option<Box<dyn Upstream>>,
    cache: RefCell<BTreeMap<LedgerKey, Cached>>,
    rpc_errors: RefCell<Vec<String>>,
    /// Transactions read from the network for a replay, saved with the fork.
    transactions: RefCell<Vec<FetchedTx>>,
    pub ledger: LedgerMeta,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LedgerMeta {
    pub protocol_version: u32,
    pub sequence_number: u32,
    pub timestamp: u64,
    pub network_passphrase: String,
}

impl LedgerMeta {
    pub fn network_id(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        Sha256::digest(self.network_passphrase.as_bytes()).into()
    }
}

impl Fork {
    /// A fork that reads through to RPC, pinned to the ledger RPC reports now.
    pub fn live(rpc: Rpc) -> Result<Self> {
        let network = rpc.network()?;
        let latest = rpc.latest_ledger()?;
        let timestamp = latest
            .close_time
            .as_deref()
            .and_then(|t| t.parse::<u64>().ok())
            .unwrap_or_else(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            });
        let ledger = LedgerMeta {
            protocol_version: latest.protocol_version,
            sequence_number: latest.sequence,
            timestamp,
            network_passphrase: network.passphrase,
        };
        Ok(Self::lazy(Box::new(rpc), ledger))
    }

    /// A fork that starts empty and reads every entry from `upstream` on first use.
    pub fn lazy(upstream: Box<dyn Upstream>, ledger: LedgerMeta) -> Self {
        Self {
            upstream: Some(upstream),
            cache: RefCell::new(BTreeMap::new()),
            rpc_errors: RefCell::new(Vec::new()),
            transactions: RefCell::new(Vec::new()),
            ledger,
        }
    }

    /// A lazy fork over `snapshot`: same entries as [`Fork::from_snapshot`], but read on
    /// demand like a live fork.
    pub fn lazy_from_snapshot(snapshot: LedgerSnapshot, network_passphrase: String) -> Self {
        let ledger = LedgerMeta {
            protocol_version: snapshot.protocol_version,
            sequence_number: snapshot.sequence_number,
            timestamp: snapshot.timestamp,
            network_passphrase,
        };
        let entries = snapshot
            .ledger_entries
            .into_iter()
            .map(|(k, (e, live))| (*k, (*e, live)))
            .collect();
        Self::lazy(Box::new(SnapshotUpstream(entries)), ledger)
    }

    /// A fork replayed from a file written by [`Fork::save`], or a plain ledger snapshot
    /// (for example from `stellar snapshot create`). Never touches the network.
    pub fn offline(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("open {}", path.display()))?;
        if let Ok(file) = serde_json::from_str::<ForkFile>(&text) {
            let mut fork = Self::from_snapshot(file.snapshot, file.ledger.network_passphrase);
            for k in file.absent {
                fork.cache.get_mut().insert(k, None);
            }
            *fork.transactions.get_mut() = file.transactions;
            return Ok(fork);
        }
        let snapshot: LedgerSnapshot = serde_json::from_str(&text).with_context(|| {
            format!(
                "{} is neither a Drydock fork nor a ledger snapshot",
                path.display()
            )
        })?;
        Ok(Self::from_snapshot(
            snapshot,
            "unknown network (ledger snapshot file)".into(),
        ))
    }

    /// A fork holding exactly the entries of `snapshot`.
    pub fn from_snapshot(snapshot: LedgerSnapshot, network_passphrase: String) -> Self {
        let mut cache = BTreeMap::new();
        for (k, (e, live)) in snapshot.ledger_entries {
            cache.insert(*k, Some((*e, live)));
        }
        Self {
            upstream: None,
            cache: RefCell::new(cache),
            rpc_errors: RefCell::new(Vec::new()),
            transactions: RefCell::new(Vec::new()),
            ledger: LedgerMeta {
                protocol_version: snapshot.protocol_version,
                sequence_number: snapshot.sequence_number,
                timestamp: snapshot.timestamp,
                network_passphrase,
            },
        }
    }

    /// The network's own simulation of a call, if this fork reads from a network.
    pub fn simulate(
        &self,
        contract: &ScAddress,
        function: &str,
        args: &[ScVal],
    ) -> Option<Result<Simulated>> {
        self.upstream.as_ref()?.simulate(contract, function, args)
    }

    /// The network's own simulation of several calls, in order. Empty if this fork does
    /// not read from a network.
    pub fn simulate_all(&self, calls: &[SimCall]) -> Vec<Option<Result<Simulated>>> {
        match &self.upstream {
            Some(upstream) => upstream.simulate_all(calls),
            None => calls.iter().map(|_| None).collect(),
        }
    }

    /// Up to `max` recent successful transactions in which any of `contracts` emitted an
    /// event, oldest first: read from the network for a live fork (and kept for saving),
    /// or the ones saved with an offline fork.
    pub fn recent_transactions(
        &self,
        contracts: &[String],
        window: u32,
        max: usize,
    ) -> Result<Vec<FetchedTx>> {
        if let Some(found) = self
            .upstream
            .as_ref()
            .and_then(|u| u.recent_transactions(contracts, window, max))
        {
            let found = found?;
            self.keep(&found);
            return Ok(found);
        }
        // Offline: the saved transactions in which a member emitted an event are not marked
        // as such, so take the latest saved ones.
        let saved = self.transactions.borrow();
        Ok(saved[saved.len().saturating_sub(max)..].to_vec())
    }

    /// The successful transactions among `hashes`: from the network for a live fork, or
    /// from the ones saved with an offline fork.
    pub fn transactions(&self, hashes: &[String]) -> Result<Vec<FetchedTx>> {
        if let Some(found) = self.upstream.as_ref().and_then(|u| u.transactions(hashes)) {
            let found = found?;
            self.keep(&found);
            return Ok(found);
        }
        let saved = self.transactions.borrow();
        Ok(hashes
            .iter()
            .filter_map(|h| saved.iter().find(|t| &t.hash == h).cloned())
            .collect())
    }

    /// Remember fetched transactions for [`Fork::save`], each once.
    fn keep(&self, found: &[FetchedTx]) {
        let mut saved = self.transactions.borrow_mut();
        for t in found {
            if !saved.iter().any(|s| s.hash == t.hash) {
                saved.push(t.clone());
            }
        }
        saved.sort_by_key(|t| t.ledger);
    }

    /// The keys among `keys` whose entry on the network now differs from the fork's copy.
    /// Used when the network's simulation disagrees with the fork, to tell a change of
    /// state since the fork apart from a difference in execution.
    pub fn changed_upstream(&self, keys: &[LedgerKey]) -> Result<Vec<LedgerKey>> {
        let Some(upstream) = &self.upstream else {
            return Ok(Vec::new());
        };
        let fresh: BTreeMap<LedgerKey, LedgerEntry> = upstream
            .fetch(keys)?
            .into_iter()
            .map(|f| (f.key, f.entry))
            .collect();
        let cache = self.cache.borrow();
        Ok(keys
            .iter()
            .filter(|k| {
                let old = cache.get(*k).and_then(|c| c.as_ref()).map(|(e, _)| &e.data);
                old != fresh.get(*k).map(|e| &e.data)
            })
            .cloned()
            .collect())
    }

    /// Whether the fork reads from an upstream (and so is worth saving for replay).
    pub fn is_live(&self) -> bool {
        self.upstream.is_some()
    }

    /// Prefetch keys in one batch so rehearsals do not pay one round trip per key.
    pub fn prefetch(&self, keys: &[LedgerKey]) -> Result<()> {
        let Some(upstream) = &self.upstream else {
            return Ok(());
        };
        let missing: Vec<LedgerKey> = {
            let cache = self.cache.borrow();
            keys.iter()
                .filter(|k| !cache.contains_key(k))
                .cloned()
                .collect()
        };
        if missing.is_empty() {
            return Ok(());
        }
        let found = upstream.fetch(&missing)?;
        let mut cache = self.cache.borrow_mut();
        for k in &missing {
            cache.insert(k.clone(), None);
        }
        for f in found {
            cache.insert(f.key, Some((f.entry, f.live_until)));
        }
        Ok(())
    }

    /// Whether the fork can say what `key` holds, including that it holds nothing. A saved
    /// fork only knows the entries its run asked for; [`Fork::get`] answers `None` for the rest.
    pub fn knows(&self, key: &LedgerKey) -> bool {
        self.upstream.is_some() || self.cache.borrow().contains_key(key)
    }

    pub fn get(&self, key: &LedgerKey) -> Result<Cached, String> {
        if let Some(hit) = self.cache.borrow().get(key) {
            return Ok(hit.clone());
        }
        let Some(upstream) = &self.upstream else {
            return Ok(None);
        };
        let fetched = upstream
            .fetch(std::slice::from_ref(key))
            .map_err(|e| format!("{e:#}"))?;
        let value = fetched
            .into_iter()
            .find(|f| &f.key == key)
            .map(|f| (f.entry, f.live_until));
        self.cache.borrow_mut().insert(key.clone(), value.clone());
        Ok(value)
    }

    pub fn rpc_errors(&self) -> Vec<String> {
        self.rpc_errors.borrow().clone()
    }

    pub fn entries(&self) -> Vec<(LedgerKey, Cached)> {
        self.cache
            .borrow()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Write every entry this fork has seen, so the rehearsal can be replayed offline.
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut snapshot = LedgerSnapshot {
            protocol_version: self.ledger.protocol_version,
            sequence_number: self.ledger.sequence_number,
            timestamp: self.ledger.timestamp,
            network_id: self.ledger.network_id(),
            ..LedgerSnapshot::default()
        };
        let mut absent = Vec::new();
        for (k, v) in self.cache.borrow().iter() {
            match v {
                Some((e, live)) => snapshot
                    .ledger_entries
                    .push((Box::new(k.clone()), (Box::new(e.clone()), *live))),
                None => absent.push(k.clone()),
            }
        }
        let file = ForkFile {
            ledger: self.ledger.clone(),
            snapshot,
            absent,
            transactions: self.transactions.borrow().clone(),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        serde_json::to_writer_pretty(std::fs::File::create(path)?, &file)?;
        Ok(())
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ForkFile {
    ledger: LedgerMeta,
    snapshot: LedgerSnapshot,
    absent: Vec<LedgerKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    transactions: Vec<FetchedTx>,
}

/// The view of a [`Fork`] one rehearsal run gets: shared cache plus per-run overrides
/// (for example the tag entry pointing at the candidate Wasm).
pub struct RunSource {
    pub fork: Rc<Fork>,
    pub overrides: BTreeMap<LedgerKey, (LedgerEntry, Option<u32>)>,
    /// Entries that do not exist for this run, whatever the fork holds: what a replayed
    /// transaction created had not been there before it.
    pub absent: BTreeSet<LedgerKey>,
    /// The ledger the run executes at, against which TTLs are checked.
    pub sequence: u32,
    /// Entries the run read that were past their TTL on the network.
    pub archived: RefCell<Vec<LedgerKey>>,
    /// Every key the host asked for, in order of first access. Storage is lazy, so this
    /// is the run's footprint: what it read, wrote or deleted.
    pub requested: RefCell<Vec<LedgerKey>>,
}

impl RunSource {
    pub fn new(fork: Rc<Fork>, overrides: BTreeMap<LedgerKey, (LedgerEntry, Option<u32>)>) -> Self {
        let sequence = fork.ledger.sequence_number;
        RunSource {
            fork,
            overrides,
            absent: BTreeSet::new(),
            sequence,
            archived: Default::default(),
            requested: Default::default(),
        }
    }

    /// The entry as this run saw it before anything was written: override, else fork.
    pub fn original(&self, key: &LedgerKey) -> Option<LedgerEntry> {
        if self.absent.contains(key) {
            return None;
        }
        if let Some((e, _)) = self.overrides.get(key) {
            return Some(e.clone());
        }
        self.fork.get(key).ok().flatten().map(|(e, _)| e)
    }
}

impl SnapshotSource for RunSource {
    fn get(
        &self,
        key: &Rc<LedgerKey>,
    ) -> Result<Option<(Rc<LedgerEntry>, Option<u32>)>, HostError> {
        {
            let mut requested = self.requested.borrow_mut();
            if !requested.contains(key.as_ref()) {
                requested.push(key.as_ref().clone());
            }
        }
        // The network restores archived entries automatically (Protocol 23+), so the
        // rehearsal treats them as live but reports them. An entry the candidate run
        // overrides keeps the archival state of the entry it replaces.
        let live = |live_until: Option<u32>| match live_until {
            Some(l) if l < self.sequence => {
                self.archived.borrow_mut().push(key.as_ref().clone());
                Some(self.sequence + 1)
            }
            other => other,
        };
        if self.absent.contains(key.as_ref()) {
            return Ok(None);
        }
        if let Some((e, live_until)) = self.overrides.get(key.as_ref()) {
            return Ok(Some((Rc::new(e.clone()), live(*live_until))));
        }
        match self.fork.get(key) {
            Ok(Some((entry, live_until))) => Ok(Some((Rc::new(entry), live(live_until)))),
            Ok(None) => Ok(None),
            Err(msg) => {
                self.fork.rpc_errors.borrow_mut().push(msg);
                Err(HostError::from(soroban_sdk::Error::from_type_and_code(
                    ScErrorType::Storage,
                    ScErrorCode::InternalError,
                )))
            }
        }
    }
}
