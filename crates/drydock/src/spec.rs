//! The public interface (contractspecv0) of current and candidate code.

use crate::rehearse::{Call, Finding, Severity};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use stellar_xdr::{ScSpecEntry, ScSpecFunctionV0, ScSpecTypeDef};

pub struct Interface {
    pub functions: BTreeMap<String, ScSpecFunctionV0>,
    /// Raw contractspecv0 bytes, to say whether the two specs are identical.
    pub raw: Vec<u8>,
}

pub fn read(wasm: &[u8]) -> Result<Interface> {
    let raw = soroban_spec::read::raw_from_wasm(wasm).context("read contractspecv0")?;
    let entries = soroban_spec::read::from_wasm(wasm).context("parse contractspecv0")?;
    let functions = entries
        .into_iter()
        .filter_map(|e| match e {
            ScSpecEntry::FunctionV0(f) => Some((f.name.to_utf8_string_lossy(), f)),
            _ => None,
        })
        .collect();
    Ok(Interface { functions, raw })
}

fn signature(f: &ScSpecFunctionV0) -> String {
    let inputs = f
        .inputs
        .iter()
        .map(|i| format!("{}: {}", i.name.to_utf8_string_lossy(), type_text(&i.type_)))
        .collect::<Vec<_>>()
        .join(", ");
    let outputs = f
        .outputs
        .iter()
        .map(type_text)
        .collect::<Vec<_>>()
        .join(", ");
    format!("{}({inputs}) -> {outputs}", f.name.to_utf8_string_lossy())
}

fn type_text(t: &stellar_xdr::ScSpecTypeDef) -> String {
    format!("{t:?}")
}

enum SignatureChange {
    None,
    /// Only Address parameters that became MuxedAddress (CAP-67, soroban-sdk 23+); their names.
    Widened(Vec<String>),
    Breaking,
}

/// Compares names and types only: documentation comments are part of the spec too, and
/// changing them changes nothing for callers.
fn signature_change(old: &ScSpecFunctionV0, new: &ScSpecFunctionV0) -> SignatureChange {
    if old.outputs != new.outputs || old.inputs.len() != new.inputs.len() {
        return SignatureChange::Breaking;
    }
    let mut widened = Vec::new();
    for (a, b) in old.inputs.iter().zip(new.inputs.iter()) {
        if a.name != b.name {
            return SignatureChange::Breaking;
        }
        match (&a.type_, &b.type_) {
            (x, y) if x == y => {}
            (ScSpecTypeDef::Address, ScSpecTypeDef::MuxedAddress) => {
                widened.push(format!("`{}`", a.name.to_utf8_string_lossy()))
            }
            _ => return SignatureChange::Breaking,
        }
    }
    if widened.is_empty() {
        SignatureChange::None
    } else {
        SignatureChange::Widened(widened)
    }
}

/// Removed or re-typed public functions block the upgrade; new ones are noted.
pub fn compare(current: &Interface, candidate: &Interface) -> Vec<Finding> {
    let mut out = Vec::new();
    for (name, f) in &current.functions {
        match candidate.functions.get(name) {
            None => out.push(Finding {
                severity: Severity::Block,
                call: name.clone(),
                what: "public function removed".into(),
                before: signature(f),
                after: "-".into(),
                note: None,
            }),
            Some(g) => match signature_change(f, g) {
                SignatureChange::None => {}
                SignatureChange::Widened(params) => out.push(Finding {
                    severity: Severity::Info,
                    call: name.clone(),
                    what: format!(
                        "{} now take{} a MuxedAddress, which accepts every Address, so existing callers are unaffected",
                        params.join(", "),
                        if params.len() == 1 { "s" } else { "" }
                    ),
                    before: signature(f),
                    after: signature(g),
                    note: None,
                }),
                SignatureChange::Breaking => out.push(Finding {
                    severity: Severity::Block,
                    call: name.clone(),
                    what: "public function signature changed".into(),
                    before: signature(f),
                    after: signature(g),
                    note: None,
                }),
            },
        }
    }
    for (name, g) in &candidate.functions {
        if !current.functions.contains_key(name) {
            out.push(Finding {
                severity: Severity::Info,
                call: name.clone(),
                what: "public function added".into(),
                before: "-".into(),
                after: signature(g),
                note: None,
            });
        }
    }
    out
}

/// With no scenario file, call every function that takes no arguments and exists in both.
pub fn default_calls(current: &Interface, candidate: &Interface) -> Vec<Call> {
    current
        .functions
        .iter()
        .filter(|(name, f)| {
            f.inputs.is_empty()
                && !name.starts_with("__")
                && candidate.functions.contains_key(*name)
        })
        .map(|(name, _)| Call {
            function: name.clone(),
            args: vec![],
        })
        .collect()
}
