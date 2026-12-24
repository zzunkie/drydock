//! Who runs the code: resolve a CAP-85 tag and the contracts that follow it.

use crate::source::Fork;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use stellar_xdr::{
    ContractDataDurability, ContractExecutable, Hash, LedgerEntryData, LedgerKey,
    LedgerKeyContractCode, LedgerKeyContractData, Limits, ScAddress, ScString, ScSymbol, ScVal,
    ScVec, WriteXdr,
};

pub fn instance_key(contract: &ScAddress) -> LedgerKey {
    LedgerKey::ContractData(LedgerKeyContractData {
        contract: contract.clone(),
        key: ScVal::LedgerKeyContractInstance,
        durability: ContractDataDurability::Persistent,
    })
}

pub fn tag_key(owner: &ScAddress, tag: &str) -> Result<LedgerKey> {
    Ok(LedgerKey::ContractData(LedgerKeyContractData {
        contract: owner.clone(),
        key: ScVal::ExecutableTag(ScString(tag.try_into()?)),
        durability: ContractDataDurability::Persistent,
    }))
}

pub fn code_key(hash: [u8; 32]) -> LedgerKey {
    LedgerKey::ContractCode(LedgerKeyContractCode { hash: Hash(hash) })
}

/// Storage key the Drydock fleet manager uses for a tag's member list: `Members(tag)`.
fn members_key(manager: &ScAddress, tag: &str) -> Result<LedgerKey> {
    let key = ScVal::Vec(Some(ScVec(
        vec![
            ScVal::Symbol(ScSymbol("Members".try_into()?)),
            ScVal::String(ScString(tag.try_into()?)),
        ]
        .try_into()?,
    )));
    Ok(LedgerKey::ContractData(LedgerKeyContractData {
        contract: manager.clone(),
        key,
        durability: ContractDataDurability::Persistent,
    }))
}

/// The contracts the fleet manager lists under the tag, in its order. Empty when it keeps
/// no list, as a tag owner that is not a Drydock fleet manager does not.
fn manager_list(fork: &Fork, t: &TagInfo) -> Result<Vec<String>> {
    let key = members_key(&t.owner_sc, &t.tag)?;
    if !fork.knows(&key) {
        bail!(
            "the saved state does not hold the member list of tag {:?}, so members could be missing; fork the network again",
            t.tag
        );
    }
    let Some((entry, _)) = fork.get(&key).map_err(|e| anyhow!(e))? else {
        return Ok(Vec::new());
    };
    let LedgerEntryData::ContractData(d) = entry.data else {
        bail!("the member list entry is not contract data");
    };
    let ScVal::Vec(Some(items)) = d.val else {
        bail!("the member list of tag {:?} is not a list", t.tag);
    };
    items
        .iter()
        .map(|v| match v {
            ScVal::Address(a) => Ok(a.to_string()),
            _ => Err(anyhow!(
                "the member list of tag {:?} holds something other than addresses",
                t.tag
            )),
        })
        .collect()
}

