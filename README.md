# Drydock

Drydock rehearses a Soroban contract upgrade against the live state of every contract that will run it, and an on-chain fleet manager refuses to publish the upgrade until that rehearsal has passed.

It is built for teams that run many copies of one contract (vaults, pools, accounts) through a [CAP-85](https://github.com/stellar/stellar-protocol/blob/master/core/cap-0085.md) executable tag, where one transaction upgrades the whole fleet.

## Why

Since Protocol 28, a contract can be deployed with `ContractExecutable::ExternalRef(owner, tag)`. Every such contract runs whatever Wasm hash the owner stores under the tag, so moving the tag upgrades all of them at once. That is a single transaction with a very large blast radius.

The usual pre-upgrade check is a diff of the two contract specs. With Stellar CLI 30.0.1 and soroban-sdk 30.0.0 that diff cannot see storage changes: the build removes types that no public function uses, so storage keys and stored structs are not in the spec at all. We built six upgrade candidates of one vault; all six have a byte-for-byte identical spec, and four of them break or change live vaults:

| candidate | change | what happens to vaults deployed on v1 |
|---|---|---|
| `v2-compatible` | fee math refactored | nothing, safe |
| `v2-enum-reorder` | storage key enum reordered | nothing, safe (enum variants are stored by name) |
| `v2-key-rename` | `DataKey::Position` renamed | every read fails, the position is unreachable |
| `v2-required-field` | required field added to `Position` | every read fails, stored value no longer decodes |
| `v2-fee-regression` | 3% fee for vaults holding 1,000 or more | only the large vault pays out less |
| `v2-auth-regression` | owner check skipped below 100 | anyone can drain a vault in small withdrawals |

## How it works

`drydock check` forks the ledger state of every fleet member from Stellar RPC, then runs the same calls twice on each member: once on the code the fleet runs now and once on the candidate. Both runs use the Soroban host from soroban-sdk 30 on identical state. It compares, per call:

- the result or error,
- which addresses had to authorize the call,
- the events the member emitted,
- the storage entries the call wrote.

A call that fails only on the candidate, a changed result, a dropped authorization or different stored state blocks the upgrade. Results you expect to change (for example `version`) can be allowed in a scenario file.

State is fetched lazily: the first time the host asks for a ledger entry, Drydock reads it with `getLedgerEntries` and caches it. A check of three vaults takes about three seconds on testnet. The cache is saved, so the same rehearsal can be replayed offline with `--offline`.

The fleet manager contract (`contracts/fleet-manager`) owns the tag. It moves the tag only when a separate checker key has approved that exact move: the current hash, the candidate hash, the SHA-256 of the Drydock report and a hash of the member list. The approval expires after at most one day, is used once, and is void if a member joins or the tag moves in the meantime. After an upgrade the manager keeps a release record (from, to, report hash, ledger) in contract storage, so anyone can later check which report approved the code a fleet runs, after RPC has dropped the events.

The web page (`web/`) reads a fleet from testnet in the browser: the tag, the Wasm it points at, each member's executable and balance, the release record and the manager's recent events. It hashes the report file it serves and compares it with the report hash stored on chain.

## Run it

Requirements: Rust 1.91+ with the `wasm32v1-none` target, [Stellar CLI 30.0.1](https://github.com/stellar/stellar-cli/releases/tag/v30.0.1), `jq`.

```sh
rustup target add wasm32v1-none
./scripts/build-contracts.sh      # fleet manager + every demo-vault candidate into artifacts/
cargo test                        # rehearsal engine, end to end, no network needed
(cd contracts && cargo test)      # fleet manager rules
./scripts/demo-testnet.sh         # the full flow on testnet with fresh friendbot-funded keys
```

`demo-testnet.sh` deploys a fleet manager and three vaults, rehearses every candidate against them, shows the manager refusing an unapproved upgrade, then approves the passing candidate and upgrades all three vaults in one transaction. Reports, saved forks and the transaction hashes land in `.drydock/demo/`.

The recorded run behind the web page is in `web/public/demo/`: one report and one saved fork per candidate, plus `demo.json` with the contract addresses and transactions. Any of them can be replayed without the network:

```sh
cargo run --release -p drydock -- check --offline web/public/demo/v2-fee-regression.fork.json \
  --manager "$(jq -r .manager web/public/demo/demo.json)" --tag stable \
  --candidate artifacts/demo-vault/v2-fee-regression.wasm --scenarios examples/demo-vault.toml
```

To check your own fleet:

```sh
cargo run --release -p drydock -- check \
  --manager <fleet manager C...> --tag stable \
  --candidate path/to/new.wasm \
  --scenarios drydock.toml
```

Without `--manager`, pass each contract with `--member`; contracts that run plain Wasm are rehearsed the same way. Exit code 0 means pass, 1 means blocked, 2 means the check could not run.

When the report passes, the checker signs the approval for exactly that move. `drydock approve` refuses a blocked report, hashes the report file and calls the manager through Stellar CLI, so the key never leaves the CLI keystore:

```sh
cargo run --release -p drydock -- approve --report drydock-report.json --source <checker identity>
```

Then the admin publishes with `stellar contract invoke --id <manager> -- upgrade --tag stable --to <candidate hash>`.

## Status

Working now:

- forking state from testnet RPC, offline replay of a saved fork
- rehearsal of fleet members (`ExternalRef`) and standalone contracts (`Wasm`)
- result, authorization, event and storage comparison
- the fleet manager with checker approvals, rollback and TTL extension
- `drydock approve`, which signs only passing reports
- end-to-end tests over the six demo candidates on a lazily read fork, contract tests for the manager
- a web page with the recorded rehearsals and a live read of any fleet

Not yet:

- a GitHub Action that runs the check on pull requests

## Layout

```
contracts/fleet-manager   CAP-85 tag owner with checker-gated upgrades
contracts/demo-vault      vault with six upgrade candidates behind cargo features
crates/drydock            the CLI and rehearsal engine
examples/demo-vault.toml  scenario file for the demo vault
scripts/                  build, testnet demo, copy the demo run into web/
web/                      static page: recorded rehearsals, live fleet read
```

## License

Apache-2.0
