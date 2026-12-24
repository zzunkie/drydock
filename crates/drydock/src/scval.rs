//! Scenario arguments (typed JSON) to ScVal, and ScVal to short readable text.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::str::FromStr;
use stellar_xdr::{
    Int128Parts, ScAddress, ScBytes, ScError, ScMap, ScString, ScSymbol, ScVal, ScVec, UInt128Parts,
};

/// Parse one argument written as a single-key object, e.g. `{"i128": "100"}`,
/// `{"address": "G..."}`, `{"vec": [{"u32": 1}]}`.
pub fn arg_from_json(v: &Value) -> Result<ScVal> {
    let obj = v
        .as_object()
        .filter(|o| o.len() == 1)
        .ok_or_else(|| anyhow!("argument must look like {{\"type\": value}}, got {v}"))?;
    let (ty, val) = obj.iter().next().unwrap();
    let num = |v: &Value| -> Result<String> {
        match v {
            Value::String(s) => Ok(s.clone()),
            Value::Number(n) => Ok(n.to_string()),
            _ => bail!("{ty} expects a number or numeric string"),
        }
    };
    Ok(match ty.as_str() {
        "bool" => ScVal::Bool(
            val.as_bool()
                .ok_or_else(|| anyhow!("bool expects true/false"))?,
        ),
        "void" => ScVal::Void,
        "u32" => ScVal::U32(num(val)?.parse()?),
        "i32" => ScVal::I32(num(val)?.parse()?),
        "u64" => ScVal::U64(num(val)?.parse()?),
        "i64" => ScVal::I64(num(val)?.parse()?),
        "u128" => {
            let x: u128 = num(val)?.parse()?;
            ScVal::U128(UInt128Parts {
                hi: (x >> 64) as u64,
                lo: x as u64,
            })
        }
        "i128" => {
            let x: i128 = num(val)?.parse()?;
            ScVal::I128(Int128Parts {
                hi: (x >> 64) as i64,
                lo: x as u64,
            })
        }
        "symbol" => ScVal::Symbol(ScSymbol(
            val.as_str()
                .ok_or_else(|| anyhow!("symbol expects a string"))?
                .try_into()?,
        )),
        "string" => ScVal::String(ScString(
            val.as_str()
                .ok_or_else(|| anyhow!("string expects a string"))?
                .try_into()?,
        )),
        "bytes" => ScVal::Bytes(ScBytes(
            hex::decode(val.as_str().ok_or_else(|| anyhow!("bytes expects hex"))?)?.try_into()?,
        )),
        "address" => ScVal::Address(
            ScAddress::from_str(
                val.as_str()
                    .ok_or_else(|| anyhow!("address expects a strkey"))?,
            )
            .context("bad address")?,
        ),
        "vec" => {
            let items = val
                .as_array()
                .ok_or_else(|| anyhow!("vec expects an array"))?
                .iter()
                .map(arg_from_json)
                .collect::<Result<Vec<_>>>()?;
            ScVal::Vec(Some(ScVec(items.try_into()?)))
        }
        other => bail!("unknown argument type {other:?}"),
    })
}

fn i128_of(p: &Int128Parts) -> i128 {
    ((p.hi as i128) << 64) | p.lo as i128
}

fn u128_of(p: &UInt128Parts) -> u128 {
    ((p.hi as u128) << 64) | p.lo as u128
}

