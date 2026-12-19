//! Scenario file (TOML): which calls to rehearse and which changes are expected.
//!
//! ```toml
//! # Results of these functions may change between versions.
//! allow_changed = ["version"]
//!
//! [[call]]
//! fn = "quote"
//! args = [{ i128 = "100" }]
//! ```

use crate::rehearse::Call;
use crate::scval::arg_from_json;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenarios {
    #[serde(default)]
    pub allow_changed: Vec<String>,
    /// Also call every zero-argument function found in both specs.
    #[serde(default = "yes")]
    pub include_getters: bool,
    #[serde(default, rename = "call")]
    pub calls: Vec<RawCall>,
}

fn yes() -> bool {
    true
}

impl Default for Scenarios {
    /// No scenario file: call every getter, allow no changes.
    fn default() -> Self {
        Self {
            allow_changed: vec![],
            include_getters: true,
            calls: vec![],
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawCall {
    #[serde(rename = "fn")]
    pub function: String,
    #[serde(default)]
    pub args: Vec<toml::Value>,
}

impl Scenarios {
    pub fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parse {}", path.display()))
    }

    pub fn calls(&self) -> Result<Vec<Call>> {
        self.calls
            .iter()
            .map(|c| {
                let args = c
                    .args
                    .iter()
                    .map(|a| {
                        let json = serde_json::to_value(a)?;
                        arg_from_json(&json).with_context(|| format!("in call to {}", c.function))
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(Call {
                    function: c.function.clone(),
                    args,
                })
            })
            .collect()
    }
}
