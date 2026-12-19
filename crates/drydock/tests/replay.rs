//! Real mainnet traffic, replayed offline: a Soroswap router swap, an aggregator route and
//! an arbitrage bot's trade, saved with the ledger entries they read
//! (`tests/fixtures/soroswap-traffic.fork.json`, written by `drydock check --tx ...`).
//!
//! The pools traded again after these transactions, so a replay reproduces what the chain
//! recorded only if it runs on the state each transaction saw, and the authorizations they
//! carried are checked again.

use drydock::check::{self, CheckInput};
use drydock::rehearse::{Candidate, Severity};
use drydock::scenarios::Scenarios;
use drydock::source::Fork;
use std::path::Path;
use std::rc::Rc;

const PAIRS: [&str; 2] = [
    "CATUJXDUO7SSSTAKSUV5YU6RSTB4B5AVIHQDV26QTCXOB46T6SLMWNMY",
    "CAM7DY53G63XA4AJRS24Z6VFYAFSSF76C3RZ45BE5YU3FQS5255OOABP",
];

const TXS: [&str; 3] = [
    "1e99e40310b9dba45216cd86a0c12f6068e79651d3a531da1f17e5945f0eef9a",
    "4de0c53df981c17ba126e1aa68bb758416762a8fd5a02afc4a3933e5eb86d17e",
    "cf4a5de1ab59069b988ee9c25bcf8c8f6a736713f0ecd9c25cf32903635412d8",
];

/// The Wasm every Soroswap pair runs.
const PAIR_WASM: &str = "18051456816b66f12e773a56f77c5794fac1b1fb7ab6e22d4fad5a412770f73e";

#[test]
fn soroswap_traffic_replays_as_recorded_on_chain() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/soroswap-traffic.fork.json");
    let fork = Rc::new(Fork::offline(&path).unwrap());
    let mut hash = [0u8; 32];
    hex::decode_to_slice(PAIR_WASM, &mut hash).unwrap();
    let candidate = Candidate::new(check::code_of(&fork, hash).unwrap());
    let members: Vec<String> = PAIRS.iter().map(|s| s.to_string()).collect();
    let txs: Vec<String> = TXS.iter().map(|s| s.to_string()).collect();
    let r = check::run(
        &fork,
        &CheckInput {
            verify: false,
            manager: None,
            tag: None,
            members: &members,
            candidate: &candidate,
            scenarios: &Scenarios::default(),
            allow_change: &[],
            replay: 0,
            replay_window: 0,
            txs: &txs,
        },
        "fixture".into(),
    )
    .unwrap();

    assert_eq!(r.transactions.len(), 3);
    for t in &r.transactions {
        assert!(
            t.reproduced,
            "{} {} differs from the chain: {:?}",
            t.hash, t.function, t.differs_from_chain
        );
        assert_eq!(t.members.len(), 1, "{} touches one pair", t.hash);
        // The candidate is the code the pairs already run.
        assert_eq!(t.verdict, Severity::Info, "{}: {:?}", t.hash, t.findings);
        assert_eq!(t.current.outcome, t.candidate.outcome);
        assert_eq!(t.current.writes, t.candidate.writes);
        assert!(!t.current.writes.is_empty(), "{} wrote nothing", t.hash);
        // Authorization ran for real on the signatures the transaction carried.
        assert!(
            !t.current.signers.is_empty(),
            "{} authorized nothing",
            t.hash
        );
    }
}
