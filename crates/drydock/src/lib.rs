//! Drydock: rehearse a Soroban upgrade against the live state of every contract that
//! will run it, before the upgrade is published.
//!
//! The pieces, in the order a check uses them:
//! - [`source`]: fork ledger state from RPC (or a saved file) for local execution
//! - [`fleet`]: resolve a CAP-85 tag and the contracts that follow it
//! - [`spec`]: compare the public interface of current and candidate code
//! - [`rehearse`]: run the same calls on both versions and compare what happened
//! - [`history`]: decode the fleet's recent transactions so they can run again
//! - [`report`]: the JSON report a checker approves on chain, and its text form
//! - [`check`]: all of the above for one candidate

pub mod check;
pub mod fleet;
pub mod history;
pub mod rehearse;
pub mod report;
pub mod rpc;
pub mod scenarios;
pub mod scval;
pub mod source;
pub mod spec;