/// Short, stable text for an ScVal. Different values can read the same (`100` as an i128
/// and as a u128), so compare the values themselves, not this text.
pub fn show(v: &ScVal) -> String {
    match v {
        ScVal::Bool(b) => b.to_string(),
        ScVal::Void => "()".into(),
        ScVal::Error(e) => show_error(e),
        ScVal::U32(x) => x.to_string(),
        ScVal::I32(x) => x.to_string(),
        ScVal::U64(x) => x.to_string(),
        ScVal::I64(x) => x.to_string(),
        ScVal::Timepoint(t) => format!("t{}", t.0),
        ScVal::Duration(d) => format!("{}s", d.0),
        ScVal::U128(p) => u128_of(p).to_string(),
        ScVal::I128(p) => i128_of(p).to_string(),
        ScVal::Bytes(b) => format!("0x{}", hex::encode(b.as_slice())),
        ScVal::String(s) => format!("{:?}", s.to_utf8_string_lossy()),
        ScVal::Symbol(s) => s.to_utf8_string_lossy(),
        ScVal::Vec(Some(items)) => format!(
            "[{}]",
            items.iter().map(show).collect::<Vec<_>>().join(", ")
        ),
        ScVal::Vec(None) => "[]".into(),
        ScVal::Map(Some(ScMap(entries))) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|e| format!("{}: {}", show(&e.key), show(&e.val)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ScVal::Map(None) => "{}".into(),
        ScVal::Address(a) => a.to_string(),
        ScVal::LedgerKeyContractInstance => "<instance>".into(),
        ScVal::ExecutableTag(t) => format!("<tag {:?}>", t.to_utf8_string_lossy()),
        other => format!("{other:?}"),
    }
}

/// Like [`show`], with the type after every value but a symbol, for two values that differ
/// and read the same: `{balance: 100 (i128)}`.
pub fn typed(v: &ScVal) -> String {
    match v {
        ScVal::Symbol(_) => show(v),
        ScVal::Vec(Some(items)) => format!(
            "[{}]",
            items.iter().map(typed).collect::<Vec<_>>().join(", ")
        ),
        ScVal::Map(Some(ScMap(entries))) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|e| format!("{}: {}", typed(&e.key), typed(&e.val)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => format!("{} ({})", show(other), other.name().to_lowercase()),
    }
}

pub fn show_error(e: &ScError) -> String {
    match e {
        ScError::Contract(code) => format!("Error(Contract, #{code})"),
        ScError::WasmVm(c) => format!("Error(WasmVm, {})", c.name()),
        ScError::Context(c) => format!("Error(Context, {})", c.name()),
        ScError::Storage(c) => format!("Error(Storage, {})", c.name()),
        ScError::Object(c) => format!("Error(Object, {})", c.name()),
        ScError::Crypto(c) => format!("Error(Crypto, {})", c.name()),
        ScError::Events(c) => format!("Error(Events, {})", c.name()),
        ScError::Budget(c) => format!("Error(Budget, {})", c.name()),
        ScError::Value(c) => format!("Error(Value, {})", c.name()),
        ScError::Auth(c) => format!("Error(Auth, {})", c.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_round_trip_through_show() {
        for (arg, text) in [
            (
                json!({"i128": "-170141183460469231731687303715884105728"}),
                "-170141183460469231731687303715884105728",
            ),
            (json!({"i128": 100}), "100"),
            (
                json!({"u128": "340282366920938463463374607431768211455"}),
                "340282366920938463463374607431768211455",
            ),
            (json!({"u32": 7}), "7"),
        ] {
            assert_eq!(show(&arg_from_json(&arg).unwrap()), text);
        }
    }

    #[test]
    fn typed_tells_apart_values_that_read_the_same() {
        let signed = arg_from_json(&json!({"vec": [{"i128": 100}]})).unwrap();
        let unsigned = arg_from_json(&json!({"vec": [{"u128": 100}]})).unwrap();
        assert_eq!(show(&signed), show(&unsigned));
        assert_eq!(typed(&signed), "[100 (i128)]");
        assert_eq!(typed(&unsigned), "[100 (u128)]");
    }

    #[test]
    fn rejects_untyped_arguments() {
        assert!(arg_from_json(&json!(100)).is_err());
        assert!(arg_from_json(&json!({"i128": 1, "u32": 2})).is_err());
        assert!(arg_from_json(&json!({"float": 1.5})).is_err());
    }
}
