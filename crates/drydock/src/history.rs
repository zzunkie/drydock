//! Real traffic: a fleet's recent transactions, decoded so each one can run again on the
//! ledger state it saw.
//!
//! RPC serves only the current state, but a transaction's meta records every entry the
//! transaction changed as it was just before (and after) it. Laying those earlier values
//! over the fork gives the state the transaction ran on, for everything it wrote. Entries
//! it only read come from the fork; when one of them has changed since, the replay on the
//! current code no longer matches what the chain recorded, and the report says so.

use crate::rpc::FetchedTx;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use stellar_xdr::{
    AccountId, ContractEvent, ContractEventType, FeeBumpTransactionInnerTx, HostFunction,
    LedgerEntry, LedgerEntryChange, LedgerEntryData, LedgerKey, LedgerKeyAccount,
    LedgerKeyContractCode, LedgerKeyContractData, LedgerKeyTrustLine, Limits, MuxedAccount,
    OperationBody, PublicKey, ReadXdr, ScAddress, ScVal, SorobanAuthorizationEntry, Transaction,
    TransactionEnvelope, TransactionExt, TransactionMeta,
};

/// One transaction, ready to run again.
#[derive(Debug, Clone)]
pub struct Replay {
    pub hash: String,
    pub ledger: u32,
    pub close_time: u64,
    pub contract: ScAddress,
    pub function: String,
    pub args: Vec<ScVal>,
    /// The signed authorizations the transaction carried, checked again on every replay.
    pub auth: Vec<SorobanAuthorizationEntry>,
    /// The account source-account authorizations stand for: the operation's own source
    /// when it has one, otherwise the transaction's (the inner one's, for a fee bump).
    pub source: AccountId,
    /// Every entry the transaction declared it would read or write.
    pub footprint: Vec<LedgerKey>,
    /// Entries the transaction changed, as they were before it (None: it created them).
    pub before: BTreeMap<LedgerKey, Option<LedgerEntry>>,
    /// The same entries after it (None: it removed them).
    pub after: BTreeMap<LedgerKey, Option<LedgerEntry>>,
    /// What the contract call returned on chain.
    pub return_value: Option<ScVal>,
    /// Contract events the transaction emitted on chain.
    pub events: Vec<ContractEvent>,
}

/// The key of a ledger entry, for the entry kinds a contract call can change. TTL entries
/// are left out: the replay keeps the fork's TTLs.
pub fn entry_key(e: &LedgerEntry) -> Option<LedgerKey> {
    Some(match &e.data {
        LedgerEntryData::Account(a) => LedgerKey::Account(LedgerKeyAccount {
            account_id: a.account_id.clone(),
        }),
        LedgerEntryData::Trustline(t) => LedgerKey::Trustline(LedgerKeyTrustLine {
            account_id: t.account_id.clone(),
            asset: t.asset.clone(),
        }),
        LedgerEntryData::ContractData(d) => LedgerKey::ContractData(LedgerKeyContractData {
            contract: d.contract.clone(),
            key: d.key.clone(),
            durability: d.durability,
        }),
        LedgerEntryData::ContractCode(c) => LedgerKey::ContractCode(LedgerKeyContractCode {
            hash: c.hash.clone(),
        }),
        _ => return None,
    })
}

fn account_of(m: &MuxedAccount) -> AccountId {
    AccountId(PublicKey::PublicKeyTypeEd25519(match m {
        MuxedAccount::Ed25519(k) => k.clone(),
        MuxedAccount::MuxedEd25519(m) => m.ed25519.clone(),
    }))
}

fn inner_tx(env: &TransactionEnvelope) -> Option<&Transaction> {
    match env {
        TransactionEnvelope::Tx(v1) => Some(&v1.tx),
        TransactionEnvelope::TxFeeBump(fb) => match &fb.tx.inner_tx {
            FeeBumpTransactionInnerTx::Tx(v1) => Some(&v1.tx),
        },
        TransactionEnvelope::TxV0(_) => None,
    }
}

impl Replay {
    /// Decode a fetched transaction. `None` when it is not a single contract call (an
    /// upload or a deployment, for example).
    pub fn decode(t: &FetchedTx) -> Result<Option<Replay>> {
        let env = TransactionEnvelope::from_xdr_base64(&t.envelope, Limits::none())?;
        let Some(tx) = inner_tx(&env) else {
            return Ok(None);
        };
        let [op] = tx.operations.as_slice() else {
            return Ok(None);
        };
        let OperationBody::InvokeHostFunction(invoke) = &op.body else {
            return Ok(None);
        };
        let HostFunction::InvokeContract(call) = &invoke.host_function else {
            return Ok(None);
        };
        let footprint = match &tx.ext {
            TransactionExt::V1(data) => {
                let f = &data.resources.footprint;
                f.read_only
                    .iter()
                    .chain(f.read_write.iter())
                    .cloned()
                    .collect()
            }
            TransactionExt::V0 => Vec::new(),
        };

        let meta = TransactionMeta::from_xdr_base64(&t.meta, Limits::none())?;
        let (changes, events, return_value) = match &meta {
            TransactionMeta::V4(m) => {
                let Some(op) = m.operations.first() else {
                    return Ok(None);
                };
                (
                    op.changes.to_vec(),
                    op.events.to_vec(),
                    m.soroban_meta.as_ref().and_then(|s| s.return_value.clone()),
                )
            }
            TransactionMeta::V3(m) => {
                let Some(op) = m.operations.first() else {
                    return Ok(None);
                };
                let soroban = m.soroban_meta.as_ref();
                (
                    op.changes.to_vec(),
                    soroban.map(|s| s.events.to_vec()).unwrap_or_default(),
                    soroban.map(|s| s.return_value.clone()),
                )
            }
            _ => bail!("transaction {} has meta from before Soroban", t.hash),
        };

        let mut before = BTreeMap::new();
        let mut after = BTreeMap::new();
        for change in changes {
            match change {
                LedgerEntryChange::State(e) | LedgerEntryChange::Restored(e) => {
                    if let Some(k) = entry_key(&e) {
                        before.entry(k.clone()).or_insert_with(|| Some(e.clone()));
                        after.insert(k, Some(e));
                    }
                }
                LedgerEntryChange::Created(e) => {
                    if let Some(k) = entry_key(&e) {
                        before.entry(k.clone()).or_insert(None);
                        after.insert(k, Some(e));
                    }
                }
                LedgerEntryChange::Updated(e) => {
                    if let Some(k) = entry_key(&e) {
                        after.insert(k, Some(e));
                    }
                }
                LedgerEntryChange::Removed(k) => {
                    if !matches!(k, LedgerKey::Ttl(_)) {
                        after.insert(k, None);
                    }
                }
            }
        }

        Ok(Some(Replay {
            hash: t.hash.clone(),
            ledger: t.ledger,
            close_time: t.close_time,
            contract: call.contract_address.clone(),
            function: call.function_name.to_utf8_string_lossy(),
            args: call.args.to_vec(),
            auth: invoke.auth.to_vec(),
            source: account_of(op.source_account.as_ref().unwrap_or(&tx.source_account)),
            footprint,
            before,
            after,
            return_value,
            events: events
                .into_iter()
                .filter(|e| e.type_ == ContractEventType::Contract)
                .collect(),
        }))
    }
}
