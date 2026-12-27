# Working in this repository

Drydock rehearses a Soroban contract upgrade against the live state of every contract that will run it. This file is the short version of the README for people and coding agents who want to build, test or verify it.

## Layout

| Path | What it is |
|---|---|
| `crates/drydock` | The CLI and the rehearsal engine (Rust, soroban-sdk 30 testutils host) |
| `contracts/fleet-manager` | Owns a CAP-85 executable tag; upgrades it only with a checker approval bound to a report hash and the members it covered |
| `contracts/demo-vault` | A vault with six upgrade candidates behind cargo features (`v2-*`) |
| `examples/demo-vault.toml` | Scenario file: calls to make and results allowed to change |
| `examples/soroswap/` | Read-only rehearsal against Soroswap's 232 pairs on mainnet, and two candidates built from Soroswap's source |
| `examples/aquarius/` | Read-only rehearsal of three builds on 32 Aquarius pools on mainnet, with the recorded reports |
| `examples/k2/` | Read-only rehearsal of rolling K2's five debt tokens back to their earlier build, with the recorded reports |
| `examples/fleets/count.py` | Counts the contracts and fleets upgraded on mainnet |
| `scripts/` | `build-contracts.sh`, `demo-testnet.sh`, `publish-demo.sh`, and `verify.sh`, which checks the recorded evidence with the released CLI |
| `web/` | Static page (Vite, TypeScript, `@stellar/stellar-sdk` 17.5) |
| `web/public/demo/` | The recorded testnet run: `demo.json`, one report and one saved fork per candidate |
| `action.yml` | GitHub Action that runs `drydock check` on pull requests |

## Requirements

Rust 1.91 or newer with the `wasm32v1-none` target, Stellar CLI 30.0.1, `jq`. Node 24 only for `web/`. No secrets or environment variables are needed; `DRYDOCK_RPC` optionally overrides the RPC endpoint.

## Build and test

```sh
rustup target add wasm32v1-none
./scripts/build-contracts.sh        # fleet manager, all seven vault builds and one for the adversarial tests
cargo test                          # engine and end-to-end rehearsals on a local fleet, no network
(cd contracts && cargo test)        # fleet manager rules
(cd web && npm ci && npm run build) # the web page
```

The end-to-end tests in `crates/drydock/tests/demo_fleet.rs` and `adversarial.rs` read `artifacts/`, so build the contracts first.

## Run the whole flow on testnet

```sh
./scripts/demo-testnet.sh
```

One command: builds everything, creates two testnet identities in `.demo-keys/` funded by friendbot, deploys a fleet manager and three vaults, rehearses the six candidates, shows the manager refusing an unapproved upgrade, approves the passing candidate with `drydock approve`, upgrades all three vaults in one transaction and prints their state. Output goes to `.drydock/demo/`. It takes a few minutes, mostly building.

## Verify the recorded run without building anything

`./scripts/verify.sh` downloads the released CLI and checks the recorded evidence. It needs `curl`, `jq` and `python3`, uses no keys and sends no transaction. To look at the pieces yourself:

- Contract addresses and transaction hashes: `web/public/demo/demo.json`. Open them on https://stellar.expert/explorer/testnet.
- The web page https://drydock-nu.vercel.app reads the fleet from testnet in the browser and compares the report hash stored on chain by the manager with the SHA-256 of `web/public/demo/v2-compatible.json`.
- Any recorded rehearsal replays offline from its saved fork (this one builds the CLI):

```sh
cargo run --release -p drydock -- check --offline web/public/demo/v2-fee-regression.fork.json \
  --manager "$(jq -r .manager web/public/demo/demo.json)" --tag stable \
  --candidate artifacts/demo-vault/v2-fee-regression.wasm --scenarios examples/demo-vault.toml
```

## Rehearse a real fleet on mainnet

```sh
./examples/soroswap/rehearse.sh                 # the pairs' current code against itself, with --verify
./examples/soroswap/build-candidates.sh         # two candidates from Soroswap's public source
CANDIDATE=.drydock/soroswap/pair-sdk30-contracttype.wasm ./examples/soroswap/rehearse.sh
```

Read-only: state comes from a public mainnet RPC and nothing is signed or sent. `examples/soroswap/README.md` has the recorded results.

The `aquarius` and `k2-rollback` workflows rehearse 32 Aquarius pools and K2's five debt tokens the same way. Their recorded results are in `examples/aquarius/README.md` and `examples/k2/README.md`. From the saved forks, `./scripts/verify.sh` reruns the Aquarius build that renames a storage key and the K2 rollback check; the K2 check downloads one Wasm file.

## Conventions

- Exit codes of `drydock check`: 0 pass (or warnings only), 1 blocked, 2 the check could not run or compared nothing.
- The JSON report is what a checker approves on chain, so its bytes matter: `drydock approve` hashes the file as written.
- Keys never go through drydock. Signing happens in Stellar CLI's keystore; `.demo-keys/` holds throwaway testnet keys and is git-ignored.
- `cargo fmt` before committing. The `ci` workflow runs the contract build, both test suites and the web build, `rehearse` runs the GitHub Action against the testnet demo fleet, and `replay` reruns the recorded Soroswap rehearsals from their saved forks.