/// SHA-256 of a member list as the fleet manager's `fleet_hash` computes it: over the XDR
/// of the `Vec<Address>`.
pub fn list_hash(members: &[String]) -> Result<[u8; 32]> {
    let items = members
        .iter()
        .map(|m| parse_address(m).map(ScVal::Address))
        .collect::<Result<Vec<_>>>()?;
    let xdr = ScVal::Vec(Some(ScVec(items.try_into()?))).to_xdr(Limits::none())?;
    Ok(Sha256::digest(&xdr).into())
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Executable {
    /// Runs whatever the fleet tag points at.
    FollowsTag,
    /// Runs another owner's or another tag's code: not part of this fleet.
    OtherTag {
        owner: String,
        tag: String,
    },
    Wasm {
        hash: String,
    },
    StellarAsset,
    /// No instance entry on the ledger.
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub address: String,
    pub executable: Executable,
    /// Ledger after which the instance entry needs a restore, if any.
    pub instance_live_until: Option<u32>,
    #[serde(skip)]
    pub sc_address: ScAddress,
}

#[derive(Debug, Clone, Serialize)]
pub struct TagInfo {
    pub owner: String,
    pub tag: String,
    pub wasm_hash: String,
    pub live_until: Option<u32>,
    #[serde(skip)]
    pub owner_sc: ScAddress,
    #[serde(skip)]
    pub hash_bytes: [u8; 32],
}

#[derive(Debug, Clone, Serialize)]
pub struct Fleet {
    pub tag: Option<TagInfo>,
    pub members: Vec<Member>,
    /// How many of `members`, from the first, are the fleet manager's list for the tag, whole
    /// and in its order. An approval is bound to them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_manager_list: Option<usize>,
    /// Where the member list came from.
    pub membership: String,
}

pub fn parse_address(s: &str) -> Result<ScAddress> {
    s.parse::<ScAddress>()
        .map_err(|e| anyhow!("{s:?} is not a Stellar address: {e}"))
}

fn hash32(v: &ScVal) -> Option<[u8; 32]> {
    match v {
        ScVal::Bytes(b) => b.as_slice().try_into().ok(),
        _ => None,
    }
}

/// Resolve the tag (if any) and the members: everything on the Drydock fleet manager's
/// `Members(tag)` list, then the `explicit` contracts that are not on it.
pub fn resolve(
    fork: &Fork,
    owner: Option<&str>,
    tag: Option<&str>,
    explicit: &[String],
) -> Result<Fleet> {
    let tag_info = match (owner, tag) {
        (Some(owner), Some(tag)) => {
            let owner_sc = parse_address(owner)?;
            let key = tag_key(&owner_sc, tag)?;
            let (entry, live_until) = fork
                .get(&key)
                .map_err(|e| anyhow!(e))?
                .ok_or_else(|| anyhow!("{owner} has no executable tag {tag:?}"))?;
            let LedgerEntryData::ContractData(d) = &entry.data else {
                bail!("tag entry is not contract data");
            };
            let hash = hash32(&d.val)
                .ok_or_else(|| anyhow!("tag {tag:?} does not hold a 32-byte hash"))?;
            Some(TagInfo {
                owner: owner.to_string(),
                tag: tag.to_string(),
                wasm_hash: hex::encode(hash),
                live_until,
                owner_sc,
                hash_bytes: hash,
            })
        }
        (None, None) => None,
        _ => bail!("--manager and --tag go together"),
    };

    let mut addresses = match &tag_info {
        Some(t) => manager_list(fork, t)?,
        None => Vec::new(),
    };
    let listed = addresses.len();
    for a in explicit {
        let a = parse_address(a)?.to_string();
        if !addresses.contains(&a) {
            addresses.push(a);
        }
    }
    let membership = match (&tag_info, listed, addresses.len() - listed) {
        (None, _, 0) => bail!("pass --manager and --tag, or at least one --member"),
        (Some(t), 0, 0) => bail!(
            "the manager keeps no member list for {:?}; pass --member for each contract",
            t.tag
        ),
        (None, _, _) => "listed on the command line".to_string(),
        (Some(_), 0, _) => {
            "listed on the command line; the manager keeps no member list for this tag".to_string()
        }
        (Some(_), _, 0) => "read from the fleet manager's member list".to_string(),
        (Some(_), _, added) => format!(
            "read from the fleet manager's member list, plus {added} listed on the command line"
        ),
    };

    let instance_keys = addresses
        .iter()
        .map(|a| parse_address(a).map(|sc| instance_key(&sc)))
        .collect::<Result<Vec<_>>>()?;
    fork.prefetch(&instance_keys)?;
    let mut members = Vec::new();
    for a in addresses {
        let sc = parse_address(&a)?;
        let (executable, live) = match fork.get(&instance_key(&sc)).map_err(|e| anyhow!(e))? {
            None => (Executable::Missing, None),
            Some((entry, live)) => {
                let LedgerEntryData::ContractData(d) = &entry.data else {
                    bail!("instance entry of {a} is not contract data");
                };
                let ScVal::ContractInstance(inst) = &d.val else {
                    bail!("instance entry of {a} holds no contract instance");
                };
                let exe = match &inst.executable {
                    ContractExecutable::Wasm(h) => Executable::Wasm {
                        hash: hex::encode(h.0),
                    },
                    ContractExecutable::StellarAsset => Executable::StellarAsset,
                    ContractExecutable::ExternalRef(r) => {
                        let o = r.executable_owner.to_string();
                        let t = r.tag.to_utf8_string_lossy();
                        match &tag_info {
                            Some(ti) if ti.owner == o && ti.tag == t => Executable::FollowsTag,
                            _ => Executable::OtherTag { owner: o, tag: t },
                        }
                    }
                };
                (exe, live)
            }
        };
        members.push(Member {
            address: a,
            executable,
            instance_live_until: live,
            sc_address: sc,
        });
    }
    Ok(Fleet {
        tag: tag_info,
        members,
        on_manager_list: (listed > 0).then_some(listed),
        membership,
    })
}
